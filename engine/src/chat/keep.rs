//! Not losing the account: when to back it up or remind of it, and making another device the main one.
use super::*;

const DAY: u64 = 86400;
/// A backup older than this is worth a reminder; if one should be made every day, already much earlier.
const OLD: u64 = 30 * DAY;
const FAILING: u64 = 7 * DAY;

/// What downloads by itself.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default, Debug)]
pub enum Load {
    #[default]
    Always,
    /// Not where it costs by the megabyte.
    Wifi,
    Never,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct AutoBackup {
    /// A folder, in the way the app names it.
    pub place: String,
    pub messages: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Remind {
    /// There is no backup of this account.
    Never,
    /// The last one is a month old.
    Old,
    /// One should be made every day, but none was for a week.
    Failing,
}

/// All that only the main device has.
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Handover {
    account_key: String,
    /// The newest signed device list.
    list: String,
    /// So the 12 words on paper open the new device's backups too.
    backup_key: Option<String>,
    gone: HashMap<String, u64>,
    invites: HashMap<String, Invite>,
    folders: Vec<Folder>,
    later: Vec<Later>,
    story_hide: BTreeSet<String>,
    hide_profile: bool,
    default_ttl: Option<u64>,
}

#[cfg(test)]
impl Handover {
    pub(super) fn test(account_key: String, list: String) -> Self {
        Handover { account_key, list, backup_key: None, gone: HashMap::new(), invites: HashMap::new(), folders: vec![], later: vec![], story_hide: BTreeSet::new(), hide_profile: false, default_ttl: None }
    }
}

impl Core {
    // ---------- backups ----------

    /// The first reminder comes a day after there is something to lose.
    pub(super) fn start_reminding(&mut self) {
        if self.v2.remind == 0 && self.is_primary() && self.chats.values().any(|c| c.msgs.iter().any(|m| !matches!(m.body, MsgBody::System(_)))) {
            self.v2.remind = now() + DAY;
            self.dirty = true;
        }
    }

    pub fn backup_reminder(&self) -> Option<Remind> {
        let t = now();
        if !self.is_primary() || self.v2.remind == 0 || self.v2.remind > t || self.v2.handing.is_some() {
            return None;
        }
        let age = t.saturating_sub(self.v2.backup_at);
        match (&self.v2.auto_backup, self.v2.backup_at) {
            (Some(_), _) => (age > FAILING).then_some(Remind::Failing),
            (None, 0) => Some(Remind::Never),
            (None, _) => (age > OLD).then_some(Remind::Old),
        }
    }

    /// Not now: ask again in a week.
    pub fn remind_later(&mut self) {
        self.v2.remind = now() + 7 * DAY;
        self.dirty = true;
    }

    /// A backup was written.
    pub fn backed_up(&mut self) {
        self.v2.backup_at = now();
        self.dirty = true;
    }

    /// The first one is due at once.
    pub fn set_auto_backup(&mut self, auto: Option<AutoBackup>) {
        if auto.is_some() {
            self.v2.backup_at = 0;
            self.v2.remind = now() + DAY;
        }
        self.v2.auto_backup = auto;
        self.dirty = true;
    }

    /// Where to write a backup now, if one is due.
    pub fn backup_due(&self) -> Option<AutoBackup> {
        let ready = self.can_backup() && self.v2.restore.is_none() && self.v2.backup_at + DAY <= now();
        self.v2.auto_backup.clone().filter(|_| ready)
    }

    // ---------- another main device ----------

    /// Make another device of mine the main one. This one stays linked, and keeps the account's key until that one says
    /// that it has it: it must never be nowhere.
    pub fn hand_over(&mut self, device: &str) -> Result<(), String> {
        let me = self.me().to_string();
        let account = self.account_key.as_ref().ok_or("Only the main device can do this")?;
        if self.v2.restore.is_some() {
            return Err("Not ready yet".into());
        }
        if device == self.device || !self.has_device(&me, device) {
            return Err("This device isn't linked".into());
        }
        let h = Handover {
            account_key: account.to_base64(),
            list: json(&self.lists[&me].signed),
            backup_key: self.v2.backup_key.clone(),
            gone: self.v2.gone.clone(),
            invites: self.v2.invites.clone(),
            folders: self.v2.folders.clone(),
            later: self.v2.later.clone(),
            story_hide: self.v2.story_hide.clone(),
            hide_profile: self.v2.hide_profile,
            default_ttl: self.v2.default_ttl,
        };
        self.v2.handing = Some(device.into());
        self.post(device, control(Body::Main(Box::new(h))));
        self.dirty = true;
        Ok(())
    }

    pub(super) fn on_main(&mut self, from: &str, device: &str, h: Handover) -> Result<(), String> {
        if Some(from) != self.me.as_deref() {
            return Err("unexpected main device message".into());
        }
        if self.is_primary() {
            return Ok(());
        }
        let key = Ed25519SecretKey::from_base64(&h.account_key).map_err(|e| e.to_string())?;
        self.accept_list(from, &h.list)?;
        let first = self.lists.get(from).and_then(|k| k.list.devices.first()).is_some_and(|d| d.id == device);
        if key.public_key().to_base64() != from || !first || !self.has_device(from, &self.device) {
            return Err("unexpected main device message".into());
        }
        self.account_key = Some(key);
        self.v2.was_main = Some(device.into());
        self.v2.backup_key = h.backup_key;
        self.v2.gone.extend(h.gone);
        self.v2.invites.extend(h.invites);
        self.v2.later.extend(h.later);
        self.v2.later.sort_by_key(|l| l.at);
        if self.v2.folders.is_empty() {
            self.v2.folders = h.folders;
        }
        self.v2.story_hide.extend(h.story_hide);
        self.v2.hide_profile |= h.hide_profile;
        self.v2.default_ttl = self.v2.default_ttl.or(h.default_ttl);
        // The main device is always first on the list.
        let mut devices = vec![self.device.clone()];
        devices.extend(self.device_keys(from).into_iter().filter(|d| *d != self.device));
        self.publish_list(devices);
        let list = json(&self.lists[from].signed);
        self.deliver(&[from.to_string()], control(Body::MainTaken { list }));
        self.notice = Some("This is your main device now".into());
        self.dirty = true;
        Ok(())
    }

    pub(super) fn on_main_taken(&mut self, from: &str, device: &str, list: &str) -> Result<(), String> {
        if Some(from) != self.me.as_deref() {
            return Err("unexpected main device message".into());
        }
        self.accept_list(from, list)?;
        let first = self.lists.get(from).and_then(|k| k.list.devices.first()).is_some_and(|d| d.id == device);
        // Only the one I gave the key to, and only once it has signed a list with it.
        if first && self.is_primary() && self.v2.handing.as_deref() == Some(device) {
            self.account_key = None;
            (self.v2.handing, self.v2.backup_key, self.v2.auto_backup) = (None, None, None);
            self.v2.later.clear();
            let name = self.v2.names.get(device).cloned().unwrap_or_else(|| short_id(device));
            self.notice = Some(format!("Your main device is now: {name}"));
            self.dirty = true;
        }
        Ok(())
    }
}
