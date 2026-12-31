//! What sits on top of plain messages: changing groups, reactions, taking messages back, profiles,
//! search, and the account backup.
use super::*;

/// Group keys kept while waiting for the admin's word on who is in.
const MAX_EARLY: usize = 200;
const MAX_MEMBERS: usize = 200;
const MAX_NAME: usize = 40;
const MAX_FOLDERS: usize = 20;
const MAX_PINS: usize = 5;
/// How far ahead of our clock the number of a group change may be. An admin who sent a huge one could
/// otherwise lock everybody else out.
const CLOCK_SLACK: u64 = 86400;
/// Profile photos are drawn small; a bigger one only costs memory to decode.
const MAX_PIXELS: usize = 1024;
/// Someone's request for my profile is answered this often at most, and for this many people a day.
const ANSWER_AGAIN: u64 = 86400;
const MAX_ANSWERS: usize = 200;
/// Profile photo, JPEG bytes. Small enough to travel inside a message.
pub const MAX_PHOTO: usize = 48 << 10;
const BACKUP_MAGIC: &[u8] = b"GHOSTBK1";

#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Profile {
    pub name: String,
    /// JPEG, base64.
    pub(super) photo: String,
}

/// A message found by `search`.
pub struct Hit {
    pub chat: String,
    pub msg: String,
    pub ts: u64,
    pub text: String,
}

/// What a restored device needs until it has published its own list.
#[derive(Serialize, Deserialize, Clone)]
pub struct Restore {
    /// The main device that made the backup, now replaced.
    main: String,
    devices: Vec<String>,
    version: u64,
    /// Signed in with the 12 words: the old main device stays, as a linked one.
    #[serde(default)]
    keep: bool,
}

#[derive(Serialize, Deserialize)]
struct Backup {
    account_key: String,
    restore: Restore,
    names: HashMap<String, String>,
    chats: BTreeMap<String, Chat>,
    profile: Profile,
    profiles: HashMap<String, Profile>,
    gone: HashMap<String, u64>,
    #[serde(default)]
    blocked: BTreeSet<String>,
    #[serde(default)]
    hide_profile: bool,
    #[serde(default)]
    default_ttl: Option<u64>,
    #[serde(default)]
    invites: HashMap<String, Invite>,
    #[serde(default)]
    folders: Vec<Folder>,
    #[serde(default)]
    pass: Option<(proto::desk::Signed, proto::desk::Pass)>,
    #[serde(default)]
    owned: Option<crate::client::Owned>,
    #[serde(default)]
    safe: Option<Safe>,
    server: String,
    proxy: Option<String>,
}

/// What stays readable for everyone: nothing taken back, and nothing that can be looked at only once.
pub fn can_pin(m: &Msg) -> bool {
    !m.body.is_once() && matches!(m.body, MsgBody::Text(_) | MsgBody::File { .. } | MsgBody::Poll(_))
}

/// The person a message made by `send_contact` is about: ID and name. What is in it is only what the sender says.
pub fn contact_in(text: &str) -> Option<(String, String)> {
    let (id, name) = text.strip_prefix(CONTACT_PREFIX)?.split_once(':')?;
    let name = clean_name(name);
    (valid_id(id) && !name.is_empty()).then(|| (id.to_string(), name))
}

/// One line, no invisible characters that could reorder or hide text around it.
fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !is_hidden(*c)).take(MAX_NAME).collect::<String>().trim().to_string()
}

impl Core {
    // ---------- groups ----------

    pub(super) fn group_info(&self, gid: &str) -> Option<GroupInfo> {
        let c = self.chats.get(gid)?;
        Some(GroupInfo { id: gid.into(), name: c.name.clone(), members: c.group.clone()?, admin: c.admin.clone(), rev: c.rev, admins: c.admins.clone(), owner_rev: c.owner_rev })
    }

    /// Whether I'm an admin of this group.
    pub fn can_edit(&self, gid: &str) -> bool {
        self.chats.get(gid).is_some_and(|c| c.group.is_some() && !c.left && self.me.as_ref().is_some_and(|me| c.is_admin(me)))
    }

    /// Whether this group is mine: I choose its admins.
    pub fn is_owner(&self, gid: &str) -> bool {
        self.can_edit(gid) && Some(&self.chats[gid].admin) == self.me.as_ref()
    }

    pub fn set_admin(&mut self, gid: &str, id: &str, on: bool) -> Result<(), String> {
        let member = |c: &Chat| c.group.as_ref().is_some_and(|m| m.iter().any(|x| x == id));
        if !self.is_owner(gid) || Some(id) == self.me.as_deref() || !member(&self.chats[gid]) {
            return Err("Only the group's owner can do that".into());
        }
        self.change_group(gid, |g| {
            if on {
                g.admins.insert(id.into());
            } else {
                g.admins.remove(id);
            }
        });
        Ok(())
    }

    pub fn add_members(&mut self, gid: &str, ids: Vec<String>) -> Result<(), String> {
        if !self.can_edit(gid) {
            return Err("Only the group's admin can do that".into());
        }
        if ids.iter().any(|i| !valid_id(i)) {
            return Err("Invalid ID".into());
        }
        if self.chats[gid].group.as_ref().map_or(0, Vec::len) + ids.len() > MAX_MEMBERS {
            return Err("The group is full".into());
        }
        if let Some(mut i) = self.v2.invites.get(gid).cloned().filter(|i| ids.iter().any(|x| i.banned.contains(x))) {
            i.banned.retain(|b| !ids.contains(b));
            self.share_invite(gid, Some(i));
        }
        self.change_group(gid, |g| {
            for i in ids {
                if !g.members.contains(&i) {
                    g.members.push(i);
                }
            }
        });
        Ok(())
    }

    pub fn remove_member(&mut self, gid: &str, id: &str) -> Result<(), String> {
        if !self.can_edit(gid) || Some(id) == self.me.as_deref() {
            return Err("Only the group's admin can do that".into());
        }
        if !self.is_owner(gid) && self.chats[gid].is_admin(id) {
            return Err("Only the group's owner can do that".into());
        }
        self.change_group(gid, |g| {
            g.members.retain(|m| m != id);
            g.admins.remove(id);
        });
        if let Some(mut i) = self.v2.invites.get(gid).cloned() {
            i.banned.insert(id.into());
            self.share_invite(gid, Some(i));
        }
        Ok(())
    }

    /// The owner hands the group to an admin, or else to the first remaining member.
    pub fn leave_group(&mut self, gid: &str) {
        let Some(members) = self.chats.get(gid).filter(|c| !c.left).and_then(|c| c.group.clone()) else { return };
        let me = self.me().to_string();
        self.share_invite(gid, None);
        if self.is_owner(gid) {
            self.change_group(gid, |g| {
                g.members.retain(|m| *m != me);
                g.admin = heir(&g.members, &g.admins);
                g.admins.remove(&g.admin);
            });
        } else {
            self.deliver(&members, control(Body::Leave { group: gid.into() }));
            self.on_leave(&me, gid);
        }
    }

    /// Admin only: make a change and tell everyone who was or is now in the group.
    pub(super) fn change_group(&mut self, gid: &str, f: impl FnOnce(&mut GroupInfo)) {
        let Some(mut g) = self.group_info(gid) else { return };
        let mut to = g.members.clone();
        f(&mut g);
        // The clock, so an admin restored from an old backup still has the last word.
        g.rev = (g.rev + 1).max(now());
        if self.is_owner(gid) {
            g.owner_rev = g.rev;
        }
        to.extend(g.members.iter().filter(|m| !to.contains(m)).cloned().collect::<Vec<_>>());
        self.deliver(&to, control(Body::Group(g.clone())));
        let me = self.me().to_string();
        let device = self.device.clone();
        if let Err(e) = self.apply_group(&me, &device, g) {
            self.notice = Some(e);
        }
    }

    /// Take an admin's word for what the group looks like now.
    ///
    /// The owner's change beats any that another admin made without knowing it: that is how a removed admin
    /// stays removed. shortcut: of two admins changing it at the same moment, the last one wins and the other
    /// change has to be made again; merge the changes if that turns out to happen.
    pub(super) fn apply_group(&mut self, from: &str, device: &str, mut g: GroupInfo) -> Result<(), String> {
        if g.admin.is_empty() {
            g.admin = g.members.last().cloned().unwrap_or_default(); // from before there were admins
        }
        if g.admin == from && g.owner_rev == 0 {
            g.owner_rev = g.rev; // from before there were several
        }
        g.admins.retain(|a| g.members.contains(a) && *a != g.admin);
        let me = self.me().to_string();
        // A group id that looks like an account id would capture that person's chat.
        let sane = b64d(&g.id).is_ok_and(|b| b.len() == 16) && g.members.len() <= MAX_MEMBERS && g.members.iter().all(|m| valid_id(m));
        if !sane {
            return Err("invalid group".into());
        }
        // I asked this admin to let me in, so what I knew of the group before doesn't count.
        let invited = self.v2.joining.get(&g.id).is_some_and(|(a, _)| a == from) && g.members.contains(&me);
        if !invited && self.v2.gone.get(&g.id).is_some_and(|r| g.rev <= *r) {
            return Ok(());
        }
        let newest = self.chats.get(&g.id).map_or(0, |c| c.rev.max(c.owner_rev) + 1).max(now() + CLOCK_SLACK);
        if g.rev.max(g.owner_rev) > newest {
            return Err("group change from the future".into());
        }
        if invited {
            self.v2.joining.remove(&g.id);
        }
        g.name = g.name.chars().filter(|c| !is_hidden(*c)).take(100).collect();
        let Some(c) = self.chats.get_mut(&g.id) else {
            if g.admin != from && !g.admins.contains(from) {
                return Err("group from someone who isn't its admin".into());
            }
            if g.members.contains(&me) && !self.v2.blocked.contains(from) {
                let accepted = invited || from == me || self.chats.get(from).is_some_and(|c| c.accepted);
                self.v2.gone.remove(&g.id);
                let people = g.members.clone();
                self.chats.insert(g.id, Chat { name: g.name, group: Some(g.members), admin: g.admin, admins: g.admins, rev: g.rev, owner_rev: g.owner_rev, accepted, ..Default::default() });
                if accepted {
                    self.meet(people, invited);
                }
                self.dirty = true;
            }
            return Ok(());
        };
        if invited && c.left {
            (c.admin, c.admins, c.rev, c.owner_rev) = (g.admin.clone(), g.admins.clone(), 0, 0);
            c.accepted = true;
        }
        if c.group.is_none() || !c.is_admin(from) {
            return Err("group change from someone who isn't its admin".into());
        }
        if c.admin != from {
            if g.owner_rev > c.owner_rev {
                // The owner's change that this one builds on is still on its way.
                self.keep_early(from, device, Body::Group(g));
                return Ok(());
            }
            // Admins change the name and the members, not each other.
            let admins_stay = g.members.contains(&c.admin) && c.admins.iter().all(|a| g.members.contains(a));
            if g.owner_rev == c.owner_rev && !admins_stay {
                return Err("group change that only its owner can make".into());
            }
            (g.admin, g.admins) = (c.admin.clone(), c.admins.clone());
        }
        if (g.owner_rev, g.rev) <= (c.owner_rev, c.rev) {
            return Ok(());
        }
        let old = c.group.replace(g.members.clone()).unwrap_or_default();
        let old_admins = std::mem::replace(&mut c.admins, g.admins.clone());
        (c.admin, c.rev, c.owner_rev) = (g.admin, g.rev, g.owner_rev);
        let renamed = c.name != g.name;
        c.name = g.name.clone();
        let was_left = std::mem::replace(&mut c.left, !g.members.contains(&me));
        let now_left = c.left;
        let gone: Vec<String> = old.iter().filter(|m| !g.members.contains(m)).cloned().collect();
        self.forget_members(&g.id, &gone);
        if renamed {
            self.system(&g.id, &format!("Group renamed: {}", g.name));
        }
        let new: Vec<String> = g.members.iter().filter(|m| !old.contains(m)).cloned().collect();
        for m in &new {
            let who = self.name_of(m);
            self.system(&g.id, &format!("Joined the group: {who}"));
        }
        if self.chats[&g.id].accepted && !now_left {
            self.meet(if invited { g.members.clone() } else { new }, invited);
        }
        for m in gone.iter().filter(|m| **m != me) {
            let who = self.name_of(m);
            self.system(&g.id, &format!("Left the group: {who}"));
        }
        for m in g.admins.iter().filter(|m| !old_admins.contains(*m) && old.contains(m)) {
            let who = self.name_of(m);
            self.system(&g.id, &format!("Now an admin: {who}"));
        }
        let owner = self.chats[&g.id].admin.clone();
        for m in old_admins.iter().filter(|m| !g.admins.contains(*m) && g.members.contains(m) && **m != owner) {
            let who = self.name_of(m);
            self.system(&g.id, &format!("No longer an admin: {who}"));
        }
        if now_left && !was_left {
            self.system(&g.id, "You are no longer in this group");
        }
        Ok(())
    }

    /// Whoever left must not read what comes next, nor write.
    fn forget_members(&mut self, gid: &str, who: &[String]) {
        self.in_groups.retain(|_, s| s.group != gid || !who.contains(&s.sender));
        // Also when someone joined: they start with a new key, not with what was said before.
        self.out_groups.remove(gid);
        self.dirty = true;
    }

    pub(super) fn on_leave(&mut self, from: &str, gid: &str) {
        let me = self.me().to_string();
        let name = self.name_of(from);
        let Some(c) = self.chats.get_mut(gid) else { return };
        let Some(members) = c.group.as_mut().filter(|m| m.iter().any(|x| x == from)) else { return };
        members.retain(|m| m != from);
        c.admins.remove(from);
        if c.admin == from {
            c.admin = heir(members, &c.admins);
            c.admins.remove(&c.admin);
        }
        c.left |= from == me;
        self.forget_members(gid, &[from.to_string()]);
        let text = if from == me { "You are no longer in this group".into() } else { format!("Left the group: {name}") };
        self.system(gid, &text);
        // Settle it, in case a change of mine crossed with this on the way.
        if self.is_owner(gid) {
            self.change_group(gid, |_| {});
        }
    }

    // ---------- invite links ----------

    /// The link that lets anyone in, if I made one.
    pub fn invite(&self, gid: &str) -> Option<String> {
        let i = self.v2.invites.get(gid).filter(|_| self.can_edit(gid))?;
        // Nothing in it may look like a separator.
        let name: String = self.chats[gid].name.chars().filter(|c| !c.is_whitespace() || *c == ' ').collect();
        Some(format!("{JOIN_PREFIX}{}:{gid}:{}:{name}", self.me(), i.token))
    }

    /// `on` makes a new link; one made before stops working.
    pub fn set_invite(&mut self, gid: &str, on: bool) -> Result<(), String> {
        if !self.can_edit(gid) {
            return Err("Only the group's admin can do that".into());
        }
        let banned = self.v2.invites.get(gid).map(|i| i.banned.clone()).unwrap_or_default();
        self.share_invite(gid, on.then(|| Invite { token: b64(random::<24>()), banned }));
        Ok(())
    }

    fn share_invite(&mut self, gid: &str, invite: Option<Invite>) {
        if invite.is_some() || self.v2.invites.contains_key(gid) {
            let me = self.me().to_string();
            self.keep_invite(gid, invite.clone());
            self.deliver(&[me], control(Body::Invite { group: gid.into(), invite }));
        }
    }

    pub(super) fn keep_invite(&mut self, gid: &str, invite: Option<Invite>) {
        match invite {
            Some(i) => self.v2.invites.insert(gid.into(), i),
            None => self.v2.invites.remove(gid),
        };
        self.dirty = true;
    }

    /// The name in an invite link, to ask before joining.
    pub fn invite_name(code: &str) -> Option<String> {
        let [_, _, _, name] = invite_parts(code)?;
        Some(clean_name(name))
    }

    /// Ask the admin who made this link to let me in. Their device answers by itself when it is online.
    /// Returns the group's id.
    pub fn join(&mut self, code: &str) -> Result<String, String> {
        let [admin, gid, token, _] = invite_parts(code).ok_or("Invalid invite link")?;
        if self.chats.get(gid).is_some_and(|c| c.group.is_some() && !c.left) {
            return Ok(gid.into());
        }
        if self.is_blocked(admin) {
            return Err("You blocked this person".into());
        }
        if admin == self.me() {
            return Err("Invalid invite link".into());
        }
        self.v2.joining.retain(|_, (_, at)| now().saturating_sub(*at) < 30 * 86400);
        self.v2.joining.insert(gid.into(), (admin.into(), now()));
        self.deliver(&[admin.to_string()], control(Body::Join { group: gid.into(), token: token.into() }));
        self.dirty = true;
        Ok(gid.into())
    }

    pub(super) fn on_join(&mut self, from: &str, gid: &str, token: &str) {
        let ok = self.can_edit(gid) && self.v2.invites.get(gid).is_some_and(|i| i.token == token && !i.banned.contains(from));
        if !ok || Some(from) == self.me.as_deref() {
            return;
        }
        if self.chats[gid].group.as_ref().is_some_and(|m| m.iter().any(|x| x == from)) {
            self.change_group(gid, |_| {}); // they lost it; say it again
        } else if let Err(e) = self.add_members(gid, vec![from.into()]) {
            self.notice = Some(e);
        }
    }

    // ---------- mentions ----------

    /// "@Name" of someone in this group becomes a mark, so everyone reads the name they know this person by.
    /// shortcut: of two members with the same name the first one is meant.
    pub(super) fn find_mentions(&self, chat: &str, text: &str) -> (String, Vec<String>) {
        let text = text.replace(MARK, "");
        let mut people: Vec<(String, &String)> = self.members(chat).map(|m| (self.name_of(m), m)).collect();
        people.sort_by_key(|(n, _)| std::cmp::Reverse(n.len())); // "Ann Lee" before "Ann"
        let (mut out, mut who) = (String::new(), vec![]);
        let mut rest = text.as_str();
        while let Some(at) = rest.find('@') {
            let (before, tail) = rest.split_at(at);
            out.push_str(before);
            // Languages without spaces go on right after a name.
            let whole = |t: &str| !t.starts_with(|c: char| c.is_ascii_alphanumeric());
            let hit = people.iter().filter(|_| who.len() < MAX_MENTIONS).find_map(|(n, id)| tail[1..].strip_prefix(n.as_str()).filter(|t| whole(t)).map(|t| (t, *id)));
            match hit {
                Some((t, id)) => {
                    out.push(MARK);
                    who.push(id.clone());
                    rest = t;
                }
                None => {
                    out.push('@');
                    rest = &tail[1..];
                }
            }
        }
        out.push_str(rest);
        (out, who)
    }

    /// Everyone in this group but me.
    pub fn members(&self, chat: &str) -> impl Iterator<Item = &String> {
        self.chats.get(chat).and_then(|c| c.group.as_ref()).into_iter().flatten().filter(|m| Some(*m) != self.me.as_ref())
    }

    /// A text with its mentions written out, and where they are (bytes; true = it means me).
    pub fn text_of(&self, text: &str, mentions: &[String]) -> (String, Vec<(std::ops::Range<usize>, bool)>) {
        let (mut out, mut marks) = (String::new(), vec![]);
        let mut who = mentions.iter();
        for (i, part) in text.split(MARK).enumerate() {
            if let Some(id) = (i > 0).then(|| who.next()).flatten() {
                let mine = Some(id) == self.me.as_ref();
                let name = if mine && !self.v2.profile.name.is_empty() { self.v2.profile.name.clone() } else { self.name_of(id) };
                let at = out.len();
                out.push('@');
                out.push_str(&name);
                marks.push((at..out.len(), mine));
            }
            out.push_str(part);
        }
        (out, marks)
    }

    // ---------- notes, typing, view once, profile requests ----------

    /// The chat with myself: notes and files between my devices.
    pub fn open_notes(&mut self) -> String {
        let me = self.me().to_string();
        self.chats.entry(me.clone()).or_default();
        self.dirty = true;
        me
    }

    pub fn is_notes(&self, chat: &str) -> bool {
        Some(chat) == self.me.as_deref()
    }

    /// Call it on every key press; only people who were just here hear of it, now and then.
    pub fn set_typing(&mut self, chat: &str) {
        let t = now();
        if self.is_blocked(chat) || self.is_notes(chat) || self.typed.get(chat).is_some_and(|at| t.saturating_sub(*at) < TYPING_EVERY) {
            return;
        }
        let Some(c) = self.chats.get(chat).filter(|c| c.accepted && !c.left) else { return };
        let group = c.group.is_some().then(|| chat.to_string());
        let to: Vec<String> = if group.is_some() { self.members(chat).cloned().collect() } else { vec![chat.into()] };
        let to: Vec<String> = to.into_iter().filter(|a| !self.is_blocked(a) && self.heard.get(a).is_some_and(|at| t.saturating_sub(*at) < HEARD)).take(20).collect();
        self.typed.insert(chat.into(), t);
        for account in to {
            let devices: Vec<String> = self.lists.get(&account).map_or(vec![], |k| k.list.devices.iter().map(|d| d.id.clone()).collect());
            for d in devices {
                // Not worth opening a session for.
                if self.v2.seals.contains_key(&d) && self.has_session(&d) {
                    self.post(&d, control(Body::Typing { group: group.clone() }));
                }
            }
        }
    }

    pub(super) fn on_typing(&mut self, from: &str, group: Option<String>) {
        let chat = group.clone().unwrap_or_else(|| from.to_string());
        let known = self.chats.get(&chat).is_some_and(|c| match &c.group {
            Some(m) => group.is_some() && c.accepted && !c.left && m.iter().any(|x| x == from),
            None => group.is_none() && c.accepted,
        });
        if known && Some(from) != self.me.as_deref() {
            self.typing.entry(chat).or_default().insert(from.into(), now() + TYPING_SHOWN);
        }
    }

    /// Accounts writing in this chat right now.
    pub fn typing(&self, chat: &str) -> Vec<String> {
        let t = now();
        self.typing.get(chat).into_iter().flatten().filter(|(_, until)| **until > t).map(|(who, _)| who.clone()).collect()
    }

    /// A view-once photo was looked at here: forget it on all my devices (after the second look if it allows two), and tell its sender if they may know
    /// what I read.
    pub(crate) fn opened(&mut self, chat: &str, msg: &str) {
        let Some(c) = self.chats.get_mut(chat) else { return };
        let Some(m) = c.msgs.iter_mut().find(|m| m.id == msg && !m.mine && m.body.is_once()) else { return };
        m.body.look();
        let (one, accepted) = (c.group.is_none(), c.accepted);
        self.tidy = true;
        self.dirty = true;
        let me = self.me().to_string();
        self.deliver(&[me], control(Body::Opened { chat: chat.into(), id: msg.into() }));
        if one && accepted && !self.is_blocked(chat) {
            self.deliver(&[chat.to_string()], control(Body::Opened { chat: String::new(), id: msg.into() }));
        }
    }

    pub(super) fn on_opened(&mut self, from: &str, chat: &str, id: &str) {
        let me = Some(from) == self.me.as_deref();
        let Some(c) = self.chats.get_mut(if me { chat } else { from }).filter(|c| me || c.group.is_none()) else { return };
        if let Some(m) = c.msgs.iter_mut().find(|m| m.id == id && m.mine != me && m.body.is_once()) {
            m.body.look();
            self.tidy = true;
            self.dirty = true;
        }
    }

    /// Someone added me. They have my ID, so I gave it to them or we share a group.
    pub(super) fn on_ask_profile(&mut self, from: &str) {
        let known = self.chats.get(from).is_some_and(|c| c.accepted);
        if Some(from) == self.me.as_deref() || self.v2.profile == Profile::default() || (self.v2.hide_profile && !known) {
            return;
        }
        let t = now();
        self.v2.answered.retain(|_, at| t.saturating_sub(*at) < ANSWER_AGAIN);
        if self.v2.answered.len() < MAX_ANSWERS && !self.v2.answered.contains_key(from) {
            self.v2.answered.insert(from.into(), t);
            self.deliver(&[from.to_string()], control(Body::Profile(self.v2.profile.clone())));
            self.dirty = true;
        }
    }

    // ---------- files, looks ----------

    /// Somebody I know, as a message: text that older apps show too, and that can be pasted where a contact is added.
    pub fn send_contact(&mut self, chat: &str, id: &str) -> Result<(), String> {
        if !self.chats.get(id).is_some_and(|c| c.group.is_none()) || self.is_notes(id) {
            return Err("No longer available".into());
        }
        self.send_text(chat, format!("{CONTACT_PREFIX}{id}:{}", self.title(id)));
        Ok(())
    }

    /// Whether a file of this name may download by itself now.
    fn may_load(&self, name: &str) -> bool {
        // Small, and nobody wants to tap a voice message twice.
        if name.starts_with("voice_") || name.starts_with("sticker_") {
            return true;
        }
        match if is_visual(name) && !is_video(name) { self.v2.load_photos } else { self.v2.load_files } {
            Load::Always => true,
            Load::Wifi => !self.metered,
            Load::Never => false,
        }
    }

    /// A file that just arrived waits for a tap if the user wants that.
    pub(super) fn hold(&self, mut b: MsgBody) -> MsgBody {
        if matches!(&b, MsgBody::File { name, .. } if !self.may_load(name)) {
            b.parts_mut().into_iter().for_each(|f| f.state = FileState::Offered);
        }
        b
    }

    /// Whether this connection costs by the megabyte. The app says so whenever it changes.
    pub fn set_metered(&mut self, on: bool) {
        if std::mem::replace(&mut self.metered, on) != on {
            self.sort_files();
        }
    }

    pub fn set_load(&mut self, photos: Load, files: Load) {
        (self.v2.load_photos, self.v2.load_files) = (photos, files);
        self.sort_files();
        self.dirty = true;
    }

    /// Start what may download now, and leave alone what may no longer. The big ones always wait for a tap.
    fn sort_files(&mut self) {
        let all = self.chats.values().flat_map(|c| &c.msgs).chain(&self.v2.stories);
        let allowed: HashMap<String, bool> = all.filter_map(|m| match &m.body {
            MsgBody::File { name, file, .. } if m.body.size() <= MAX_AUTO as u64 && matches!(file.state, FileState::Waiting | FileState::Offered) => Some((file.id.clone(), self.may_load(name))),
            _ => None,
        }).collect();
        for f in self.chats.values_mut().flat_map(|c| &mut c.msgs).chain(&mut self.v2.stories).flat_map(|m| m.body.parts_mut()) {
            if let Some(on) = allowed.get(&f.id) {
                f.state = if *on { FileState::Waiting } else { FileState::Offered };
                self.dirty = true;
            }
        }
    }

    /// Download a big file now.
    pub fn fetch(&mut self, chat: &str, msg: &str) {
        let msgs = if chat == STORIES { Some(&mut self.v2.stories) } else { self.chats.get_mut(chat).map(|c| &mut c.msgs) };
        let Some(m) = msgs.and_then(|v| v.iter_mut().find(|m| m.id == msg)) else { return };
        for f in m.body.parts_mut().into_iter().filter(|f| f.state == FileState::Offered) {
            f.state = FileState::Waiting;
        }
        self.dirty = true;
    }

    pub fn set_theme(&mut self, chat: &str, theme: &str) {
        if let Some(c) = self.chats.get_mut(chat) {
            c.theme = theme.into();
            self.dirty = true;
        }
    }

    /// My own picture behind the chats, or None.
    pub fn set_wallpaper(&mut self, picture: Option<&[u8]>) {
        self.v2.wallpaper = picture.map(|p| {
            let (f, ct) = FileRef::make(p);
            self.files.insert(f.id.clone(), ct);
            f
        });
        self.tidy = true;
        self.dirty = true;
    }

    // ---------- history for a new device ----------

    /// Everything said so far, except what can be looked at only once. Files are `Lost` in it unless `keep` gives
    /// them a new place.
    pub(crate) fn pack_history(&self, mut keep: impl FnMut(&MsgBody) -> Option<Vec<FileRef>>) -> Result<Vec<u8>, String> {
        let mut chats: BTreeMap<String, Chat> = serde_json::from_value(serde_json::to_value(&self.chats).expect("serialize")).map_err(|e| e.to_string())?;
        for c in chats.values_mut() {
            c.msgs.retain(|m| !m.body.is_once());
            for m in &mut c.msgs {
                let parts = keep(&m.body);
                if let MsgBody::File { file, more, .. } = &mut m.body {
                    let size = more.iter().fold(file.size, |n, p| n.saturating_add(p.size));
                    let mut parts = parts.unwrap_or_else(|| vec![FileRef { size, state: FileState::Lost, ..Default::default() }]).into_iter();
                    *file = parts.next().unwrap_or_default();
                    *more = parts.collect();
                }
                if m.state == State::Sending {
                    m.state = State::Sent;
                }
            }
        }
        serde_json::to_vec(&chats).map_err(|e| e.to_string())
    }

    /// Send `parts` (the packed history) and everything in `files` ahead of it.
    pub(crate) fn send_history(&mut self, device: &str, parts: Vec<FileRef>, files: Vec<String>) {
        let id = b64(random::<16>());
        let all = parts.iter().map(|p| p.id.clone()).chain(files).collect();
        self.upload(&id, all);
        let parts = parts.iter().map(Part::of).collect();
        self.post(device, Job { msg: Some(id), ..control(Body::History { parts }) });
        self.dirty = true;
    }

    /// The downloaded pieces of my history, once all are here.
    pub(crate) fn history_ready(&mut self) -> Option<Vec<FileRef>> {
        let h = &self.v2.history;
        if h.is_empty() || h.iter().any(|f| f.state == FileState::Waiting) {
            return None;
        }
        self.tidy = true;
        self.dirty = true;
        Some(std::mem::take(&mut self.v2.history))
    }

    pub(crate) fn merge_history(&mut self, json: &[u8]) -> Result<(), String> {
        let old: BTreeMap<String, Chat> = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        for (id, mut c) in old {
            c.unread = 0;
            c.mentioned = false;
            match self.chats.get_mut(&id) {
                None => {
                    self.chats.insert(id, c);
                }
                Some(here) => {
                    let have: HashSet<&str> = here.msgs.iter().map(|m| m.id.as_str()).collect();
                    c.msgs.retain(|m| !have.contains(m.id.as_str()));
                    // What arrived here since then is newer.
                    c.msgs.append(&mut here.msgs);
                    here.msgs = c.msgs;
                    (here.pinned, here.muted, here.archived, here.ttl) = (here.pinned || c.pinned, here.muted || c.muted, here.archived || c.archived, here.ttl.or(c.ttl));
                    c.pins.retain(|p| !here.pins.contains(p));
                    c.pins.append(&mut here.pins);
                    here.pins = c.pins;
                }
            }
        }
        self.dirty = true;
        Ok(())
    }

    pub(super) fn on_group_key(&mut self, from: &str, device: &str, g: GroupInfo, session_key: String) -> Result<(), String> {
        let gid = g.id.clone();
        let from_admin = |c: &Self| c.chats.get(&gid).map_or(g.admin == from || g.admin.is_empty() || g.admins.contains(from), |c| c.is_admin(from));
        if from_admin(self) {
            self.apply_group(from, device, g.clone())?;
        }
        let known = self.chats.get(&gid).is_some_and(|c| c.group.as_ref().is_some_and(|m| m.iter().any(|x| x == from)));
        if !known && !self.v2.gone.contains_key(&gid) {
            // The admin's message about this person or group may still be on its way.
            self.keep_early(from, device, Body::GroupKey { group: g, session_key });
            return Ok(());
        }
        let key = SessionKey::from_base64(&session_key).map_err(|e| e.to_string())?;
        let sess = InboundGroupSession::new(&key, vodozemac::megolm::SessionConfig::version_2());
        // Never over an existing one: that would forget which messages were already read.
        let name = group_key(device, &sess.session_id());
        if !self.in_groups.contains_key(&name) {
            for old in self.in_groups.values_mut().filter(|o| o.device == device && o.group == gid && o.until == 0) {
                old.until = now() + OLD_GROUP_KEY;
            }
            self.in_groups.insert(name, InGroup { sender: from.into(), device: device.into(), group: gid, sess, until: 0, seen: HashSet::new() });
        }
        self.dirty = true;
        for (f, p) in std::mem::take(&mut self.stash) {
            if let Err(e) = self.on_payload(&f, &p) {
                self.notice = Some(e);
            }
        }
        self.retry_early();
        Ok(())
    }

    pub(super) fn keep_early(&mut self, from: &str, device: &str, body: Body) {
        let body = json(&body);
        // A full group with its longest name takes 20 KB.
        if body.len() > 64 << 10 {
            return;
        }
        let mut bytes = self.v2.early.iter().map(|e| e.2.len()).sum::<usize>() + body.len();
        while self.v2.early.len() >= MAX_EARLY || bytes > MAX_WAITING {
            bytes -= self.v2.early.remove(0).2.len();
        }
        self.v2.early.push((from.into(), device.into(), body));
        self.dirty = true;
    }

    /// Look again at keys that came before the admin's message.
    pub(super) fn retry_early(&mut self) {
        let member = |c: &Self, from: &str, body: &str| match serde_json::from_str(body) {
            Ok(Body::Group(g)) => c.chats.get(&g.id).is_some_and(|c| c.owner_rev >= g.owner_rev),
            Ok(Body::GroupKey { group, .. }) => c.chats.get(&group.id).is_some_and(|c| c.group.as_ref().is_some_and(|m| m.iter().any(|x| x == from))),
            _ => false,
        };
        while let Some(i) = self.v2.early.iter().position(|(f, _, b)| member(self, f, b)) {
            let (from, device, body) = self.v2.early.remove(i);
            // The device may have been revoked while its key waited here.
            if !self.has_device(&from, &device) {
                continue;
            }
            let done = match serde_json::from_str(&body) {
                Ok(Body::GroupKey { group, session_key }) => self.on_group_key(&from, &device, group, session_key),
                Ok(Body::Group(g)) => self.apply_group(&from, &device, g),
                _ => Ok(()),
            };
            if let Err(e) = done {
                self.notice = Some(e);
            }
        }
    }

    // ---------- reactions, taking back, pin, mute, search ----------

    /// The chat something from `from` belongs in. A copy from my own other device names it itself.
    pub(super) fn route(&self, from: &str, to: &Option<String>, group: &Option<String>) -> Result<String, String> {
        Ok(match group {
            Some(g) => g.clone(),
            None if Some(from) == self.me.as_deref() => to.clone().filter(|t| valid_id(t)).ok_or("sync without recipient")?,
            None => from.to_string(),
        })
    }

    pub(super) fn on_change(&mut self, from: &str, inner: Inner, group: Option<String>) -> Result<(), String> {
        let id = self.route(from, &inner.to, &group)?;
        let Some(c) = self.chats.get_mut(&id) else { return Ok(()) };
        if c.group.is_some() != group.is_some() || c.group.as_ref().is_some_and(|m| !m.iter().any(|x| x == from)) {
            return Err("sender not in group".into());
        }
        let pinned = matches!(&inner.body, Body::Pin { id, on: true } if !c.pins.contains(id));
        let found = c.change(from, &inner.body);
        let pinned = pinned && matches!(&inner.body, Body::Pin { id, .. } if c.pins.contains(id));
        if pinned {
            self.say_pinned(&id, from);
        }
        if let (false, Body::Vote { id: poll, choices }) = (found, inner.body) {
            if poll.len() > MAX_ID {
                return Err("bad vote".into());
            }
            if self.v2.early_votes.len() >= MAX_EARLY_VOTES {
                self.v2.early_votes.remove(0);
            }
            self.v2.early_votes.push((id, from.into(), poll, choices));
        }
        self.tidy = true;
        self.dirty = true;
        Ok(())
    }

    pub(super) fn change(&mut self, chat: &str, body: Body) {
        let Some(me) = self.me.clone().filter(|_| !self.is_blocked(chat)) else { return };
        let Some(c) = self.chats.get_mut(chat).filter(|c| !c.left) else { return };
        c.change(&me, &body);
        self.dispatch(chat, body, None, vec![], None);
        self.tidy = true;
        self.dirty = true;
    }

    /// Empty or the same emoji again takes it back.
    pub fn react(&mut self, chat: &str, msg: &str, emoji: &str) {
        let me = self.me().to_string();
        let had = self.chats.get(chat).and_then(|c| c.msgs.iter().find(|m| m.id == msg)).and_then(|m| m.reactions.get(&me));
        let emoji = if had.is_some_and(|e| e == emoji) { "" } else { emoji };
        self.accept_chat(chat);
        self.change(chat, Body::React { id: msg.into(), emoji: emoji.into() });
    }

    /// Only my own text messages. Everyone in the chat sees that it was edited.
    pub fn edit_message(&mut self, chat: &str, msg: &str, text: &str) {
        let (text, mentions) = self.find_mentions(chat, text.trim());
        let same = |m: &Msg| matches!(&m.body, MsgBody::Text(t) if *t == text) && m.mentions == mentions;
        let Some(m) = self.chats.get(chat).and_then(|c| c.msgs.iter().find(|m| m.id == msg && m.mine)) else { return };
        if text.is_empty() || same(m) {
            return;
        }
        if text.len() > MAX_TEXT {
            self.notice = Some("This message is too long. Send it as a file instead.".into());
            return;
        }
        self.change(chat, Body::Edit { id: msg.into(), text, mentions });
    }

    /// My whole answer to a poll; empty takes it back.
    pub fn vote(&mut self, chat: &str, poll: &str, choices: &[u8]) {
        self.accept_chat(chat);
        self.change(chat, Body::Vote { id: poll.into(), choices: choices.iter().copied().collect() });
    }

    /// Everybody in the chat sees it at the top, and who did it.
    pub fn pin(&mut self, chat: &str, msg: &str, on: bool) {
        self.accept_chat(chat);
        let Some(c) = self.chats.get(chat).filter(|c| !c.left && c.pins.iter().any(|p| p == msg) != on) else { return };
        if on && !c.msgs.iter().any(|m| m.id == msg && can_pin(m)) {
            return;
        }
        self.change(chat, Body::Pin { id: msg.into(), on });
        if on && self.pins(chat).iter().any(|m| m.id == msg) {
            let me = self.me().to_string();
            self.say_pinned(chat, &me);
        }
    }

    fn say_pinned(&mut self, chat: &str, who: &str) {
        let text = if Some(who) == self.me.as_deref() { "You pinned a message".into() } else { format!("Pinned a message: {}", self.name_of(who)) };
        self.system(chat, &text);
    }

    pub fn is_pinned(&self, chat: &str, msg: &str) -> bool {
        self.chats.get(chat).is_some_and(|c| c.pins.iter().any(|p| p == msg))
    }

    /// The pinned messages that are still here, the newest pin last.
    pub fn pins(&self, chat: &str) -> Vec<&Msg> {
        let Some(c) = self.chats.get(chat) else { return vec![] };
        c.pins.iter().filter_map(|p| c.msgs.iter().find(|m| m.id == *p && can_pin(m))).collect()
    }

    /// Only my own polls.
    pub fn close_poll(&mut self, chat: &str, poll: &str) {
        self.change(chat, Body::ClosePoll { id: poll.into() });
    }

    pub(super) fn count_early(&mut self, chat: &str, poll: &str) {
        let (now, later) = std::mem::take(&mut self.v2.early_votes).into_iter().partition(|(c, _, p, _)| c == chat && p == poll);
        self.v2.early_votes = later;
        for (_, from, id, choices) in now {
            if let Some(c) = self.chats.get_mut(chat) {
                c.change(&from, &Body::Vote { id, choices });
            }
        }
    }

    // ---------- read receipts and blocking ----------

    pub(super) fn confirm_read(&mut self, chat: &str, ids: Vec<String>) {
        if !self.is_blocked(chat) && !ids.is_empty() {
            self.v2.reads.entry(chat.into()).or_default().extend(ids);
        }
    }

    /// Only the person I wrote to can confirm it, and only in our own chat.
    pub(super) fn on_receipt(&mut self, from: &str, ids: &[String], state: State) {
        let Some(c) = self.chats.get_mut(from).filter(|c| c.group.is_none()) else { return };
        let ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
        for m in c.msgs.iter_mut().filter(|m| m.mine && !m.id.is_empty() && m.state != State::Read && ids.contains(m.id.as_str())) {
            m.state = state;
        }
        self.dirty = true;
    }

    pub fn is_blocked(&self, id: &str) -> bool {
        self.v2.blocked.contains(id)
    }

    /// On all my devices. The other side isn't told; to them my chat just goes quiet.
    pub fn set_blocked(&mut self, id: &str, on: bool) {
        let me = self.me().to_string();
        if !valid_id(id) || id == me {
            return;
        }
        self.apply_block(id, on);
        self.deliver(&[me], control(Body::Block { id: id.into(), on }));
    }

    pub(super) fn apply_block(&mut self, id: &str, on: bool) {
        if on {
            self.v2.blocked.insert(id.into());
            self.v2.receipts.remove(id);
            self.v2.reads.remove(id);
            // If they are let back in, my profile as it is then goes to them again.
            self.v2.shared.remove(id);
            self.incoming.remove(id);
        } else {
            self.v2.blocked.remove(id);
        }
        self.dirty = true;
    }

    /// `everyone` works on my own messages only; otherwise it just disappears here.
    pub fn delete_message(&mut self, chat: &str, msg: &str, everyone: bool) {
        if everyone {
            self.change(chat, Body::Delete { id: msg.into() });
        } else if let Some(c) = self.chats.get_mut(chat) {
            c.msgs.retain(|m| m.id != msg);
            self.tidy = true;
            self.dirty = true;
        }
    }

    pub fn set_pinned(&mut self, chat: &str, on: bool) {
        if let Some(c) = self.chats.get_mut(chat) {
            c.pinned = on;
            self.dirty = true;
        }
    }

    pub fn set_archived(&mut self, chat: &str, on: bool) {
        if let Some(c) = self.chats.get_mut(chat) {
            c.archived = on;
            c.pinned &= !on;
            self.dirty = true;
        }
    }

    /// Change folder `at`, or None = a new one.
    pub fn set_folder(&mut self, at: Option<usize>, name: &str, chats: Vec<String>) -> Result<(), String> {
        let name = clean_name(name);
        if name.is_empty() {
            return Err("Give the folder a name".into());
        }
        let f = Folder { name, chats: chats.into_iter().filter(|c| self.chats.contains_key(c)).collect() };
        let all = &mut self.v2.folders;
        match at.filter(|i| *i < all.len()) {
            Some(i) => all[i] = f,
            None if all.len() >= MAX_FOLDERS => return Err("There are too many folders".into()),
            None => all.push(f),
        }
        self.dirty = true;
        Ok(())
    }

    pub fn delete_folder(&mut self, at: usize) {
        if at < self.v2.folders.len() {
            self.v2.folders.remove(at);
            self.dirty = true;
        }
    }

    /// Keep a message here and send it at `at` (seconds since 1970), or as soon after as the app is unlocked.
    pub fn send_later(&mut self, chat: &str, text: &str, at: u64) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() || !self.chats.get(chat).is_some_and(|c| !c.left) {
            return Err("No longer available".into());
        }
        if text.len() > MAX_TEXT {
            return Err("This message is too long. Send it as a file instead.".into());
        }
        if at <= now() {
            return Err("Pick a time that is still to come".into());
        }
        self.v2.later.push(Later { id: b64(random::<16>()), chat: chat.into(), at, text: text.into() });
        self.v2.later.sort_by_key(|l| l.at);
        self.dirty = true;
        Ok(())
    }

    /// Take one off the list; it comes back so that the app can send or edit it.
    pub fn take_later(&mut self, id: &str) -> Option<Later> {
        let i = self.v2.later.iter().position(|l| l.id == id)?;
        self.dirty = true;
        Some(self.v2.later.remove(i))
    }

    pub fn send_due(&mut self) {
        let t = now();
        while let Some(l) = self.v2.later.first().filter(|l| l.at <= t).cloned() {
            self.v2.later.remove(0);
            self.dirty = true;
            self.send_text(&l.chat, l.text);
        }
    }

    pub fn set_muted(&mut self, chat: &str, on: bool) {
        if let Some(c) = self.chats.get_mut(chat) {
            c.muted = on;
            self.dirty = true;
        }
    }

    /// Text messages and file names containing `q`, newest first. Runs on this device only.
    pub fn search(&self, q: &str) -> Vec<Hit> {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        let mut v: Vec<Hit> = self
            .chats
            .iter()
            .flat_map(|(id, c)| c.msgs.iter().map(move |m| (id, m)))
            .filter_map(|(id, m)| {
                let t = match &m.body {
                    MsgBody::Text(t) => self.text_of(t, &m.mentions).0,
                    MsgBody::File { name, once: false, .. } => name.clone(),
                    MsgBody::Poll(p) => p.question.clone(),
                    _ => return None,
                };
                t.to_lowercase().contains(&q).then(|| Hit { chat: id.clone(), msg: m.id.clone(), ts: m.ts, text: t })
            })
            .collect();
        v.sort_by_key(|h| std::cmp::Reverse(h.ts));
        v.truncate(100);
        v
    }

    // ---------- profiles ----------

    pub fn profile(&self) -> &Profile {
        &self.v2.profile
    }

    /// Name and photo others see. Sent encrypted, only to people I write to or accept.
    pub fn set_profile(&mut self, name: &str, photo: Option<&[u8]>) -> Result<(), String> {
        if photo.is_some_and(|p| p.len() > MAX_PHOTO) {
            return Err("The picture is too large".into());
        }
        let new = Profile { name: clean_name(name), photo: photo.map(b64).unwrap_or_default() };
        if new == self.v2.profile {
            return Ok(());
        }
        self.v2.profile = new;
        let mut to: Vec<String> = std::mem::take(&mut self.v2.shared).into_iter().collect();
        let wrote = |c: &Chat| c.accepted && !c.left && c.msgs.iter().any(|m| m.mine && !matches!(m.body, MsgBody::System(_)));
        to.extend(self.chats.iter().filter(|(_, c)| wrote(c)).flat_map(|(id, c)| c.group.clone().unwrap_or_else(|| vec![id.clone()])));
        to.sort();
        to.dedup();
        self.send_profile(to);
        self.dirty = true;
        Ok(())
    }

    /// People I now share a group with: ask who they are, and if I came by link, say who I am.
    pub(super) fn meet(&mut self, mut people: Vec<String>, tell: bool) {
        let me = self.me().to_string();
        people.retain(|m| *m != me && !self.is_blocked(m));
        if tell {
            self.share_profile(people.clone());
        }
        people.retain(|m| !self.v2.profiles.contains_key(m));
        if !people.is_empty() {
            self.deliver(&people, control(Body::AskProfile));
        }
    }

    fn send_profile(&mut self, mut to: Vec<String>) {
        let me = self.me().to_string();
        to.retain(|a| *a != me && !self.is_blocked(a));
        self.v2.shared.extend(to.iter().cloned());
        to.push(me); // my other devices
        self.deliver(&to, control(Body::Profile(self.v2.profile.clone())));
    }

    /// Anyone I write to who doesn't have my current profile gets it.
    pub(super) fn share_profile(&mut self, mut to: Vec<String>) {
        to.retain(|a| Some(a) != self.me.as_ref() && !self.v2.shared.contains(a) && !self.is_blocked(a));
        if self.v2.profile != Profile::default() && !to.is_empty() {
            self.send_profile(to);
        }
    }

    pub(super) fn on_profile(&mut self, from: &str, mut p: Profile) {
        p.name = clean_name(&p.name);
        // It is shown before the person is let in, so it has to be small in every way.
        let small = |p: &str| p.len() <= MAX_PHOTO * 4 / 3 + 4 && b64d(p).ok().and_then(|d| crate::clean::jpeg_size(&d)).is_some_and(|(w, h)| w.max(h) <= MAX_PIXELS);
        if !small(&p.photo) {
            p.photo.clear();
        }
        if Some(from) == self.me.as_deref() {
            self.v2.profile = p;
            // The device it was set on told everyone already.
        } else if self.chats.iter().any(|(id, c)| id == from || c.group.as_ref().is_some_and(|m| m.iter().any(|x| x == from))) {
            if !p.name.is_empty() && self.title(from) == short_id(from) {
                // They joined a group before their name was here.
                let (anon, name) = (format!(": {}", short_id(from)), format!(": {}", p.name));
                for m in self.chats.values_mut().filter(|c| c.group.is_some()).flat_map(|c| &mut c.msgs) {
                    if let MsgBody::System(t) = &mut m.body {
                        if let Some(start) = t.strip_suffix(&anon) {
                            *t = format!("{start}{name}");
                        }
                    }
                }
            }
            self.v2.profiles.insert(from.into(), p);
        }
        self.dirty = true;
    }

    /// What to call a chat or a person: the name I gave, else the one they chose.
    pub fn title(&self, id: &str) -> String {
        if self.is_notes(id) {
            return "Saved messages".into();
        }
        self.named(id).or_else(|| self.chosen(id)).unwrap_or_else(|| short_id(id))
    }

    fn named(&self, id: &str) -> Option<String> {
        self.chats.get(id).filter(|c| c.group.is_some() || (c.name != short_id(id) && !c.name.is_empty())).map(|c| c.name.clone())
    }

    fn chosen(&self, id: &str) -> Option<String> {
        self.v2.profiles.get(id).filter(|p| !p.name.is_empty()).map(|p| p.name.clone())
    }

    /// The name shown is the one they chose, and anyone can call themselves anything: the app says so where it matters.
    pub fn self_named(&self, id: &str) -> bool {
        !self.is_notes(id) && self.named(id).is_none() && self.chosen(id).is_some()
    }

    /// Profile photo (JPEG).
    pub fn photo(&self, id: &str) -> Option<Vec<u8>> {
        let p = if Some(id) == self.me.as_deref() { &self.v2.profile } else { self.v2.profiles.get(id)? };
        b64d(&p.photo).ok().filter(|d| !d.is_empty())
    }

    /// Changes when the photo does; cheap enough to ask for every frame.
    pub fn photo_tag(&self, id: &str) -> Option<&str> {
        let p = if Some(id) == self.me.as_deref() { &self.v2.profile } else { self.v2.profiles.get(id)? };
        (!p.photo.is_empty()).then(|| p.photo.get(p.photo.len().saturating_sub(400)..).unwrap_or(&p.photo))
    }

    // ---------- account backup ----------

    pub fn set_backup_key(&mut self, key: Option<[u8; 32]>) {
        let key = key.map(b64);
        if key != self.v2.backup_key {
            if key.is_some() {
                self.v2.backup_at = 0; // the new words don't open an older one
            }
            self.leave_safe();
        }
        self.v2.backup_key = key;
        self.dirty = true;
    }

    pub fn can_backup(&self) -> bool {
        self.is_primary() && self.v2.backup_key.is_some()
    }

    /// The account itself (its key, contacts, groups), encrypted with the recovery phrase. Attachments
    /// and disappearing messages are never in it.
    pub fn backup(&self, messages: bool) -> Result<Vec<u8>, String> {
        self.backup_last(if messages { usize::MAX } else { 0 })
    }

    /// `last`: so many messages of each chat.
    pub(super) fn backup_last(&self, last: usize) -> Result<Vec<u8>, String> {
        let account = self.account_key.as_ref().ok_or("Only the main device can make a backup")?;
        let key = self.v2.backup_key.as_ref().and_then(|k| b64d(k).ok()?.try_into().ok()).ok_or("Create a recovery phrase first")?;
        let list = &self.lists.get(self.me()).ok_or("Not ready yet")?.list;
        let mut chats: BTreeMap<String, Chat> = serde_json::from_value(serde_json::to_value(&self.chats).expect("serialize")).map_err(|e| e.to_string())?;
        for m in chats.values_mut() {
            m.msgs.retain(|m| m.expires.is_none());
            m.msgs.drain(..m.msgs.len().saturating_sub(last));
            for m in &mut m.msgs {
                let size = m.body.size();
                if let MsgBody::File { file, more, .. } = &mut m.body {
                    *file = FileRef { size, state: FileState::Lost, ..Default::default() };
                    more.clear();
                }
                if m.state == State::Sending {
                    m.state = State::Sent;
                }
            }
        }
        let b = Backup {
            account_key: account.to_base64(),
            restore: Restore { main: self.device.clone(), devices: list.devices.iter().map(|d| d.id.clone()).collect(), version: list.version, keep: false },
            names: self.v2.names.clone(),
            chats,
            profile: self.v2.profile.clone(),
            profiles: self.v2.profiles.clone(),
            gone: self.v2.gone.clone(),
            blocked: self.v2.blocked.clone(),
            hide_profile: self.v2.hide_profile,
            default_ttl: self.v2.default_ttl,
            invites: self.v2.invites.clone(),
            folders: self.v2.folders.clone(),
            pass: self.v2.pass.clone(),
            owned: self.v2.owned.clone(),
            safe: self.v2.safe.clone().map(|s| Safe { at: 0, content: String::new(), ..s }),
            server: self.server.clone(),
            proxy: self.v2.proxy.clone(),
        };
        let pt = zeroize::Zeroizing::new(serde_json::to_vec(&b).expect("serialize"));
        Ok([BACKUP_MAGIC, &seal(&key, &pt)].concat())
    }

    /// This device becomes the account's main device. None = wrong phrase or not a backup.
    pub fn from_backup(data: &[u8], key: [u8; 32], device_name: String) -> Option<Self> {
        let pt = zeroize::Zeroizing::new(open(&key, data.strip_prefix(BACKUP_MAGIC)?)?);
        let b: Backup = serde_json::from_slice(&pt).ok()?;
        let me = Ed25519SecretKey::from_base64(&b.account_key).ok()?.public_key().to_base64();
        let mut d = Self::blank(b.server, device_name);
        d.account_key = Some(b.account_key);
        d.me = Some(me);
        d.chats = b.chats;
        d.saved = Saved { restore: Some(b.restore), names: b.names, profile: b.profile, profiles: b.profiles, gone: b.gone, blocked: b.blocked, hide_profile: b.hide_profile, default_ttl: b.default_ttl, invites: b.invites, folders: b.folders, pass: b.pass, owned: b.owned, safe: b.safe, proxy: b.proxy, backup_key: Some(b64(key)), ..Default::default() };
        let mut c = Self::from_disk(d);
        c.v2.names.insert(c.device.clone(), c.device_name.clone());
        c.dirty = true;
        Some(c)
    }

    /// The same from the copy on the server.
    pub fn from_safe(data: &[u8], key: [u8; 32], device_name: String) -> Option<Self> {
        let mut c = Self::from_backup(&crate::envelope::unpad_file(open(&key, data)?)?, key, device_name)?;
        c.v2.restore.as_mut()?.keep = true;
        Some(c)
    }

    pub(super) fn finish_restore(&mut self, list: Option<String>) {
        let (Some(r), Some(me)) = (self.v2.restore.take(), self.me.clone()) else { return };
        // The relay's list is newer if devices were linked or revoked after the backup. An older one is refused.
        let newer = list.and_then(|l| serde_json::from_str::<SignedList>(&l).ok()?.verify()).filter(|l| l.account == me && l.version >= r.version);
        let version = newer.as_ref().map_or(r.version, |l| l.version);
        let ids = newer.map_or(r.devices, |l| l.devices.into_iter().map(|d| d.id).collect());
        // The main device is always first on the list. It is the one being replaced.
        let mut devices = vec![self.device.clone()];
        devices.extend(ids.into_iter().skip(!r.keep as usize).filter(|d| (r.keep || *d != r.main) && *d != self.device));
        devices.truncate(MAX_DEVICES);
        let others = devices.len() > 1;
        self.publish_after(version, devices);
        let names = control(Body::DeviceNames(self.v2.names.clone()));
        self.deliver(&[me], names);
        let mine: Vec<String> = self.chats.keys().filter(|g| self.can_edit(g)).cloned().collect();
        for g in mine {
            self.system(&g, "Restored from a backup. Check that the member list is right.");
        }
        self.notice = Some(if others { "Account restored. Check your linked devices and revoke any you don't recognise." } else { "Account restored" }.into());
        self.dirty = true;
    }
}

/// Who gets a group whose owner leaves. Everyone works it out the same way.
fn heir(members: &[String], admins: &BTreeSet<String>) -> String {
    members.iter().find(|m| admins.contains(*m)).or(members.first()).cloned().unwrap_or_default()
}

/// Admin, group, token, name.
fn invite_parts(code: &str) -> Option<[&str; 4]> {
    let mut p = code.trim().strip_prefix(JOIN_PREFIX)?.splitn(4, ':');
    let parts = [p.next()?, p.next()?, p.next()?, p.next()?];
    (valid_id(parts[0]) && b64d(parts[1]).is_ok_and(|g| g.len() == 16) && !parts[2].is_empty() && parts[2].len() < 100).then_some(parts)
}

impl Chat {
    pub fn is_admin(&self, id: &str) -> bool {
        self.admin == id || self.admins.contains(id)
    }

    /// False if the message isn't here.
    fn change(&mut self, from: &str, body: &Body) -> bool {
        match body {
            Body::React { id, emoji } if emoji.len() <= 40 && !emoji.chars().any(|c| c.is_control() || c.is_ascii_alphabetic()) => {
                let ok = |m: &&mut Msg| m.id == *id && !matches!(m.body, MsgBody::System(_) | MsgBody::Deleted);
                let Some(m) = self.msgs.iter_mut().find(ok) else { return false };
                if emoji.is_empty() {
                    m.reactions.remove(from);
                } else {
                    m.reactions.insert(from.into(), emoji.clone());
                }
            }
            Body::Delete { id } => {
                let ok = |m: &&mut Msg| m.id == *id && m.sender == from && !matches!(m.body, MsgBody::System(_));
                let Some(m) = self.msgs.iter_mut().find(ok) else { return false };
                m.body = MsgBody::Deleted;
                m.reactions.clear();
                m.reply = None;
                self.pins.retain(|p| p != id);
            }
            Body::Vote { id, choices } => {
                let Some(m) = self.msgs.iter_mut().find(|m| m.id == *id) else { return false };
                let MsgBody::Poll(p) = &mut m.body else { return true };
                let sane = choices.iter().all(|c| usize::from(*c) < p.options.len()) && (p.multi || choices.len() <= 1);
                if !p.closed && sane {
                    if choices.is_empty() {
                        p.votes.remove(from);
                    } else {
                        p.votes.insert(from.into(), choices.clone());
                    }
                }
            }
            Body::ClosePoll { id } => {
                if let Some(MsgBody::Poll(p)) = self.msgs.iter_mut().find(|m| m.id == *id && m.sender == from).map(|m| &mut m.body) {
                    p.closed = true;
                }
            }
            Body::Edit { id, text, mentions } if !text.is_empty() && text.len() <= MAX_TEXT => {
                let ok = |m: &&mut Msg| m.id == *id && m.sender == from && matches!(m.body, MsgBody::Text(_));
                let Some(m) = self.msgs.iter_mut().find(ok) else { return false };
                m.body = MsgBody::Text(text.clone());
                m.mentions = mentions.iter().filter(|m| m.len() <= MAX_ID).take(MAX_MENTIONS).cloned().collect();
                m.edited = true;
            }
            Body::Pin { id, on } => {
                self.pins.retain(|p| p != id);
                if *on && self.msgs.iter().any(|m| m.id == *id && can_pin(m)) {
                    self.pins.push(id.clone());
                    self.pins.drain(..self.pins.len().saturating_sub(MAX_PINS));
                }
            }
            _ => {}
        }
        true
    }
}
