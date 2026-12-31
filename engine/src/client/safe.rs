//! Signing in with nothing but the 12 words: an encrypted copy of the account waits on our server, under a name that only
//! the words give. The server can't open it and can't tell whose it is.
use super::{check, Client, Notify, MIN_PASSWORD};
use crate::chat::Core;
use crate::net::{self, Outcome};
use crate::store::{self, Vault};
use proto::{BLOB_HEADER, MAX_SAFE};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// How often to look whether the copy is still right. Also after a failure.
const LOOK: Duration = Duration::from_secs(60);
const LIMIT: Duration = Duration::from_secs(120);

pub(super) struct Safe {
    pub next: Instant,
    /// What is on its way. Some: the copy with this content; None: an old one to delete.
    busy: Option<(Option<String>, String, Receiver<Outcome>)>,
}

impl Safe {
    /// Not at once: a device that was off for long may first hear that it isn't the main one any more.
    pub fn new() -> Self {
        Safe { next: Instant::now() + LOOK, busy: None }
    }
}

/// `path`: "put", "get" or "drop". A connection of its own (through Tor also a way of its own), so that the copy
/// doesn't show up next to the messages this device sends.
fn ask(server: &str, proxy: Option<&str>, path: &str, name: &str, data: &[u8]) -> Result<Vec<u8>, Outcome> {
    let a = net::agent(proxy, LIMIT).ok_or(Outcome::Offline)?;
    let r = a.post(format!("{}/v2/safe/{path}", net::http_base(server))).header(BLOB_HEADER, name).send(data);
    let mut r = r.map_err(|_| Outcome::Offline)?;
    match net::outcome(r.status().as_u16()) {
        Outcome::Ok => r.body_mut().with_config().limit(MAX_SAFE as u64 + 1).read_to_vec().map_err(|_| Outcome::Offline),
        other => Err(other),
    }
}

impl Client {
    /// The account comes to this device, which becomes the main one; the others stay linked. Slow (the network, Argon2id).
    #[allow(clippy::too_many_arguments)]
    pub fn sign_in(path: PathBuf, server: String, proxy: Option<String>, phrase: &str, extra: &str, new_pass: &str, device_name: String, notify: Notify) -> Result<Self, String> {
        if new_pass.chars().count() < MIN_PASSWORD {
            return Err("Password is too short".into());
        }
        if path.exists() {
            return Err("There is already a profile here".into());
        }
        check(&server, proxy.as_deref())?;
        let key = store::backup_key(phrase, extra).ok_or("Type all 12 words")?;
        let data = ask(&server, proxy.as_deref(), "get", &store::safe_name(&key), &[]).map_err(|e| match e {
            Outcome::Offline => "Couldn't reach the server",
            _ => "No account found for these words",
        })?;
        let mut core = Core::from_safe(&data, key, device_name).ok_or("No account found for these words")?;
        core.server = server;
        core.v2.proxy = proxy.or(core.v2.proxy);
        Self::restored(path, core, phrase, new_pass, notify)
    }

    pub(super) fn restored(path: PathBuf, core: Core, phrase: &str, new_pass: &str, notify: Notify) -> Result<Self, String> {
        let lock = super::lock(&path)?;
        let mut vault = Vault::create(new_pass);
        vault.use_phrase(phrase);
        let mut c = Self::start(path, lock, vault, core, notify);
        c.save()?;
        Ok(c)
    }

    /// From now on these words open the profile and its backups, and bring the account back by themselves.
    pub fn use_phrase(&mut self, phrase: &str, extra: &str) -> Result<(), String> {
        let key = store::backup_key(phrase, extra).ok_or("Type all 12 words")?;
        self.vault.use_phrase(phrase);
        self.core.set_backup_key(Some(key));
        self.core.start_safe();
        self.safe.next = Instant::now();
        self.save()
    }

    pub fn set_safe(&mut self, on: bool, messages: bool) {
        self.core.set_safe(on, messages);
        self.safe.next = Instant::now();
    }

    /// Renews the copy when it is time, and deletes those that shouldn't be there any more.
    pub(super) fn tend_safe(&mut self) {
        if let Some((content, name, rx)) = &self.safe.busy {
            let r = match rx.try_recv() {
                Ok(r) => r,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => Outcome::Offline,
            };
            if r == Outcome::Ok {
                match content.clone() {
                    Some(c) => self.core.safe_kept(name.clone(), c),
                    None => self.core.safe_dropped(name),
                }
                self.safe.next = self.safe.next.min(Instant::now() + LOOK);
            }
            self.safe.busy = None;
        }
        if !self.online || Instant::now() < self.safe.next {
            return;
        }
        self.safe.next = Instant::now() + LOOK;
        let (content, name, data) = if let Some(old) = self.core.unwanted_safe() {
            // The next step of the same change doesn't wait.
            self.safe.next = Instant::now();
            (None, old, vec![])
        } else if let Some((content, name)) = self.core.safe_due() {
            let Some(data) = self.core.pack_safe(MAX_SAFE) else { return };
            (Some(content), name, data)
        } else {
            return;
        };
        let (tx, rx) = channel();
        let (server, proxy, to, notify) = (self.core.server.clone(), self.core.v2.proxy.clone(), name.clone(), self.notify.clone());
        let path = if content.is_some() { "put" } else { "drop" };
        std::thread::spawn(move || {
            let _ = tx.send(ask(&server, proxy.as_deref(), path, &to, &data).map_or_else(|e| e, |_| Outcome::Ok));
            notify();
        });
        self.safe.busy = Some((content, name, rx));
    }
}
