//! UniFFI bridge for the Android app. All crypto stays in `engine`; Kotlin only draws.
use engine::chat::{self, Core, FileState, LinkStep, MsgBody, State, Step};
use engine::client::{pack, CallSetup, Client, Reader};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum GhostError {
    #[error("{0}")]
    Msg(String),
}

impl From<String> for GhostError {
    fn from(s: String) -> Self {
        Self::Msg(s)
    }
}

type R<T> = Result<T, GhostError>;

/// Called from the network thread when something arrived; Kotlin should post `pump()` to the main thread.
#[uniffi::export(callback_interface)]
pub trait Listener: Send + Sync {
    fn changed(&self);
}

#[derive(uniffi::Record)]
pub struct ChatView {
    pub id: String,
    pub name: String,
    pub group: bool,
    pub verified: bool,
    /// On the Ghosting team, as its owner signed it.
    pub dev: bool,
    pub unread: u32,
    pub last_ts: u64,
    pub preview_who: String,
    pub preview: String,
    pub preview_kind: MsgKind,
    /// How far the last message got, if it is mine.
    pub preview_state: Option<MsgState>,
    pub ttl: Option<u64>,
    pub members: Vec<String>,
    /// False: a stranger wrote first and is waiting to be let in.
    pub accepted: bool,
    /// Changes when the profile photo does; none: draw the first letter.
    pub photo: Option<String>,
    pub pinned: bool,
    pub muted: bool,
    pub archived: bool,
    /// Groups: I left or was removed.
    pub left: bool,
    /// The owner; `admins` are the others who may change the group.
    pub admin: String,
    pub admins: Vec<String>,
    pub blocked: bool,
    /// The chat with myself.
    pub notes: bool,
    /// The name is the one they chose themselves.
    pub self_named: bool,
    /// Names of those writing right now.
    pub typing: Vec<String>,
    /// Something unread mentions me.
    pub mentioned: bool,
    /// How this chat looks here ("" = like the others).
    pub theme: String,
    /// Names of those who are in this group's call right now.
    pub in_call: Vec<String>,
    /// No place left in it.
    pub call_full: bool,
    pub video_call: bool,
    /// IDs of the pinned messages, the oldest pin first.
    pub pins: Vec<String>,
}

#[derive(uniffi::Record)]
pub struct PersonView {
    pub id: String,
    pub name: String,
    pub dev: bool,
    pub photo: Option<String>,
}

/// One person's stories of the last day, the oldest first. `Read` = I have seen it.
#[derive(uniffi::Record)]
pub struct StoriesView {
    pub who: PersonView,
    pub mine: bool,
    pub items: Vec<MsgView>,
}

/// A browser that waits at the dashboard, and the number it shows.
#[derive(uniffi::Record)]
pub struct LoginView {
    pub id: String,
    pub digits: String,
}

/// Something asked for at the dashboard that waits for a yes: "grant", "revoke" (`id` and `name`) or "announce" (the rest).
#[derive(uniffi::Record, PartialEq)]
pub struct OrderView {
    pub what: String,
    pub id: String,
    pub name: String,
    pub news: Option<NewsView>,
}

/// What the owner tells everybody.
#[derive(uniffi::Record, PartialEq)]
pub struct NewsView {
    pub id: String,
    pub title: String,
    pub text: String,
    pub from: u64,
    pub until: u64,
}

/// Someone who looked at a story of mine, and what they thought of it.
#[derive(uniffi::Record)]
pub struct ViewerView {
    pub who: PersonView,
    pub emoji: String,
}

#[derive(uniffi::Record)]
pub struct FolderView {
    pub name: String,
    pub chats: Vec<String>,
}

/// One note of a report: what I wrote, or what the desk answered.
#[derive(uniffi::Record)]
pub struct NoteView {
    pub ts: u64,
    pub desk: bool,
    pub text: String,
    /// Only the desk sees these: what the app said about itself, and whether there is a picture.
    pub info: String,
    pub pictures: u8,
}

/// A report of mine, or one in the desk's list (that one has no `notes`).
#[derive(uniffi::Record)]
pub struct ReportView {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub ts: u64,
    pub notes: Vec<NoteView>,
    pub closed: bool,
    /// Still on its way to the desk.
    pub waiting: bool,
    /// Something here I haven't seen or, at the desk, haven't answered.
    pub fresh: bool,
    pub web: bool,
}

#[derive(uniffi::Record)]
pub struct LaterView {
    pub id: String,
    pub at: u64,
    pub text: String,
}

#[derive(uniffi::Record)]
pub struct ReactionView {
    pub emoji: String,
    pub count: u32,
    pub mine: bool,
}

#[derive(uniffi::Record)]
pub struct HitView {
    pub chat: String,
    pub name: String,
    pub msg: String,
    pub ts: u64,
    pub text: String,
}

/// A clock, one tick, two ticks, or two coloured ones; and whether a file is here yet.
#[derive(uniffi::Enum)]
pub enum CallStep {
    /// Someone calls me.
    Ringing,
    Calling,
    /// It rings there.
    There,
    Connecting,
    Live,
}

#[derive(uniffi::Record)]
pub struct CallView {
    pub id: String,
    pub peer: String,
    pub name: String,
    pub photo: Option<String>,
    pub out: bool,
    pub video: bool,
    pub step: CallStep,
    /// When it became live.
    pub since: u64,
    pub their_camera: bool,
    /// What it shows is a screen.
    pub their_screen: bool,
    /// Live, but the connection broke and a new one is being made.
    pub lost: bool,
    /// With a new number the app lets go of the old connection.
    pub round: u32,
}

/// For WebRTC: the way through our server, the key for sound and picture, and their half when I'm the one who answers.
#[derive(uniffi::Record)]
pub struct CallSetupView {
    pub urls: Vec<String>,
    pub user: String,
    pub pass: String,
    pub key: Vec<u8>,
    pub offer: Option<String>,
}

/// A call in a group.
#[derive(uniffi::Record)]
pub struct RoomView {
    pub id: String,
    pub chat: String,
    pub name: String,
    pub photo: Option<String>,
    /// Who made it ring.
    pub from: String,
    pub video: bool,
    pub ringing: bool,
    /// When I first heard someone; none: not yet.
    pub since: Option<u64>,
    pub people: Vec<RoomPerson>,
    /// For my picture to each of them: bits per second, the longest side, pictures per second.
    pub bits: u32,
    pub side: u32,
    pub rate: u32,
}

/// One of the others in it. `link`: the connection between us; a new one has a new name.
#[derive(uniffi::Record)]
pub struct RoomPerson {
    pub id: String,
    pub name: String,
    pub photo: Option<String>,
    pub link: String,
    pub live: bool,
    pub camera: bool,
    /// What it shows is a screen.
    pub screen: bool,
}

#[derive(uniffi::Record)]
pub struct LinkSetupView {
    pub link: String,
    pub setup: CallSetupView,
}

#[derive(uniffi::Record)]
pub struct LinkAnswer {
    pub link: String,
    pub sdp: String,
}

#[derive(uniffi::Enum)]
pub enum MsgState {
    Sending,
    Sent,
    Delivered,
    Read,
}

#[derive(uniffi::Enum)]
pub enum FileView {
    Ready,
    Waiting,
    /// Big: downloads when asked to.
    Offered,
    Lost,
}

#[derive(uniffi::Enum, PartialEq)]
pub enum MsgKind {
    Text,
    File,
    System,
    Deleted,
    Poll,
    /// A view-once photo or video; `text` only says which: it ends like a file name.
    Once,
    /// One that was looked at.
    Opened,
    /// Somebody to add: `text` is what the sender calls them, `contact` the ID.
    Contact,
}

/// What downloads by itself.
#[derive(uniffi::Enum, Clone, Copy)]
pub enum Load {
    Always,
    Wifi,
    Never,
}

impl From<chat::Load> for Load {
    fn from(l: chat::Load) -> Self {
        match l {
            chat::Load::Always => Self::Always,
            chat::Load::Wifi => Self::Wifi,
            chat::Load::Never => Self::Never,
        }
    }
}

impl From<Load> for chat::Load {
    fn from(l: Load) -> Self {
        match l {
            Load::Always => Self::Always,
            Load::Wifi => Self::Wifi,
            Load::Never => Self::Never,
        }
    }
}

#[derive(uniffi::Record)]
pub struct LoadView {
    pub photos: Load,
    /// Videos and any other file. Voice messages and stickers always come by themselves.
    pub files: Load,
}

/// Why to remind of a backup.
#[derive(uniffi::Enum)]
pub enum Remind {
    Never,
    Old,
    Failing,
}

/// A backup every day.
#[derive(uniffi::Record)]
pub struct AutoBackup {
    /// The folder, as the app gave it.
    pub place: String,
    pub messages: bool,
}

/// The copy of the account on our server.
#[derive(uniffi::Record)]
pub struct SafeView {
    pub on: bool,
    pub messages: bool,
    /// When it was last renewed; 0 = not there yet.
    pub at: u64,
}

/// A mention inside a text, counted the way Kotlin counts (UTF-16).
#[derive(uniffi::Record)]
pub struct MarkView {
    pub start: u32,
    pub end: u32,
    pub me: bool,
}

#[derive(uniffi::Record)]
pub struct PollOption {
    pub text: String,
    pub votes: u32,
    pub mine: bool,
    /// Who chose it.
    pub names: Vec<String>,
}

#[derive(uniffi::Record)]
pub struct PollView {
    pub options: Vec<PollOption>,
    pub multi: bool,
    pub closed: bool,
    /// People who voted.
    pub voters: u32,
}

#[derive(uniffi::Record)]
pub struct LinkView {
    pub start: u32,
    pub end: u32,
    pub url: String,
}

#[derive(uniffi::Record)]
pub struct MsgView {
    /// Unique within its chat.
    pub id: String,
    pub mine: bool,
    pub sender: String,
    pub sender_name: String,
    pub sender_dev: bool,
    pub ts: u64,
    pub expires: Option<u64>,
    pub kind: MsgKind,
    /// Text, file name, system notice or a poll's question.
    pub text: String,
    pub marks: Vec<MarkView>,
    pub poll: Option<PollView>,
    pub size: u64,
    /// Looks left at a view-once photo, and whether one of two was taken.
    pub looks: u8,
    pub looked: bool,
    /// Attachment id: the same picture keeps it wherever it is shown.
    pub file: String,
    pub file_state: FileView,
    /// How much of a big file is here, 0 to 100.
    pub progress: u8,
    pub state: MsgState,
    /// Id of the message this one answers.
    pub reply: Option<String>,
    pub reactions: Vec<ReactionView>,
    pub edited: bool,
    /// Of a `Contact`: the ID.
    pub contact: Option<String>,
    pub can_pin: bool,
}

#[derive(uniffi::Record)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub this: bool,
}

#[derive(uniffi::Record)]
pub struct QrView {
    pub size: u32,
    /// size*size, 1 = dark
    pub modules: Vec<u8>,
}

fn msg_state(s: State) -> MsgState {
    match s {
        State::Sending => MsgState::Sending,
        State::Sent => MsgState::Sent,
        State::Delivered => MsgState::Delivered,
        State::Read => MsgState::Read,
    }
}

fn view(core: &Core, m: &chat::Msg) -> MsgView {
    let (kind, text, marks) = describe(core, m);
    let poll = match &m.body {
        MsgBody::Poll(p) => Some(PollView {
            options: p
                .options
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let who: Vec<&String> = p.votes.iter().filter(|(_, v)| v.contains(&(i as u8))).map(|(a, _)| a).collect();
                    PollOption { text: o.clone(), votes: who.len() as u32, mine: who.iter().any(|a| Some(*a) == core.me.as_ref()), names: who.iter().map(|a| core.name_of(a)).collect() }
                })
                .collect(),
            multi: p.multi,
            closed: p.closed,
            voters: p.votes.values().filter(|v| !v.is_empty()).count() as u32,
        }),
        _ => None,
    };
    let mut reactions: Vec<ReactionView> = vec![];
    for (from, e) in &m.reactions {
        let mine = Some(from) == core.me.as_ref();
        match reactions.iter_mut().find(|r| r.emoji == *e) {
            Some(r) => (r.count, r.mine) = (r.count + 1, r.mine || mine),
            None => reactions.push(ReactionView { emoji: e.clone(), count: 1, mine }),
        }
    }
    MsgView {
        id: m.id.clone(),
        reply: m.reply.clone(),
        reactions,
        mine: m.mine,
        sender: m.sender.clone(),
        sender_name: core.name_of(&m.sender),
        sender_dev: core.on_team(&m.sender),
        ts: m.ts,
        expires: m.expires,
        kind,
        text,
        marks,
        poll,
        size: m.body.size(),
        looks: m.body.looks().0,
        looked: m.body.looks().1,
        file: m.body.parts().first().map_or(String::new(), |f| f.id.clone()),
        file_state: match m.body.file_state() {
            FileState::Ready => FileView::Ready,
            FileState::Waiting => FileView::Waiting,
            FileState::Offered => FileView::Offered,
            FileState::Lost => FileView::Lost,
        },
        progress: m.body.progress(),
        state: msg_state(m.state),
        edited: m.edited,
        contact: if let MsgBody::Text(t) = &m.body { chat::contact_in(t).map(|c| c.0) } else { None },
        can_pin: chat::can_pin(m),
    }
}

fn read_fd(fd: i32) -> R<Vec<u8>> {
    use std::io::Read;
    let mut data = vec![];
    // One byte more than allowed is enough to be refused.
    take_fd(fd)?.take(chat::MAX_FILE as u64 + 1).read_to_end(&mut data).map_err(|_| "Couldn't read the file".to_string())?;
    Ok(data)
}

fn news_view(b: &engine::client::Bulletin) -> NewsView {
    NewsView { id: b.id.clone(), title: b.title.clone(), text: b.text.clone(), from: b.from, until: b.until }
}

fn order_view(core: &Core, o: &engine::client::Order) -> OrderView {
    use engine::client::Order;
    let person = |what: &str, id: &str| OrderView { what: what.into(), id: id.into(), name: core.name_of(id), news: None };
    match o {
        Order::Grant(id) => person("grant", id),
        Order::Revoke(id) => person("revoke", id),
        Order::Announce(b) => OrderView { what: "announce".into(), id: String::new(), name: String::new(), news: Some(news_view(b)) },
    }
}

fn person(core: &Core, id: &str) -> PersonView {
    PersonView { dev: core.on_team(id), name: core.title(id), photo: core.photo_tag(id).map(Into::into), id: id.into() }
}

fn setup_view(s: CallSetup) -> CallSetupView {
    CallSetupView { urls: s.turn.urls, user: s.turn.user, pass: s.turn.pass, key: s.key, offer: s.offer }
}

/// The kind of a message and the words that stand for it.
fn describe(core: &Core, m: &chat::Msg) -> (MsgKind, String, Vec<MarkView>) {
    let plain = |k, t: &str| (k, t.to_string(), vec![]);
    match &m.body {
        MsgBody::Text(t) if chat::contact_in(t).is_some() => plain(MsgKind::Contact, &chat::contact_in(t).unwrap_or_default().1),
        MsgBody::Text(t) => {
            let (text, marks) = core.text_of(t, &m.mentions);
            let at = |i: usize| text[..i].encode_utf16().count() as u32;
            let marks = marks.into_iter().map(|(r, me)| MarkView { start: at(r.start), end: at(r.end), me }).collect();
            (MsgKind::Text, text, marks)
        }
        b if b.is_once() => plain(MsgKind::Once, if b.once_video() { ".mp4" } else { ".jpg" }),
        MsgBody::File { name, .. } => plain(MsgKind::File, name),
        MsgBody::System(t) => plain(MsgKind::System, t),
        MsgBody::Deleted => plain(MsgKind::Deleted, ""),
        MsgBody::Poll(p) => plain(MsgKind::Poll, &p.question),
        MsgBody::Opened => plain(MsgKind::Opened, ".jpg"),
        MsgBody::OpenedVideo => plain(MsgKind::Opened, ".mp4"),
    }
}

/// The group's name in an invite link; none: not an invite link.
#[uniffi::export]
pub fn invite_name(code: String) -> Option<String> {
    Core::invite_name(&code)
}

#[uniffi::export]
pub fn profile_exists(path: String) -> bool {
    std::path::Path::new(&path).exists()
}

/// Whether the locked profile can be opened with a recovery phrase.
#[uniffi::export]
pub fn profile_has_recovery(path: String) -> bool {
    engine::store::has_recovery(std::path::Path::new(&path))
}

/// 12 words that belong to nobody yet: see `Ghost::use_phrase`.
#[uniffi::export]
pub fn new_phrase() -> String {
    engine::store::new_phrase()
}

#[uniffi::export]
pub fn safety_number(a: String, b: String) -> String {
    chat::safety_number(&a, &b)
}

/// `said`: the safety number, public key or QR code the other person showed.
#[uniffi::export]
pub fn same_identity(me: String, them: String, said: String) -> bool {
    chat::same_identity(&me, &them, &said)
}

#[uniffi::export]
pub fn ttl_label(ttl: Option<u64>) -> String {
    chat::ttl_label(ttl)
}

#[uniffi::export]
pub fn short_id(id: String) -> String {
    chat::short_id(&id)
}

#[uniffi::export]
pub fn qr(text: String) -> R<QrView> {
    let code = qrcode::QrCode::new(text).map_err(|e| e.to_string())?;
    let modules = code.to_colors().into_iter().map(|c| u8::from(c == qrcode::Color::Dark)).collect();
    Ok(QrView { size: code.width() as u32, modules })
}

/// Decodes a QR code from an 8-bit greyscale frame (CameraX Y plane, `row_stride` bytes per row).
#[uniffi::export]
pub fn decode_qr(width: u32, height: u32, row_stride: u32, luma: Vec<u8>) -> Option<String> {
    let (w, h, s) = (width as usize, height as usize, row_stride as usize);
    if w == 0 || h == 0 || s < w || luma.len() < s * (h - 1) + w {
        return None;
    }
    let packed: Vec<u8> = if s == w { luma[..w * h].to_vec() } else { (0..h).flat_map(|y| luma[y * s..y * s + w].iter().copied()).collect() };
    rxing::helpers::detect_in_luma_slice(&packed, width, height, Some(rxing::BarcodeFormat::QR_CODE)).ok().map(|r| r.getText().to_string())
}

/// What the relay calls the phone holding this token; for `set_push`.
#[uniffi::export]
pub fn wake_endpoint(token: String) -> String {
    engine::net::wake_endpoint(&token)
}

/// Where the app's own Tor keeps its files. Call it first of all. The proxy "tor" then means: through it.
#[uniffi::export]
pub fn tor_home(dir: String) {
    engine::tor::home(PathBuf::from(dir));
}

/// The web addresses in a message; positions as Kotlin counts them.
#[uniffi::export]
pub fn links(text: String) -> Vec<LinkView> {
    let at = |i: usize| text[..i].encode_utf16().count() as u32;
    engine::links::find(&text).into_iter().map(|(r, url)| LinkView { start: at(r.start), end: at(r.end), url }).collect()
}

/// 0 to 100: how ready Tor is; None = not running.
#[uniffi::export]
pub fn tor_progress() -> Option<u8> {
    engine::tor::progress()
}

/// A newer version of the app, as signed by its developer.
#[derive(uniffi::Record)]
pub struct UpdateView {
    pub version: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[uniffi::export(callback_interface)]
pub trait Progress: Send + Sync {
    fn at(&self, bytes: u64);
}

fn some(proxy: &str) -> Option<&str> {
    Some(proxy).filter(|p| !p.is_empty())
}

/// None: `mine` is the newest.
#[uniffi::export]
pub fn check_update(server: String, proxy: String, mine: String) -> R<Option<UpdateView>> {
    let found = engine::update::check(&server, some(&proxy), "android", &mine)?;
    Ok(found.map(|(version, f)| UpdateView { version, name: f.name, size: f.size, sha256: f.sha256 }))
}

/// Downloads it to `path`; there is a file afterwards only if it is the signed one.
#[uniffi::export]
pub fn fetch_update(server: String, proxy: String, update: UpdateView, path: String, progress: Box<dyn Progress>) -> R<()> {
    let f = engine::update::Entry { name: update.name, size: update.size, sha256: update.sha256 };
    let mut told = 0;
    let tell = |n| {
        if n - told > 256 << 10 || n == f.size {
            told = n;
            progress.at(n);
        }
        true
    };
    Ok(engine::update::fetch(&server, some(&proxy), &f, std::path::Path::new(&path), tell)?)
}

/// The connection of a locked phone: it only hears that something is waiting. Destroy it to disconnect.
#[derive(uniffi::Object)]
pub struct Watcher {
    poke: Box<dyn Fn() + Send + Sync>,
}

#[uniffi::export]
impl Watcher {
    /// `listener` is called from a network thread each time the relay says so.
    #[uniffi::constructor]
    pub fn start(server: String, proxy: String, token: String, listener: Box<dyn Listener>) -> R<Arc<Self>> {
        let tx = engine::net::watch(&server, some(&proxy), token, Arc::new(move || listener.changed())).ok_or_else(|| GhostError::Msg("Not ready yet".into()))?;
        Ok(Arc::new(Self {
            poke: Box::new(move || {
                let _ = tx.send(());
            }),
        }))
    }

    /// The network changed or the phone woke up: check the connection now.
    pub fn poke(&self) {
        (self.poke)()
    }
}

/// Android hands files over as descriptors, so their contents never pass through Java's small heap.
/// Takes ownership: detach it first.
#[cfg(unix)]
fn take_fd(fd: i32) -> R<std::fs::File> {
    use std::os::fd::FromRawFd;
    if fd < 0 {
        return Err(GhostError::Msg("File not found".into()));
    }
    // Safe as long as Kotlin detached it, which every caller does.
    Ok(unsafe { std::fs::File::from_raw_fd(fd) })
}

#[cfg(not(unix))]
fn take_fd(_: i32) -> R<std::fs::File> {
    Err(GhostError::Msg("File not found".into()))
}

/// An attachment, read piece by piece.
#[derive(uniffi::Object)]
pub struct FileReader {
    r: Mutex<Reader>,
}

#[uniffi::export]
impl FileReader {
    pub fn size(&self) -> u64 {
        self.r.lock().unwrap_or_else(|p| p.into_inner()).size()
    }

    /// Empty at the end.
    pub fn read(&self, offset: u64, len: u32) -> R<Vec<u8>> {
        self.r.lock().unwrap_or_else(|p| p.into_inner()).read(offset, len as usize).ok_or_else(|| GhostError::Msg("File not found".into()))
    }

    /// Writes all of it, decrypted, to a detached file descriptor.
    pub fn save(&self, fd: i32) -> R<()> {
        let mut out = take_fd(fd)?;
        Ok(self.r.lock().unwrap_or_else(|p| p.into_inner()).write_to(&mut out).map_err(|e| format!("Couldn't save: {e}"))?)
    }
}

#[derive(uniffi::Object)]
pub struct Ghost {
    c: Mutex<Client>,
}

fn notify(l: Box<dyn Listener>) -> engine::client::Notify {
    Box::new(move || l.changed())
}

impl Ghost {
    fn c(&self) -> MutexGuard<'_, Client> {
        self.c.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Encrypting takes a moment for a big file; the profile stays usable meanwhile.
    fn send(&self, chat: &str, name: String, data: &[u8], looks: u8) -> R<()> {
        let dir = self.c().files_dir();
        let p = pack(&dir, name, data, looks)?;
        Ok(self.c().send_packed(chat, p)?)
    }
}

#[uniffi::export]
impl Ghost {
    /// `link`: wait to be linked to an existing account instead of creating one. Slow (Argon2id): call off the main thread.
    #[uniffi::constructor]
    pub fn create(path: String, password: String, server: String, proxy: Option<String>, device_name: String, link: bool, listener: Box<dyn Listener>) -> R<Arc<Self>> {
        let c = Client::create_via(PathBuf::from(path), &password, server, proxy, device_name, link, notify(listener))?;
        Ok(Arc::new(Self { c: Mutex::new(c) }))
    }

    /// Slow (Argon2id): call off the main thread.
    #[uniffi::constructor]
    pub fn unlock(path: String, password: String, listener: Box<dyn Listener>) -> R<Arc<Self>> {
        let c = Client::unlock(PathBuf::from(path), &password, notify(listener))?;
        Ok(Arc::new(Self { c: Mutex::new(c) }))
    }

    /// Quick unlock with the key the phone's Keystore released after PIN / fingerprint / face.
    #[uniffi::constructor]
    pub fn unlock_with_key(path: String, key: Vec<u8>, listener: Box<dyn Listener>) -> R<Arc<Self>> {
        let key: [u8; 32] = key.try_into().map_err(|_| GhostError::Msg("Invalid key".into()))?;
        let c = Client::unlock_with_key(PathBuf::from(path), key, notify(listener))?;
        Ok(Arc::new(Self { c: Mutex::new(c) }))
    }

    /// Forgot the password: open with the 12 words and set a new one. Slow (Argon2id).
    #[uniffi::constructor]
    pub fn recover(path: String, phrase: String, password: String, listener: Box<dyn Listener>) -> R<Arc<Self>> {
        let c = Client::recover(PathBuf::from(path), &phrase, &password, notify(listener))?;
        Ok(Arc::new(Self { c: Mutex::new(c) }))
    }

    /// Lost the main device: a new profile from its backup file and the 12 words. Slow (Argon2id).
    #[uniffi::constructor]
    pub fn restore(path: String, backup: Vec<u8>, phrase: String, extra: String, password: String, device_name: String, listener: Box<dyn Listener>) -> R<Arc<Self>> {
        let c = Client::restore(PathBuf::from(path), &backup, &phrase, &extra, &password, device_name, notify(listener))?;
        Ok(Arc::new(Self { c: Mutex::new(c) }))
    }

    /// The 12 words alone bring the account to this device. Slow (the network, Argon2id).
    #[uniffi::constructor]
    #[allow(clippy::too_many_arguments)]
    pub fn sign_in(path: String, server: String, proxy: Option<String>, phrase: String, extra: String, password: String, device_name: String, listener: Box<dyn Listener>) -> R<Arc<Self>> {
        let c = Client::sign_in(PathBuf::from(path), server, proxy, &phrase, &extra, &password, device_name, notify(listener))?;
        Ok(Arc::new(Self { c: Mutex::new(c) }))
    }

    /// The emergency password was typed: quick unlock and push belong to what is gone.
    pub fn wiped(&self) -> bool {
        self.c().wiped
    }

    pub fn can_backup(&self) -> bool {
        self.c().core.can_backup()
    }

    pub fn backup(&self, messages: bool) -> R<Vec<u8>> {
        Ok(self.c().backup(messages)?)
    }

    /// Whether to say something above the chats.
    pub fn backup_reminder(&self) -> Option<Remind> {
        self.c().core.backup_reminder().map(|r| match r {
            chat::Remind::Never => Remind::Never,
            chat::Remind::Old => Remind::Old,
            chat::Remind::Failing => Remind::Failing,
        })
    }

    pub fn remind_later(&self) {
        self.c().core.remind_later()
    }

    /// Call it once the file is written.
    pub fn backed_up(&self) {
        self.c().core.backed_up()
    }

    /// When the last backup was made; 0 = never.
    pub fn backup_at(&self) -> u64 {
        self.c().core.v2.backup_at
    }

    pub fn auto_backup(&self) -> Option<AutoBackup> {
        self.c().core.v2.auto_backup.clone().map(|a| AutoBackup { place: a.place, messages: a.messages })
    }

    pub fn set_auto_backup(&self, auto: Option<AutoBackup>) {
        self.c().core.set_auto_backup(auto.map(|a| chat::AutoBackup { place: a.place, messages: a.messages }))
    }

    /// Set when one should be written now.
    pub fn backup_due(&self) -> Option<AutoBackup> {
        self.c().core.backup_due().map(|a| AutoBackup { place: a.place, messages: a.messages })
    }

    /// Make a linked device the main one. Slow (Argon2id).
    pub fn hand_over(&self, password: String, device: String) -> R<()> {
        Ok(self.c().hand_over(&password, &device)?)
    }

    /// Link a new device by its code, with all chats, and make it the main one. Slow (Argon2id).
    pub fn move_to(&self, password: String, code: String) -> R<()> {
        Ok(self.c().move_to(&password, &code)?)
    }

    /// The device that is about to take over.
    pub fn handing(&self) -> Option<String> {
        self.c().core.v2.handing.clone()
    }

    pub fn load(&self) -> LoadView {
        let v2 = &self.c().core.v2;
        LoadView { photos: v2.load_photos.into(), files: v2.load_files.into() }
    }

    pub fn set_load(&self, load: LoadView) {
        self.c().core.set_load(load.photos.into(), load.files.into())
    }

    /// Whether the connection costs by the megabyte. Say it before `pump`.
    pub fn set_metered(&self, on: bool) {
        self.c().core.set_metered(on)
    }

    pub fn has_duress(&self) -> bool {
        self.c().core.v2.has_duress
    }

    /// Slow (Argon2id).
    pub fn set_duress(&self, password: String, duress: String) -> R<()> {
        Ok(self.c().set_duress(&password, &duress)?)
    }

    pub fn remove_duress(&self) -> R<()> {
        Ok(self.c().remove_duress()?)
    }

    pub fn proxy(&self) -> String {
        self.c().core.v2.proxy.clone().unwrap_or_default()
    }

    /// An empty proxy means a direct connection. Reconnects right away.
    pub fn set_network(&self, server: String, proxy: String) -> R<()> {
        Ok(self.c().set_network(&server, Some(proxy.as_str()))?)
    }

    pub fn profile_name(&self) -> String {
        self.c().core.profile().name.clone()
    }

    /// `photo`: a small square JPEG, or none.
    pub fn set_profile(&self, name: String, photo: Option<Vec<u8>>) -> R<()> {
        Ok(self.c().core.set_profile(&name, photo.as_deref())?)
    }

    pub fn photo(&self, id: String) -> Option<Vec<u8>> {
        self.c().core.photo(&id)
    }

    pub fn person(&self, id: String) -> PersonView {
        let c = self.c();
        PersonView { dev: c.core.on_team(&id), name: c.core.name_of(&id), photo: c.core.photo_tag(&id).map(Into::into), id }
    }

    pub fn has_recovery(&self) -> bool {
        self.c().has_recovery()
    }

    /// The new 12 words, shown once. Slow (Argon2id).
    pub fn create_recovery(&self, password: String, extra: String) -> R<String> {
        Ok(self.c().create_recovery(&password, &extra)?)
    }

    /// Words from `new_phrase`, once they are written down.
    pub fn use_phrase(&self, phrase: String) -> R<()> {
        Ok(self.c().use_phrase(&phrase, "")?)
    }

    pub fn safe(&self) -> Option<SafeView> {
        self.c().core.v2.safe.as_ref().map(|s| SafeView { on: s.on, messages: s.messages, at: s.at })
    }

    pub fn set_safe(&self, on: bool, messages: bool) {
        self.c().set_safe(on, messages)
    }

    pub fn remove_recovery(&self) -> R<()> {
        Ok(self.c().remove_recovery()?)
    }

    /// The storage key, for wrapping in Android Keystore (quick unlock). Never stored in plain form.
    pub fn data_key(&self) -> Vec<u8> {
        self.c().data_key().to_vec()
    }

    /// The same, for turning the app lock off: asks for the password. Slow (Argon2id).
    pub fn open_key(&self, password: String) -> R<Vec<u8>> {
        Ok(self.c().open_key(&password)?.to_vec())
    }

    /// Process network events, save, send. False = this device was revoked or signed out, and wiped.
    pub fn pump(&self) -> bool {
        self.c().pump()
    }

    pub fn online(&self) -> bool {
        self.c().online
    }

    pub fn me(&self) -> Option<String> {
        self.c().core.me.clone()
    }

    pub fn link_code(&self) -> String {
        self.c().core.link_code()
    }

    pub fn is_primary(&self) -> bool {
        self.c().core.is_primary()
    }

    pub fn take_notice(&self) -> Option<String> {
        self.c().core.take_notice()
    }

    pub fn report(&self, app: String) -> String {
        self.c().report(&app)
    }

    /// Without `to` a new report, with it more about that one. Gives its id.
    pub fn send_report(&self, to: Option<String>, kind: String, text: String, info: String, pictures: Vec<Vec<u8>>) -> R<String> {
        Ok(self.c().send_report(to.as_deref(), &kind, &text, &info, &pictures)?)
    }

    pub fn reports(&self) -> Vec<ReportView> {
        let c = self.c();
        let note = |l: &engine::client::Line| NoteView { ts: l.ts, desk: l.desk, text: l.text.clone(), info: String::new(), pictures: l.pictures };
        let view = |r: &engine::client::Report| ReportView {
            id: r.id.clone(),
            kind: r.kind.clone(),
            text: r.title().into(),
            ts: r.lines.last().map_or(0, |l| l.ts),
            notes: r.lines.iter().map(note).collect(),
            closed: r.closed,
            waiting: r.waiting(),
            fresh: r.unread,
            web: false,
        };
        c.core.v2.tickets.iter().map(view).collect()
    }

    /// Somebody looks at them: ask for answers now.
    pub fn look_reports(&self) {
        self.c().look_reports()
    }

    pub fn read_report(&self, id: String) {
        self.c().read_report(&id)
    }

    pub fn forget_report(&self, id: String) {
        self.c().forget_report(&id)
    }

    /// Whether this account answers the reports.
    pub fn is_desk(&self) -> bool {
        self.c().is_desk()
    }

    pub fn look_desk(&self) {
        self.c().look_desk()
    }

    pub fn cases(&self) -> Vec<ReportView> {
        let c = self.c();
        let view = |c: &engine::client::Case| ReportView {
            id: c.id.clone(),
            kind: c.kind.clone(),
            text: c.text.clone(),
            ts: c.ts,
            notes: vec![],
            closed: c.closed,
            waiting: false,
            fresh: !c.answered && !c.closed,
            web: c.web,
        };
        c.tickets.cases.iter().map(view).collect()
    }

    pub fn open_case(&self, id: Option<String>) {
        self.c().open_case(id.as_deref())
    }

    /// Nothing until the open one is here.
    pub fn case_notes(&self) -> Option<Vec<NoteView>> {
        let c = self.c();
        let note = |n: &engine::client::CaseNote| NoteView { ts: n.ts, desk: n.desk, text: n.text.clone(), info: n.info.clone(), pictures: n.picture.is_some() as u8 };
        c.tickets.case.as_ref().filter(|c| c.loaded).map(|c| c.notes.iter().map(note).collect())
    }

    /// The picture of a note of the open one, by its place.
    pub fn case_picture(&self, at: u32) -> Option<Vec<u8>> {
        self.c().tickets.case.as_ref()?.notes.get(at as usize)?.picture.clone()
    }

    pub fn answer_case(&self, text: String) -> R<()> {
        Ok(self.c().answer_case(&text)?)
    }

    pub fn close_case(&self, id: String, closed: bool) {
        self.c().close_case(&id, closed)
    }

    pub fn delete_case(&self, id: String) {
        self.c().delete_case(&id)
    }

    // ---------- the owner's side of the dashboard ----------

    pub fn is_owner(&self) -> bool {
        self.c().is_owner()
    }

    /// Call it now and then while the page is open.
    pub fn look_dash(&self) {
        self.c().look_dash()
    }

    pub fn dash_live(&self) -> bool {
        self.c().dash_live()
    }

    pub fn logins(&self) -> Vec<LoginView> {
        self.c().tickets.logins.iter().map(|(id, browser)| LoginView { id: id.clone(), digits: engine::client::digits(browser) }).collect()
    }

    pub fn answer_login(&self, id: String, yes: bool) {
        if yes { self.c().let_in(&id) } else { self.c().keep_out(&id) }
    }

    pub fn end_dash(&self) {
        self.c().end_dash()
    }

    pub fn orders(&self) -> Vec<OrderView> {
        let c = self.c();
        c.tickets.orders.iter().map(|o| order_view(&c.core, o)).collect()
    }

    /// Takes the order as it was shown, so a list that changed meanwhile can't turn a yes into another one.
    pub fn answer_order(&self, order: OrderView, yes: bool) {
        let mut c = self.c();
        let Some(o) = c.tickets.orders.iter().find(|o| order_view(&c.core, o) == order).cloned() else { return };
        if yes { c.confirm(&o) } else { c.refuse(&o) }
    }

    // ---------- for everybody ----------

    /// What the owner of Ghosting has to say right now.
    pub fn announcement(&self) -> Option<NewsView> {
        self.c().announcement().map(news_view)
    }

    pub fn seen_announcement(&self, id: String, forever: bool) {
        self.c().seen(&id, forever)
    }

    /// For notifications since the last call: an answer to me, new reports at the desk, the dashboard waiting for me.
    pub fn take_report_news(&self) -> Vec<u32> {
        let news = self.c().take_news();
        use engine::client::News;
        let mut n = vec![0; 3];
        for x in news {
            n[match x { News::Answer(_) => 0, News::Ticket(_) => 1, News::Login | News::Order => 2 }] += 1;
        }
        n
    }

    pub fn server(&self) -> String {
        self.c().core.server.clone()
    }

    /// The relay's key, to register with at Google's push service. None = not connected yet, or it can't use that.
    pub fn push_key(&self) -> Option<String> {
        self.c().core.vapid.clone()
    }

    /// Where the relay sends an empty wake-up ping (a UnifiedPush endpoint), or nothing.
    pub fn set_push(&self, endpoint: Option<String>) {
        self.c().core.set_push(endpoint)
    }

    /// Chats that received something since the last call, for notifications.
    pub fn take_incoming(&self) -> Vec<String> {
        std::mem::take(&mut self.c().core.incoming).into_iter().collect()
    }

    /// How long a voice message is, in milliseconds.
    pub fn voice_millis(&self, chat: String, msg: String) -> Option<u32> {
        self.c().voice_length(&chat, &msg)?.as_millis().try_into().ok()
    }

    /// The network changed or the phone woke up: check the connection now.
    pub fn check_connection(&self) {
        self.c().check_connection()
    }

    /// The app went to the background (true) or came back: from then on the relay keeps the connection open.
    pub fn rest(&self, on: bool) {
        self.c().rest(on)
    }

    pub fn accept_chat(&self, chat: String) {
        self.c().core.accept_chat(&chat)
    }

    pub fn chats(&self) -> Vec<ChatView> {
        let c = self.c();
        let core = &c.core;
        let mut v: Vec<ChatView> = core
            .chats
            .iter()
            .map(|(id, ch)| {
                // Who wrote the last message ("" = nobody to show), its text or file name, and its kind.
                let (who, preview, kind) = ch.msgs.last().map_or((String::new(), String::new(), MsgKind::System), |m| {
                    let who = match (&m.body, ch.group.is_some(), m.mine) {
                        (MsgBody::System(_), _, _) => String::new(),
                        (_, true, _) => core.name_of(&m.sender),
                        (_, false, true) => "You".into(),
                        _ => String::new(),
                    };
                    let (kind, text, _) = describe(core, m);
                    (who, if kind == MsgKind::Text { text.lines().next().unwrap_or("").to_string() } else { text }, kind)
                });
                ChatView {
                    id: id.clone(),
                    name: core.title(id),
                    group: ch.group.is_some(),
                    verified: ch.verified,
                    dev: core.on_team(id),
                    unread: ch.unread,
                    last_ts: ch.last_ts(),
                    preview_who: who,
                    preview,
                    preview_kind: kind,
                    preview_state: ch.msgs.last().filter(|m| m.mine && !matches!(m.body, MsgBody::System(_) | MsgBody::Deleted)).map(|m| msg_state(m.state)),
                    ttl: ch.ttl,
                    members: ch.group.clone().unwrap_or_default(),
                    accepted: ch.accepted,
                    photo: core.photo_tag(id).map(Into::into),
                    pinned: ch.pinned,
                    muted: ch.muted,
                    archived: ch.archived,
                    left: ch.left,
                    admin: ch.admin.clone(),
                    admins: ch.admins.iter().cloned().collect(),
                    blocked: core.is_blocked(id),
                    notes: core.is_notes(id),
                    self_named: core.self_named(id),
                    typing: core.typing(id).iter().map(|a| core.name_of(a)).collect(),
                    mentioned: ch.mentioned,
                    theme: ch.theme.clone(),
                    in_call: c.core.room_in(id).map(|k| k.who.keys().map(|a| c.core.name_of(a)).collect()).unwrap_or_default(),
                    call_full: c.core.room_in(id).is_some_and(|k| k.who.len() >= engine::chat::MOST_IN_CALL),
                    video_call: c.core.room_in(id).is_some_and(|k| k.video),
                    pins: core.pins(id).into_iter().map(|m| m.id.clone()).collect(),
                }
            })
            .collect();
        v.sort_by_key(|c| std::cmp::Reverse((c.pinned, c.last_ts)));
        v
    }

    pub fn messages(&self, chat: String) -> Vec<MsgView> {
        let c = self.c();
        let Some(ch) = c.core.chats.get(&chat) else { return vec![] };
        ch.msgs.iter().map(|m| view(&c.core, m)).collect()
    }

    pub fn file_data(&self, chat: String, msg: String) -> R<Vec<u8>> {
        self.c().content(&chat, &msg).ok_or_else(|| GhostError::Msg("File not found".into()))
    }

    /// For films and for saving, where the whole file at once would be too much.
    pub fn open_file(&self, chat: String, msg: String) -> R<Arc<FileReader>> {
        let r = self.c().reader(&chat, &msg).ok_or_else(|| GhostError::Msg("File not found".into()))?;
        Ok(Arc::new(FileReader { r: Mutex::new(r) }))
    }

    /// Download a big file now.
    pub fn fetch(&self, chat: String, msg: String) {
        self.c().core.fetch(&chat, &msg)
    }

    /// One look at a view-once photo. After the last one it is gone everywhere once this returns.
    pub fn open_once(&self, chat: String, msg: String) -> R<Vec<u8>> {
        Ok(self.c().open_once(&chat, &msg)?)
    }

    /// The same for a view-once video.
    pub fn watch_once(&self, chat: String, msg: String) -> R<Arc<FileReader>> {
        let r = self.c().watch_once(&chat, &msg)?;
        Ok(Arc::new(FileReader { r: Mutex::new(r) }))
    }

    pub fn send_text(&self, chat: String, text: String, reply: Option<String>) {
        self.c().core.send_reply(&chat, text, reply)
    }

    /// For everyone in the chat.
    pub fn pin(&self, chat: String, msg: String, on: bool) {
        self.c().core.pin(&chat, &msg, on)
    }

    pub fn send_contact(&self, chat: String, id: String) -> R<()> {
        Ok(self.c().core.send_contact(&chat, &id)?)
    }

    /// The same emoji again takes it back.
    pub fn react(&self, chat: String, msg: String, emoji: String) {
        self.c().core.react(&chat, &msg, &emoji)
    }

    pub fn delete_message(&self, chat: String, msg: String, everyone: bool) {
        self.c().core.delete_message(&chat, &msg, everyone)
    }

    /// My own text messages only; everyone sees that it was edited.
    pub fn edit_message(&self, chat: String, msg: String, text: String) {
        self.c().core.edit_message(&chat, &msg, &text)
    }

    /// To other chats, as new messages of mine that don't say where they came from.
    pub fn forward(&self, chat: String, msg: String, to: Vec<String>) -> R<()> {
        Ok(self.c().forward(&chat, &msg, &to)?)
    }

    /// They are not told.
    pub fn set_blocked(&self, id: String, on: bool) {
        self.c().core.set_blocked(&id, on)
    }

    pub fn blocked(&self) -> Vec<PersonView> {
        let c = self.c();
        c.core.v2.blocked.iter().map(|id| person(&c.core, id)).collect()
    }

    pub fn set_pinned(&self, chat: String, on: bool) {
        self.c().core.set_pinned(&chat, on)
    }

    pub fn set_archived(&self, chat: String, on: bool) {
        self.c().core.set_archived(&chat, on)
    }

    pub fn folders(&self) -> Vec<FolderView> {
        self.c().core.v2.folders.iter().map(|f| FolderView { name: f.name.clone(), chats: f.chats.iter().cloned().collect() }).collect()
    }

    /// `at`: which one to change; none = a new one.
    pub fn set_folder(&self, at: Option<u32>, name: String, chats: Vec<String>) -> R<()> {
        Ok(self.c().core.set_folder(at.map(|i| i as usize), &name, chats)?)
    }

    pub fn delete_folder(&self, at: u32) {
        self.c().core.delete_folder(at as usize)
    }

    /// Messages waiting for their time in this chat.
    pub fn later(&self, chat: String) -> Vec<LaterView> {
        self.c().core.v2.later.iter().filter(|l| l.chat == chat).map(|l| LaterView { id: l.id.clone(), at: l.at, text: l.text.clone() }).collect()
    }

    pub fn send_later(&self, chat: String, text: String, at: u64) -> R<()> {
        Ok(self.c().core.send_later(&chat, &text, at)?)
    }

    /// Off the list again; `now`: and sent.
    pub fn take_later(&self, id: String, now: bool) {
        let mut c = self.c();
        if let Some(l) = c.core.take_later(&id).filter(|_| now) {
            c.core.send_text(&l.chat, l.text);
        }
    }

    pub fn stories(&self) -> Vec<StoriesView> {
        let c = self.c();
        c.core.stories().into_iter().map(|(id, v)| StoriesView { mine: v[0].mine, who: person(&c.core, &id), items: v.into_iter().map(|m| view(&c.core, m)).collect() }).collect()
    }

    /// `paper`: which of the colours it is written on.
    pub fn story_text(&self, text: String, paper: u8) -> R<()> {
        Ok(self.c().core.story_text(&text, paper as usize)?)
    }

    /// A photo, or a video from a detached file descriptor. Call off the main thread.
    pub fn story_file(&self, name: String, data: Vec<u8>) -> R<()> {
        let dir = self.c().files_dir();
        let p = pack(&dir, name, &data, 0)?;
        Ok(self.c().story_packed(p)?)
    }

    pub fn story_fd(&self, name: String, fd: i32) -> R<()> {
        self.story_file(name, read_fd(fd)?)
    }

    pub fn see_story(&self, id: String, emoji: String) {
        self.c().core.see_story(&id, &emoji)
    }

    pub fn delete_story(&self, id: String) {
        self.c().core.delete_story(&id)
    }

    pub fn story_viewers(&self, id: String) -> Vec<ViewerView> {
        let c = self.c();
        let Some(m) = c.core.v2.stories.iter().find(|m| m.mine && m.id == id) else { return vec![] };
        m.reactions.iter().map(|(who, e)| ViewerView { who: person(&c.core, who), emoji: e.clone() }).collect()
    }

    /// Everyone who could see my stories.
    pub fn story_people(&self) -> Vec<PersonView> {
        let c = self.c();
        c.core.can_see_stories().iter().map(|id| person(&c.core, id)).collect()
    }

    pub fn story_hidden(&self) -> Vec<String> {
        self.c().core.v2.story_hide.iter().cloned().collect()
    }

    pub fn set_story_hidden(&self, ids: Vec<String>) {
        self.c().core.hide_stories_from(ids)
    }

    pub fn call(&self) -> Option<CallView> {
        let c = self.c();
        let k = c.core.call.as_ref()?;
        let (step, since) = match k.step {
            Step::Ringing => (CallStep::Ringing, 0),
            Step::Calling(there) => (if there { CallStep::There } else { CallStep::Calling }, 0),
            Step::Connecting => (CallStep::Connecting, 0),
            Step::Live(t) => (CallStep::Live, t),
        };
        let p = person(&c.core, &k.peer);
        Some(CallView { id: k.id.clone(), peer: p.id, name: p.name, photo: p.photo, out: k.out, video: k.video, step, since, their_camera: k.their_camera, their_screen: k.their_screen, lost: k.lost.is_some(), round: k.round })
    }

    pub fn start_call(&self, chat: String, video: bool) -> R<()> {
        Ok(self.c().core.start_call(&chat, video)?)
    }

    pub fn take_call(&self) {
        self.c().core.take_call();
    }

    /// Hang up, or refuse.
    pub fn end_call(&self) {
        self.c().core.end_call();
    }

    /// Once per call, when there is everything to begin with sound and picture.
    pub fn call_setup(&self) -> Option<CallSetupView> {
        Some(setup_view(self.c().call_setup()?))
    }

    pub fn call_sdp(&self, sdp: String) {
        self.c().core.call_sdp(sdp);
    }

    /// Their half, once, when I called and they answered.
    pub fn call_answer(&self) -> Option<String> {
        self.c().core.call.as_mut().filter(|c| c.out)?.theirs.take()
    }

    pub fn call_live(&self) {
        self.c().core.call_live();
    }

    /// Nothing comes through for some seconds. True: a new connection is on its way, let go of this one.
    pub fn call_lost(&self) -> bool {
        self.c().call_lost()
    }

    pub fn call_failed(&self) {
        self.c().call_failed();
    }

    pub fn call_camera(&self, on: bool) {
        self.c().core.call_camera(on, false);
    }

    /// The call in a group that I am in, or that rings.
    pub fn room(&self) -> Option<RoomView> {
        let c = self.c();
        let r = c.core.room.as_ref()?;
        let g = person(&c.core, &r.chat);
        let people = r.links.iter().map(|(a, l)| {
            let p = person(&c.core, a);
            RoomPerson { id: p.id, name: p.name, photo: p.photo, link: l.id.clone(), live: l.step == LinkStep::Live, camera: l.their_camera, screen: l.their_screen }
        });
        let (bits, side, rate) = engine::chat::portion(r.links.len(), false);
        Some(RoomView { id: r.id.clone(), chat: g.id, name: g.name, photo: g.photo, from: c.core.name_of(&r.from), video: r.video, ringing: r.ringing, since: r.live, people: people.collect(), bits, side, rate })
    }

    /// Begins a call, or goes into the one that is there.
    pub fn start_room(&self, chat: String, video: bool) -> R<()> {
        Ok(self.c().core.start_room(&chat, video)?)
    }

    pub fn take_room(&self, video: bool) {
        self.c().core.take_room(video);
    }

    /// Go, or refuse to come.
    pub fn end_room(&self) {
        self.c().core.end_room();
    }

    /// The next connection there is everything for; each once.
    pub fn room_setup(&self) -> Option<LinkSetupView> {
        let s = self.c().room_setup()?;
        Some(LinkSetupView { link: s.link, setup: setup_view(s.setup) })
    }

    pub fn room_sdp(&self, link: String, sdp: String) {
        self.c().core.room_sdp(&link, sdp);
    }

    /// Their halves of what I offered; each once.
    pub fn room_answers(&self) -> Vec<LinkAnswer> {
        let mut c = self.c();
        let links = c.core.room.iter_mut().flat_map(|r| r.links.values_mut());
        links.filter(|l| l.out).filter_map(|l| Some(LinkAnswer { sdp: l.theirs.take()?, link: l.id.clone() })).collect()
    }

    pub fn room_live(&self, link: String) {
        self.c().core.room_live(&link);
    }

    pub fn room_failed(&self, link: String) {
        self.c().core.room_failed(&link);
    }

    pub fn room_camera(&self, on: bool) {
        self.c().core.room_camera(on, false);
    }

    pub fn set_muted(&self, chat: String, on: bool) {
        self.c().core.set_muted(&chat, on)
    }

    pub fn search(&self, query: String) -> Vec<HitView> {
        let c = self.c();
        c.core.search(&query).into_iter().map(|h| HitView { name: c.core.title(&h.chat), chat: h.chat, msg: h.msg, ts: h.ts, text: h.text }).collect()
    }

    pub fn can_edit_group(&self, chat: String) -> bool {
        self.c().core.can_edit(&chat)
    }

    pub fn add_members(&self, chat: String, ids: Vec<String>) -> R<()> {
        Ok(self.c().core.add_members(&chat, ids)?)
    }

    pub fn remove_member(&self, chat: String, id: String) -> R<()> {
        Ok(self.c().core.remove_member(&chat, &id)?)
    }

    pub fn leave_group(&self, chat: String) {
        self.c().core.leave_group(&chat)
    }

    /// `looks`: 1 or 2 for a photo or video that can be looked at only that often, 0 for everything else. Call off the main thread.
    pub fn send_file(&self, chat: String, name: String, data: Vec<u8>, looks: u8) -> R<()> {
        self.send(&chat, name, &data, looks)
    }

    /// The same from a detached file descriptor. Call off the main thread.
    pub fn send_fd(&self, chat: String, name: String, fd: i32, looks: u8) -> R<()> {
        self.send(&chat, name, &read_fd(fd)?, looks)
    }

    pub fn send_poll(&self, chat: String, question: String, options: Vec<String>, multi: bool) -> R<()> {
        Ok(self.c().core.send_poll(&chat, &question, options, multi)?)
    }

    /// My whole answer: numbers of the options; empty takes it back.
    pub fn vote(&self, chat: String, poll: String, choices: Vec<u8>) {
        self.c().core.vote(&chat, &poll, &choices)
    }

    pub fn close_poll(&self, chat: String, poll: String) {
        self.c().core.close_poll(&chat, &poll)
    }

    /// Call it whenever something is typed.
    pub fn set_typing(&self, chat: String) {
        self.c().core.set_typing(&chat)
    }

    /// Whether people who add me have to wait for my name and photo until I accept them.
    pub fn hide_profile(&self) -> bool {
        self.c().core.v2.hide_profile
    }

    pub fn set_hide_profile(&self, on: bool) {
        let mut c = self.c();
        c.core.v2.hide_profile = on;
        c.core.dirty = true;
    }

    /// The timer for chats I start.
    pub fn default_ttl(&self) -> Option<u64> {
        self.c().core.v2.default_ttl
    }

    pub fn set_default_ttl(&self, ttl: Option<u64>) {
        let mut c = self.c();
        c.core.v2.default_ttl = ttl;
        c.core.dirty = true;
    }

    /// The chat with myself.
    pub fn open_notes(&self) -> String {
        self.c().core.open_notes()
    }

    pub fn set_theme(&self, chat: String, theme: String) {
        self.c().core.set_theme(&chat, &theme)
    }

    /// My own picture behind the chats, kept encrypted.
    pub fn wallpaper(&self) -> Option<Vec<u8>> {
        self.c().wallpaper()
    }

    pub fn set_wallpaper(&self, picture: Option<Vec<u8>>) {
        self.c().core.set_wallpaper(picture.as_deref())
    }

    pub fn is_group_owner(&self, chat: String) -> bool {
        self.c().core.is_owner(&chat)
    }

    pub fn set_admin(&self, chat: String, id: String, on: bool) -> R<()> {
        Ok(self.c().core.set_admin(&chat, &id, on)?)
    }

    pub fn invite(&self, chat: String) -> Option<String> {
        self.c().core.invite(&chat)
    }

    /// On makes a new link; an older one stops working.
    pub fn set_invite(&self, chat: String, on: bool) -> R<()> {
        Ok(self.c().core.set_invite(&chat, on)?)
    }

    /// Asks to be let in; the group appears when the admin's device answers.
    pub fn join(&self, code: String) -> R<String> {
        Ok(self.c().core.join(&code)?)
    }

    pub fn set_ttl(&self, chat: String, ttl: Option<u64>) {
        self.c().core.set_ttl(&chat, ttl)
    }

    pub fn device_keys(&self, account: String) -> Vec<String> {
        self.c().core.device_keys(&account)
    }

    pub fn set_verified(&self, chat: String, verified: bool) {
        self.c().core.set_verified(&chat, verified)
    }

    pub fn rename(&self, chat: String, name: String) {
        self.c().core.rename(&chat, &name)
    }

    pub fn delete_chat(&self, chat: String) {
        self.c().core.delete_chat(&chat)
    }

    pub fn mark_read(&self, chat: String) {
        self.c().core.mark_read(&chat)
    }

    /// What my QR code says.
    pub fn contact_code(&self) -> String {
        self.c().core.contact_code()
    }

    /// Returns the plain ID; `id` may be a scanned contact code.
    pub fn add_contact(&self, id: String, name: String) -> R<String> {
        Ok(self.c().core.add_contact(&id, &name)?)
    }

    pub fn create_group(&self, name: String, members: Vec<String>) -> String {
        self.c().core.create_group(name, members)
    }

    pub fn devices(&self) -> Vec<DeviceView> {
        self.c().core.devices().into_iter().map(|d| DeviceView { id: d.id, name: d.name, this: d.this }).collect()
    }

    /// `history`: it also gets what was said before. Then slow: call off the main thread.
    pub fn link_device(&self, code: String, history: bool) -> R<()> {
        Ok(self.c().link_device(&code, history)?)
    }

    pub fn revoke_device(&self, id: String) -> R<()> {
        Ok(self.c().core.revoke_device(&id)?)
    }

    /// Leave the account and delete everything on this phone: `pump` does it in a moment, then it returns false.
    pub fn sign_out(&self) {
        self.c().sign_out()
    }

    pub fn leaving(&self) -> bool {
        self.c().leaving.is_some()
    }
}

#[cfg(test)]
mod tests {
    /// Kotlin cuts text by UTF-16 units, Rust by bytes.
    #[test]
    fn mentions_are_counted_like_kotlin_does() {
        use engine::chat::{Core, MsgBody};
        let mut a = Core::new_account("wss://x/ws".into(), "a".into());
        let bob = Core::new_account("wss://x/ws".into(), "b".into()).me.unwrap();
        a.add_contact(&bob, "บ๊อบ").unwrap();
        let g = a.create_group("g".into(), vec![bob]);
        a.send_text(&g, "👻 ดู @บ๊อบ!".into());
        let m = a.chats[&g].msgs.iter().find(|m| matches!(m.body, MsgBody::Text(_))).unwrap();
        let (_, text, marks) = super::describe(&a, m);
        let units: Vec<u16> = text.encode_utf16().collect();
        assert!(marks.len() == 1 && !marks[0].me);
        assert_eq!(String::from_utf16(&units[marks[0].start as usize..marks[0].end as usize]).unwrap(), "@บ๊อบ");
    }

    #[test]
    fn qr_roundtrip() {
        let q = super::qr("ghosting-link:abc:Phone".into()).unwrap();
        let scale = 4usize;
        let n = q.size as usize + 8; // quiet zone
        let w = n * scale;
        let mut px = vec![255u8; w * w];
        for y in 0..q.size as usize {
            for x in 0..q.size as usize {
                if q.modules[y * q.size as usize + x] == 1 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            px[((y + 4) * scale + dy) * w + (x + 4) * scale + dx] = 0;
                        }
                    }
                }
            }
        }
        assert_eq!(super::decode_qr(w as u32, w as u32, w as u32, px).as_deref(), Some("ghosting-link:abc:Phone"));
    }
}
