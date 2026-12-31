//! One unlocked profile: engine state + encrypted file + relay connection.
mod desk;
mod safe;
mod team;
pub use desk::{Asked, Case, CaseNote, Line, News, OpenCase, Report, Tickets};
pub use proto::desk::Bulletin;
pub use team::{digits, Order, Owned};

use crate::chat::{prepare, Core, FileRef, FileState, Item, MsgBody, Queued, STORIES};
use crate::net::{self, Event, Net, Outcome, Req};
use crate::store::{self, Vault};
use crate::tor::TOR;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub type Notify = Box<dyn Fn() + Send + Sync>;
type Shared = std::sync::Arc<dyn Fn() + Send + Sync>;

pub struct Client {
    pub core: Core,
    vault: Vault,
    path: PathBuf,
    net: Net,
    notify: Shared,
    /// The duress password was used: the profile is gone and this is a new, empty one.
    pub wiped: bool,
    /// Since when this device is signing out.
    pub leaving: Option<Instant>,
    pub online: bool,
    retried: Instant,
    /// When a call without a connection last hurried the way to the relay along.
    hurried: Instant,
    /// Outbox entry and attachment on their way right now; one at a time keeps messages in order.
    sending: Option<u64>,
    getting: Option<String>,
    /// The same for a call, which has a line of its own; and the way for its sound and picture.
    calling: Option<u64>,
    turn: Turn,
    pub tickets: Tickets,
    ear: Option<desk::Ear>,
    safe: safe::Safe,
    /// The call, and which of its connections, that `call_setup` was already given out for.
    begun: Option<(String, u32)>,
    /// The connections of a group call that `room_setup` was already given out for.
    linked: HashSet<String>,
    /// After a failure, wait until then before the next try.
    resume: Instant,
    /// Lookups without an answer yet, and downloads that failed; both forgotten at every retry.
    asked: HashSet<String>,
    skip: HashSet<String>,
    /// Two copies running on one profile would overwrite each other's keys.
    _lock: std::fs::File,
}

#[derive(Default)]
enum Turn {
    #[default]
    None,
    Asked,
    Got(proto::Turn),
    Failed,
}

/// What WebRTC needs to begin.
pub struct CallSetup {
    pub turn: proto::Turn,
    pub key: Vec<u8>,
    /// Their half, when I'm the one who answers.
    pub offer: Option<String>,
}

/// The same for one of the connections of a group call.
pub struct LinkSetup {
    pub link: String,
    pub setup: CallSetup,
}

pub const MIN_PASSWORD: usize = 8;
/// Newest attachments that go along to a new device, in bytes.
const HISTORY_FILES: u64 = 50 << 20;
const BAD_PROXY: &str = "Use host:port for the proxy, for example 127.0.0.1:9050 for Tor";
const BAD_SERVER: &str = "Use a wss:// address. Plain ws:// is only for this computer or your home network.";

fn lock(path: &std::path::Path) -> Result<std::fs::File, String> {
    let f = std::fs::File::create(path.with_extension("lock")).map_err(|e| e.to_string())?;
    match f.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => Err("This profile is already open in another window".into()),
        // Not every file system has locks; better to run without than not at all.
        _ => Ok(f),
    }
}

/// Our name for an attachment, without what marks a half-written one.
fn blob_name(f: &std::fs::DirEntry) -> Option<String> {
    let name = f.file_name().to_string_lossy().to_string();
    // Only what we made ourselves.
    proto::valid_blob(name.trim_end_matches(".tmp").trim_end_matches(".part")).then_some(name)
}

/// A file encrypted and on disk, but in no chat yet.
pub struct Packed {
    name: String,
    parts: Vec<FileRef>,
    looks: u8,
}

/// The slow half of sending a file. `looks`: a photo or video that can be looked at once or twice; 0 = any file, for good. `dir`: `Client::files_dir`. Needs no lock on the profile.
pub fn pack(dir: &Path, name: String, data: &[u8], looks: u8) -> Result<Packed, String> {
    let (name, pieces) = prepare(name, data)?;
    if looks > 0 && !crate::chat::is_visual(&name) {
        return Err("Only a photo or a video can be sent to view once".into());
    }
    let run = || -> std::io::Result<Vec<FileRef>> {
        std::fs::create_dir_all(dir)?;
        pieces.into_iter().map(|(f, ct)| store::write(&dir.join(format!("{}.part", f.id)), &ct).map(|()| f)).collect()
    };
    Ok(Packed { parts: run().map_err(|e| format!("Couldn't save: {e}"))?, name, looks })
}

/// Reads an attachment piece by piece, so a big video never sits in memory whole.
pub struct Reader {
    dir: PathBuf,
    parts: Vec<FileRef>,
    /// The piece read last.
    at: Option<(usize, Vec<u8>)>,
    /// All of it, when it is no longer on disk.
    held: Option<zeroize::Zeroizing<Vec<u8>>>,
}

impl Reader {
    pub fn size(&self) -> u64 {
        if let Some(d) = &self.held {
            return d.len() as u64;
        }
        self.parts.iter().map(|p| p.size).sum()
    }

    fn part(&mut self, i: usize) -> Option<&[u8]> {
        if self.at.as_ref().is_none_or(|(n, _)| *n != i) {
            self.at = None;
            let data = read_part(&self.dir, self.parts.get(i)?)?;
            self.at = Some((i, data));
        }
        self.at.as_ref().map(|(_, d)| d.as_slice())
    }

    /// Up to `len` bytes from `offset`; empty at the end. None = damaged or gone.
    pub fn read(&mut self, offset: u64, len: usize) -> Option<Vec<u8>> {
        if let Some(d) = &self.held {
            let from = offset.min(d.len() as u64) as usize;
            return Some(d[from..d.len().min(from.saturating_add(len))].to_vec());
        }
        let mut start = 0;
        for i in 0..self.parts.len() {
            let end = start + self.parts[i].size;
            if offset < end {
                let d = self.part(i)?;
                let from = (offset - start) as usize;
                return Some(d.get(from..d.len().min(from.saturating_add(len)))?.to_vec());
            }
            start = end;
        }
        Some(vec![])
    }

    pub fn write_to(&mut self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        for i in 0..self.parts.len() {
            out.write_all(self.part(i).ok_or(std::io::ErrorKind::InvalidData)?)?;
        }
        out.flush()
    }
}

fn read_part(dir: &Path, f: &FileRef) -> Option<Vec<u8>> {
    // The id came from the other side; it becomes a path.
    if !proto::valid_blob(&f.id) {
        return None;
    }
    // The size is what the sender said; the pieces must really add up to it.
    f.open(&std::fs::read(dir.join(&f.id)).ok()?).filter(|d| d.len() as u64 == f.size)
}

/// What the duress password reveals: enough to look like a normal, new profile.
#[derive(serde::Serialize, serde::Deserialize)]
struct Decoy {
    server: String,
    proxy: Option<String>,
    name: String,
}

fn check(server: &str, proxy: Option<&str>) -> Result<(), String> {
    if proxy.is_some_and(|p| !net::valid_proxy(p)) {
        return Err(BAD_PROXY.into());
    }
    if !net::valid_server(server, proxy.is_some()) {
        return Err(BAD_SERVER.into());
    }
    Ok(())
}

/// Delete a profile and its attachments.
fn erase(path: &std::path::Path) {
    // shortcut: plain delete; flash storage may keep old blocks, but they are AES-GCM ciphertext.
    // The keys go first: without them the attachments are noise.
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(path.with_extension("tmp"));
    let files = path.with_extension("files");
    for f in std::fs::read_dir(&files).into_iter().flatten().flatten() {
        if blob_name(&f).is_some() {
            let _ = std::fs::remove_file(f.path());
        }
    }
    let _ = std::fs::remove_dir(files);
}

impl Client {
    /// `link`: start as a device waiting to be linked instead of a new account.
    pub fn create(path: PathBuf, pass: &str, server: String, device_name: String, link: bool, notify: Notify) -> Result<Self, String> {
        Self::create_via(path, pass, server, None, device_name, link, notify)
    }

    /// `proxy`: SOCKS5 host:port, used from the very first connection.
    pub fn create_via(path: PathBuf, pass: &str, server: String, proxy: Option<String>, device_name: String, link: bool, notify: Notify) -> Result<Self, String> {
        if pass.chars().count() < MIN_PASSWORD {
            return Err("Password is too short".into());
        }
        check(&server, proxy.as_deref())?;
        let lock = lock(&path)?;
        Self::fresh(path, lock, Vault::create(pass), server, proxy, device_name, link, notify)
    }

    #[allow(clippy::too_many_arguments)]
    fn fresh(path: PathBuf, lock: std::fs::File, vault: Vault, server: String, proxy: Option<String>, device_name: String, link: bool, notify: Notify) -> Result<Self, String> {
        let mut core = if link { Core::new_unlinked(server, device_name) } else { Core::new_account(server, device_name) };
        core.v2.proxy = proxy;
        let mut c = Self::start(path, lock, vault, core, notify);
        c.core.dirty = true;
        c.save()?;
        Ok(c)
    }

    pub fn unlock(path: PathBuf, pass: &str, notify: Notify) -> Result<Self, String> {
        // One Argon2 run whatever the password is, so the time taken says nothing.
        let Some(key) = store::password_key(&path, pass).map_err(|e| e.to_string())? else { return Err("Wrong password".into()) };
        match store::duress(&path, &key).and_then(|(t, v)| Some((serde_json::from_str::<Decoy>(&t).ok()?, v))) {
            Some((d, vault)) => {
                let lock = lock(&path)?;
                erase(&path);
                let mut c = Self::fresh(path, lock, vault, d.server, d.proxy, d.name, false, notify)?;
                c.wiped = true;
                Ok(c)
            }
            None => Self::open(|p| Vault::unlock_with_key(p, key), path, notify),
        }
    }

    /// Make a new profile from a backup file and the recovery phrase. This becomes the main device.
    pub fn restore(path: PathBuf, backup: &[u8], phrase: &str, extra: &str, new_pass: &str, device_name: String, notify: Notify) -> Result<Self, String> {
        if new_pass.chars().count() < MIN_PASSWORD {
            return Err("Password is too short".into());
        }
        if path.exists() {
            return Err("There is already a profile here".into());
        }
        let core = store::backup_key(phrase, extra).and_then(|k| Core::from_backup(backup, k, device_name)).ok_or("That recovery phrase doesn't open this backup")?;
        Self::restored(path, core, phrase, new_pass, notify)
    }

    /// See `Core::backup`.
    pub fn backup(&self, messages: bool) -> Result<Vec<u8>, String> {
        self.core.backup(messages)
    }

    /// Make another device of mine the main one. The password, because whoever has that device then has the account. Slow (Argon2id).
    pub fn hand_over(&mut self, password: &str, device: &str) -> Result<(), String> {
        if !self.vault.is_password(password) {
            return Err("Wrong password".into());
        }
        self.core.hand_over(device)?;
        self.save()
    }

    /// The same for a new device that shows its link code: linked with everything said so far, then the main one.
    pub fn move_to(&mut self, password: &str, code: &str) -> Result<(), String> {
        if !self.vault.is_password(password) {
            return Err("Wrong password".into());
        }
        let device = self.core.link_device(code)?;
        self.send_history(&device)?;
        self.core.hand_over(&device)?;
        self.save()
    }

    /// Typed instead of the password, `duress` erases this profile and opens an empty one. Slow (Argon2id).
    pub fn set_duress(&mut self, password: &str, duress: &str) -> Result<(), String> {
        if duress.chars().count() < MIN_PASSWORD {
            return Err("Password is too short".into());
        }
        if !self.vault.is_password(password) {
            return Err("Wrong password".into());
        }
        if password == duress {
            return Err("Choose a different password from your own".into());
        }
        // shortcut: the empty profile uses the server and proxy set at this moment; set it again after changing them.
        let decoy = Decoy { server: self.core.server.clone(), proxy: self.core.v2.proxy.clone(), name: self.core.device_name.clone() };
        self.vault.set_duress(duress, &serde_json::to_string(&decoy).expect("serialize"))?;
        self.core.v2.has_duress = true;
        self.save()
    }

    pub fn remove_duress(&mut self) -> Result<(), String> {
        self.vault.remove_duress();
        self.core.v2.has_duress = false;
        self.save()
    }

    pub fn unlock_with_key(path: PathBuf, key: [u8; 32], notify: Notify) -> Result<Self, String> {
        Self::open(|p| Vault::unlock_with_key(p, key), path, notify)
    }

    /// The storage key, only so the phone can wrap it in its secure hardware for quick unlock.
    pub fn data_key(&self) -> [u8; 32] {
        self.vault.key
    }

    /// The same, for turning the app lock off: only for someone who knows the password.
    pub fn open_key(&self, password: &str) -> Result<[u8; 32], String> {
        self.vault.is_password(password).then_some(self.vault.key).ok_or("Wrong password".into())
    }

    /// Forgot the password: open with the recovery phrase and set a new one. The phrase stays valid.
    pub fn recover(path: PathBuf, phrase: &str, new_pass: &str, notify: Notify) -> Result<Self, String> {
        if new_pass.chars().count() < MIN_PASSWORD {
            return Err("Password is too short".into());
        }
        let lock = lock(&path)?;
        match Vault::recover(&path, phrase, new_pass) {
            Ok(Some((v, bytes))) => {
                let mut c = Self::start(path, lock, v, Core::load(&zeroize::Zeroizing::new(bytes))?, notify);
                if !c.core.can_backup() {
                    c.core.set_backup_key(store::backup_key(phrase, "")); // from before there were backups
                }
                c.core.v2.has_duress = false; // it was tied to the forgotten password's salt
                c.save()?;
                Ok(c)
            }
            Ok(None) => Err("That recovery phrase doesn't open this profile".into()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn has_recovery(&self) -> bool {
        self.vault.has_recovery()
    }

    /// Returns the new 12 words, to be shown once. Replaces any older phrase. Slow (Argon2id).
    /// `extra`: see `store::backup_key`. The password, so an unlocked app left on a table can't hand out a way in.
    pub fn create_recovery(&mut self, password: &str, extra: &str) -> Result<String, String> {
        if !self.vault.is_password(password) {
            return Err("Wrong password".into());
        }
        let phrase = store::new_phrase();
        self.use_phrase(&phrase, extra)?;
        Ok(phrase)
    }

    pub fn remove_recovery(&mut self) -> Result<(), String> {
        self.vault.remove_recovery();
        self.core.set_backup_key(None);
        self.safe.next = Instant::now();
        self.save()
    }

    fn open(vault: impl FnOnce(&std::path::Path) -> std::io::Result<Option<(Vault, Vec<u8>)>>, path: PathBuf, notify: Notify) -> Result<Self, String> {
        // Before reading, or the state could be one another copy is about to replace.
        let lock = lock(&path)?;
        match vault(&path) {
            Ok(Some((v, bytes))) => Ok(Self::start(path, lock, v, Core::load(&zeroize::Zeroizing::new(bytes))?, notify)),
            Ok(None) => Err("Wrong password".into()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn start(path: PathBuf, lock: std::fs::File, vault: Vault, core: Core, notify: Notify) -> Self {
        let notify: Shared = notify.into();
        let net = net::spawn(core.server.clone(), core.v2.proxy.clone(), notify.clone());
        let now = Instant::now();
        // Files that were being prepared when the app last stopped.
        for f in std::fs::read_dir(path.with_extension("files")).into_iter().flatten().flatten() {
            if blob_name(&f).is_some_and(|n| n.ends_with(".part")) {
                let _ = std::fs::remove_file(f.path());
            }
        }
        Client { core, vault, path, net, notify, wiped: false, leaving: None, online: false, retried: now, hurried: now, sending: None, getting: None,
            calling: None,
            turn: Turn::None,
            tickets: Tickets::default(),
            ear: None,
            safe: safe::Safe::new(),
            begun: None, linked: HashSet::new(), resume: now, asked: HashSet::new(), skip: HashSet::new(), _lock: lock }
    }

    /// Reconnects right away.
    pub fn set_server(&mut self, url: &str) -> Result<(), String> {
        self.set_network(url, self.core.v2.proxy.clone().as_deref())
    }

    /// SOCKS5 host:port for everything sent to the relay, `TOR`, or None. Reconnects right away.
    pub fn set_proxy(&mut self, proxy: Option<&str>) -> Result<(), String> {
        self.set_network(&self.core.server.clone(), proxy)
    }

    /// Server and proxy together; an empty proxy means none.
    pub fn set_network(&mut self, server: &str, proxy: Option<&str>) -> Result<(), String> {
        let server = server.trim().to_string();
        let proxy = proxy.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        check(&server, proxy.as_deref())?;
        if server == self.core.server && proxy == self.core.v2.proxy {
            return Ok(());
        }
        let left_tor = self.core.v2.proxy.as_deref() == Some(TOR) && proxy.as_deref() != Some(TOR);
        (self.core.server, self.core.v2.proxy) = (server, proxy);
        self.core.dirty = true;
        // Dropping the old one closes its connection; anything half sent goes again and is recognised there.
        self.net = net::spawn(self.core.server.clone(), self.core.v2.proxy.clone(), self.notify.clone());
        self.ear = None;
        (self.online, self.sending, self.getting, self.resume) = (false, None, None, Instant::now());
        self.asked.clear();
        if left_tor {
            crate::tor::stop();
        }
        Ok(())
    }

    /// What goes along with a report, if the user leaves it switched on.
    pub fn report(&self, app: &str) -> String {
        let way = if self.uses_tor() { "Tor" } else if self.core.v2.proxy.is_some() { "proxy" } else { "direct" };
        let state = if self.online { "online" } else { "offline" };
        let recent: String = self.core.recent().map(|n| format!("\n- {n}")).collect();
        format!("{app}\nConnection: {state}, {way}{}{recent}", if recent.is_empty() { "" } else { "\nLast messages from the app:" })
    }

    /// Everything goes through the app's own Tor.
    pub fn uses_tor(&self) -> bool {
        self.core.v2.proxy.as_deref() == Some(TOR)
    }

    pub fn files_dir(&self) -> PathBuf {
        self.path.with_extension("files")
    }

    /// The contents of an attachment, decrypted. None = not here (yet).
    pub fn file(&self, f: &FileRef) -> Option<Vec<u8>> {
        match self.core.files.get(&f.id) {
            Some(ct) => f.open(ct),
            None => read_part(&self.files_dir(), f),
        }
    }

    fn body(&self, chat: &str, msg: &str) -> Option<&MsgBody> {
        let msgs = if chat == STORIES { &self.core.v2.stories } else { &self.core.chats.get(chat)?.msgs };
        msgs.iter().find(|m| m.id == msg).map(|m| &m.body)
    }

    /// The whole attached file. Not a view-once photo: that is `open_once`.
    pub fn content(&self, chat: &str, msg: &str) -> Option<Vec<u8>> {
        let b = self.body(chat, msg).filter(|b| !b.is_once() && !b.parts().is_empty())?;
        let parts: Option<Vec<_>> = b.parts().into_iter().map(|p| self.file(p)).collect();
        parts.map(|p| p.concat())
    }

    /// How long a voice message is.
    pub fn voice_length(&self, chat: &str, msg: &str) -> Option<Duration> {
        crate::voice::length(&self.content(chat, msg)?)
    }

    /// Nobody is looking: leave it to the relay to keep the connection open, so the phone can sleep.
    pub fn rest(&self, on: bool) {
        let _ = self.net.ws.send(net::Out::Rest(on));
    }

    /// The network changed or the phone woke up: a dead connection is noticed and replaced at once.
    pub fn check_connection(&self) {
        let _ = self.net.ws.send(net::Out::Check);
        self.poke_ear();
    }

    /// For a file that may be too big for `content`.
    pub fn reader(&mut self, chat: &str, msg: &str) -> Option<Reader> {
        let b = self.body(chat, msg).filter(|b| !b.is_once() && !b.parts().is_empty() && b.file_state() == FileState::Ready)?;
        let parts: Vec<FileRef> = b.parts().into_iter().cloned().collect();
        if parts.iter().any(|p| self.core.files.contains_key(&p.id)) {
            self.save().ok()?;
        }
        Some(Reader { dir: self.files_dir(), parts, at: None, held: None })
    }

    /// A view-once photo or video, for one look at it. After the last one it is gone from the disk before this returns.
    pub fn open_once(&mut self, chat: &str, msg: &str) -> Result<Vec<u8>, String> {
        let gone = "No longer available";
        let parts: Vec<FileRef> = self.body(chat, msg).filter(|b| b.is_once()).ok_or(gone)?.parts().into_iter().cloned().collect();
        let data: Option<Vec<_>> = parts.iter().map(|p| self.file(p)).collect();
        let data = data.ok_or(gone)?.concat();
        self.core.opened(chat, msg);
        self.save()?;
        Ok(data)
    }

    /// The same, to be read bit by bit: a video would be too much at once for the phone's app.
    pub fn watch_once(&mut self, chat: &str, msg: &str) -> Result<Reader, String> {
        let data = self.open_once(chat, msg)?;
        Ok(Reader { dir: PathBuf::new(), parts: vec![], at: None, held: Some(data.into()) })
    }

    /// The quick half of sending a file.
    pub fn send_packed(&mut self, chat: &str, p: Packed) -> Result<(), String> {
        let looks = p.looks;
        let (name, parts) = self.unpack(p)?;
        self.core.send_parts(chat, name, parts, looks);
        Ok(())
    }

    /// The same as a story.
    pub fn story_packed(&mut self, p: Packed) -> Result<(), String> {
        let (name, parts) = self.unpack(p)?;
        self.core.story_file(name, parts)
    }

    fn unpack(&mut self, p: Packed) -> Result<(String, Vec<FileRef>), String> {
        let dir = self.files_dir();
        for f in &p.parts {
            std::fs::rename(dir.join(format!("{}.part", f.id)), dir.join(&f.id)).map_err(|e| format!("Couldn't save: {e}"))?;
        }
        Ok((p.name, p.parts))
    }

    /// `history`: also send it what was said before, with the newest files.
    pub fn link_device(&mut self, code: &str, history: bool) -> Result<(), String> {
        let device = self.core.link_device(code)?;
        if history {
            self.send_history(&device)?;
        }
        Ok(())
    }

    fn send_history(&mut self, device: &str) -> Result<(), String> {
        let mut files: Vec<(u64, &MsgBody)> =
            self.core.chats.values().flat_map(|c| &c.msgs).filter(|m| !m.body.is_once() && !m.body.parts().is_empty() && m.body.file_state() == FileState::Ready).map(|m| (m.ts, &m.body)).collect();
        files.sort_by_key(|(ts, _)| std::cmp::Reverse(*ts));
        let (mut left, mut moved, mut cts) = (HISTORY_FILES, std::collections::HashMap::new(), vec![]);
        for (_, b) in files {
            let Some(rest) = left.checked_sub(b.size()) else { continue };
            // Encrypted anew: the relay must not recognise a file it has carried before.
            let parts: Option<Vec<_>> = b.parts().into_iter().map(|p| self.file(p).map(|d| FileRef::make(&d))).collect();
            let Some(parts) = parts else { continue };
            left = rest;
            let mut refs = vec![];
            for (mut f, ct) in parts {
                cts.push((f.id.clone(), ct));
                f.state = FileState::Waiting;
                refs.push(f);
            }
            moved.insert(b.parts()[0].id.clone(), refs);
        }
        let json = zeroize::Zeroizing::new(self.core.pack_history(|b| moved.remove(&b.parts().first()?.id))?);
        let ids = cts.iter().map(|(id, _)| id.clone()).collect();
        self.core.files.extend(cts);
        let (parts, cts): (Vec<_>, Vec<_>) = FileRef::cut(&json).into_iter().unzip();
        self.core.files.extend(parts.iter().map(|p| p.id.clone()).zip(cts));
        self.core.send_history(device, parts, ids);
        self.save()
    }

    fn take_history(&mut self) {
        let Some(parts) = self.core.history_ready() else { return };
        let json: Option<Vec<_>> = parts.iter().map(|p| self.file(p)).collect();
        let done = json.ok_or_else(|| "No longer available".to_string()).and_then(|j| self.core.merge_history(&zeroize::Zeroizing::new(j.concat())));
        self.core.notice = Some(if done.is_ok() { "Chat history is here" } else { "The chat history couldn't be copied" }.into());
    }

    pub fn wallpaper(&self) -> Option<Vec<u8>> {
        self.file(self.core.v2.wallpaper.as_ref()?)
    }

    /// Send a message on to other chats, as new messages of mine: they don't say where it came from.
    pub fn forward(&mut self, chat: &str, msg: &str, to: &[String]) -> Result<(), String> {
        let m = self.core.chats.get(chat).and_then(|c| c.msgs.iter().find(|m| m.id == msg)).ok_or("No longer available")?;
        match m.body.clone() {
            MsgBody::Text(t) => {
                let (t, _) = self.core.text_of(&t, &m.mentions.clone());
                to.iter().for_each(|c| self.core.send_text(c, t.clone()));
            }
            MsgBody::Poll(p) => {
                for c in to {
                    self.core.send_poll(c, &p.question, p.options.clone(), p.multi)?;
                }
            }
            MsgBody::File { name, once: false, .. } => {
                let data = self.content(chat, msg).ok_or("File not found")?;
                for c in to {
                    let p = pack(&self.files_dir(), name.clone(), &data, 0)?;
                    self.send_packed(c, p)?;
                }
            }
            _ => return Err("No longer available".into()),
        }
        Ok(())
    }

    fn save(&mut self) -> Result<(), String> {
        let run = || -> std::io::Result<()> {
            // Files first: the state must never point at one that isn't there.
            if !self.core.files.is_empty() {
                std::fs::create_dir_all(self.files_dir())?;
            }
            for (id, ct) in &self.core.files {
                store::write(&self.files_dir().join(id), ct)?;
            }
            self.vault.save(&self.path, &zeroize::Zeroizing::new(self.core.to_disk()))
        };
        run().map_err(|e| format!("Couldn't save: {e}"))?;
        self.core.files.clear();
        self.core.dirty = false;
        if std::mem::take(&mut self.core.tidy) {
            self.delete_unused_files();
        }
        Ok(())
    }

    fn delete_unused_files(&self) {
        let Ok(dir) = std::fs::read_dir(self.files_dir()) else { return };
        let used = self.core.file_ids();
        for f in dir.flatten() {
            // A `.part` is still being prepared.
            if blob_name(&f).is_some_and(|n| !n.ends_with(".part") && !used.contains(&n)) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }

    /// Process network events, expire messages, persist, then send.
    /// Returns false once this device was revoked or signed out, and its data wiped.
    pub fn pump(&mut self) -> bool {
        while let Ok(ev) = self.net.events.try_recv() {
            match ev {
                Event::Server(m) => {
                    if matches!(m, proto::S2C::Ready { .. }) {
                        self.online = true;
                        self.resume = Instant::now();
                        self.asked.clear();
                        self.poke_ear();
                        if matches!(self.turn, Turn::Failed) {
                            self.turn = Turn::None;
                        }
                    }
                    self.core.on_server(m);
                }
                Event::Disconnected => self.online = false,
                Event::Keys(id, keys) => {
                    self.asked.remove(&id);
                    self.core.on_keys(id, keys);
                }
                Event::Devices(account, list) => {
                    self.asked.remove(&account);
                    self.core.on_devices(account, list);
                }
                Event::Turn(t) => match t {
                    Some(t) if self.core.busy() => self.turn = Turn::Got(t),
                    None if self.core.busy() => {
                        // Those I'm already connected to stay; `retry` asks again.
                        self.turn = Turn::Failed;
                        // A call that goes on asked for the time it breaks, or is trying for a minute anyway.
                        if self.core.call.as_ref().is_some_and(|c| !matches!(c.step, crate::chat::Step::Live(_)) && self.begun != Some((c.id.clone(), c.round))) {
                            self.core.call_failed();
                        }
                        if self.core.room.as_ref().is_none_or(|r| !r.ringing && r.live.is_none()) {
                            self.core.notice = Some("The server can't carry calls yet".into());
                            self.core.end_room();
                        }
                    }
                    _ => {}
                },
                Event::Item(n, r) if self.calling == Some(n) => {
                    self.calling = None;
                    self.core.item_done(n, r);
                }
                Event::Item(n, r) => {
                    self.sending = None;
                    if r == Outcome::Offline || r == Outcome::Later {
                        self.resume = Instant::now() + Duration::from_secs(if r == Outcome::Offline { 5 } else { 1 });
                    }
                    self.core.item_done(n, r);
                }
                Event::Post(asked, got) => self.ticket_answer(asked, got),
                Event::File(id, r) => {
                    self.getting = None;
                    match r {
                        Ok(ct) => self.core.downloaded(&id, ct),
                        Err(()) => {
                            self.skip.insert(id);
                        }
                    }
                }
            }
        }
        // What still waits to be sent gets a few seconds; the last word to the relay a moment.
        let left = self.leaving.is_some_and(|t| !self.online || t.elapsed() > Duration::from_secs(if self.core.all_sent() { 0 } else { 5 }) + Duration::from_millis(500));
        if self.core.revoked || left {
            self.wipe();
            return false;
        }
        self.core.sweep();
        self.core.send_due();
        self.take_history();
        self.tend_safe();
        self.core.flush_receipts();
        // The waits between tries grow to half a minute, and a broken call has only one.
        if !self.online && self.hurried.elapsed() >= Duration::from_secs(3) && self.core.call.as_ref().is_some_and(|c| c.lost.is_some()) {
            self.hurried = Instant::now();
            self.check_connection();
        }
        if self.online && self.retried.elapsed() >= Duration::from_secs(20) {
            self.retried = Instant::now();
            if matches!(self.turn, Turn::Failed) {
                self.turn = Turn::None;
            }
            self.asked.clear();
            self.skip.clear();
            self.core.retry();
        }
        if self.core.dirty {
            if let Err(e) = self.save() {
                self.core.notice = Some(e);
            }
        }
        // Acks and messages go out only after state is on disk, so a crash can neither lose a message
        // nor encrypt two of them with the same key.
        if !self.core.dirty {
            self.send();
        }
        true
    }

    fn send(&mut self) {
        for o in self.core.out.drain(..) {
            let _ = self.net.ws.send(o);
        }
        let http = |r| {
            let _ = self.net.http.send(r);
        };
        for id in std::mem::take(&mut self.core.want_keys) {
            if self.asked.insert(id.clone()) {
                http(Req::Keys(id));
            }
        }
        for id in std::mem::take(&mut self.core.want_devices) {
            if self.asked.insert(id.clone()) {
                http(Req::Devices(id));
            }
        }
        match self.core.busy() {
            false => self.turn = Turn::None,
            // Asked for while it still rings, so answering is quick.
            true if matches!(self.turn, Turn::None) => {
                self.turn = Turn::Asked;
                let _ = self.net.fast.send(Req::Turn);
            }
            _ => {}
        }
        if self.calling.is_none() {
            if let Some(Queued { n, item: Item::Send { to, payload, quiet, live, .. }, .. }) = self.core.next_call_item().cloned() {
                let _ = self.net.fast.send(Req::Send { n, body: serde_json::to_string(&proto::Send { to, payload, quiet, live }).expect("serialize") });
                self.calling = Some(n);
            }
        }
        if self.sending.is_none() && Instant::now() >= self.resume {
            if let Some(q) = self.core.next_item() {
                let n = q.n;
                http(match q.item.clone() {
                    Item::Send { to, payload, quiet, live, .. } => Req::Send { n, body: serde_json::to_string(&proto::Send { to, payload, quiet, live }).expect("serialize") },
                    Item::Upload { id, .. } => Req::Upload { n, path: self.path.with_extension("files").join(&id), id },
                    Item::Reads { id, count } => Req::Reads { n, id, count },
                    Item::Done { id } => Req::Done { n, id },
                });
                self.sending = Some(n);
            }
        }
        if self.getting.is_none() && self.online {
            if let Some(f) = self.core.next_download(&self.skip) {
                http(Req::Get(f.id.clone()));
                self.getting = Some(f.id.clone());
            }
        }
        self.tend_tickets();
    }

    /// Everything is there to begin with sound and picture: my call goes out, or I answered. Once per call,
    /// and again with each new `round` of it.
    pub fn call_setup(&mut self) -> Option<CallSetup> {
        use crate::chat::Step;
        let online = self.online;
        let c = self.core.call.as_mut().filter(|c| match c.lost {
            None => c.step == if c.out { Step::Calling(false) } else { Step::Connecting },
            Some(_) => online && (c.out || c.theirs.is_some()),
        })?;
        let this = Some((c.id.clone(), c.round));
        if self.begun == this || !matches!(self.turn, Turn::Got(_)) {
            return None;
        }
        // `send` asks for the next one at once: there may be no way to when the connection breaks.
        let Turn::Got(turn) = std::mem::replace(&mut self.turn, Turn::None) else { return None };
        self.begun = this;
        Some(CallSetup { turn, key: crate::chat::call_key(&c.key), offer: if c.out { None } else { c.theirs.take() } })
    }

    /// See `Core::call_lost`. What broke the call mostly broke the way to the relay too: without asking, noticing takes a minute.
    pub fn call_lost(&mut self) -> bool {
        let anew = self.core.call_lost();
        if anew {
            self.check_connection();
        }
        anew
    }

    pub fn call_failed(&mut self) {
        self.core.call_failed();
        self.check_connection();
    }

    /// The same in a group: the next of the others there is everything for. Once for each connection.
    pub fn room_setup(&mut self) -> Option<LinkSetup> {
        use crate::chat::LinkStep;
        let Some(r) = &mut self.core.room else {
            self.linked.clear();
            return None;
        };
        let l = r.links.values_mut().find(|l| !self.linked.contains(&l.id) && if l.out { l.step == LinkStep::Offering } else { l.theirs.is_some() })?;
        if !matches!(self.turn, Turn::Got(_)) {
            return None;
        }
        // A name of its own for each: the TURN server counts by it. `send` asks for the next one.
        let Turn::Got(turn) = std::mem::replace(&mut self.turn, Turn::None) else { return None };
        self.linked.insert(l.id.clone());
        Some(LinkSetup { link: l.id.clone(), setup: CallSetup { turn, key: crate::chat::call_key(&l.key), offer: if l.out { None } else { l.theirs.take() } } })
    }

    /// Leave the account and delete everything on this device: `pump` does it in a moment.
    pub fn sign_out(&mut self) {
        if self.leaving.is_none() {
            self.core.bye();
            self.leaving = Some(Instant::now());
        }
    }

    /// Delete this profile from disk (revoked, or the user asked).
    pub fn wipe(&mut self) {
        erase(&self.path);
        self.core = Core::new_unlinked(self.core.server.clone(), String::new());
    }
}
