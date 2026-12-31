//! Protocol engine: Olm (3DH + Double Ratchet) per device pair, Megolm for groups,
//! AES-256-GCM for attachments, signed device lists for multi-device, all inside an HPKE envelope.
//! No UI, no IO: feed it events, send what it puts in `out` and `outbox`, write `files` to disk.
use crate::envelope;
use crate::net::{Out, Outcome};
use crate::store::{open, random, seal};
use proto::{key_message, list_message, seal_message, Device, DeviceList, PreKeys, SignedKey, SignedList, C2S, S2C};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use vodozemac::megolm::{
    GroupSession, GroupSessionPickle, InboundGroupSession, InboundGroupSessionPickle, MegolmMessage, SessionKey,
};
use vodozemac::olm::{Account, AccountPickle, OlmMessage, Session, SessionConfig, SessionPickle};
use vodozemac::{
    base64_decode as b64d, base64_encode as b64, Curve25519PublicKey, Ed25519PublicKey, Ed25519SecretKey, Ed25519Signature,
};

mod call;
mod extra;
mod keep;
mod room;
mod story;
pub use call::{call_key, Call, Step};
pub use room::{portion, Going, Link, LinkStep, Room, MOST as MOST_IN_CALL};
pub use story::{paper, MAX_STORY_TEXT, PAPERS, STORIES};
pub use extra::{can_pin, contact_in, Hit, Profile, MAX_PHOTO};
pub use keep::{AutoBackup, Load, Remind, Safe};
use extra::Restore;

const TARGET_OTKS: usize = 20;
const MAX_SESSIONS_PER_DEVICE: usize = 5;
/// Rotate our Megolm session after this many messages (limits exposure if a key leaks).
const MEGOLM_ROTATE: u32 = 100;
/// Re-fetch a contact's device list before sending if ours is older than this (seconds).
const LIST_TTL: u64 = 60;
pub const MAX_FILE: usize = 100 << 20;
/// Up to this size a file is one attachment and downloads by itself. Bigger ones wait for a tap.
pub const MAX_AUTO: usize = 15 << 20;
/// A bigger file travels as several attachments of this size, each complete with its own key.
const PART: usize = 4 << 20;
/// Stands for a mention inside a text; which person it is comes beside the text.
const MARK: char = '\u{FFFC}';
const MAX_MENTIONS: usize = 50;
/// Votes kept while waiting for their poll.
const MAX_EARLY_VOTES: usize = 500;
/// "Typing" is shown this long, and said at most this often (seconds).
const TYPING_SHOWN: u64 = 7;
const TYPING_EVERY: u64 = 4;
/// Typing is told only to people we heard from this recently. Each one uses up a ratchet step that an
/// absent device would later have to skip.
const HEARD: u64 = 300;
pub const MAX_TEXT: usize = 32 << 10;
const MAX_TTL: u64 = 365 * 86400;
/// New fallback prekey this often. The one before it keeps working, so this must be longer than the relay's queue.
const FALLBACK_AGE: u64 = 15 * 86400;
/// Give up on a device that hasn't been reachable for this long.
const OUTBOX_AGE: u64 = 30 * 86400;
/// Envelopes remembered to ignore a replay. Olm and Megolm refuse replays on their own; this also keeps
/// a redelivery after a crash from looking like a broken message.
const MAX_SEEN: usize = 5000;
/// Group messages kept while waiting for their key. Anyone can send such, so also no more than this many bytes.
const MAX_STASH: usize = 500;
const MAX_WAITING: usize = 4 << 20;
/// How long a group key still opens what was on its way when that device began a new one. Then it is deleted, so that
/// nobody can open old messages with it.
const OLD_GROUP_KEY: u64 = 7 * 86400;
/// Everything that goes to an account goes to each of its devices, so nobody may have thousands.
const MAX_DEVICES: usize = 30;
const MAX_LIST: usize = 32 << 10;
/// Ours have 22 to 24 characters.
const MAX_ID: usize = 64;
const LINK_PREFIX: &str = "ghosting-link:";
const JOIN_PREFIX: &str = "ghosting-join:";
const CONTACT_PREFIX: &str = "ghosting-contact:";

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

// ---------- persisted user data ----------

#[derive(Serialize, Deserialize, Clone)]
pub enum MsgBody {
    Text(String),
    File {
        name: String,
        #[serde(default)]
        file: FileRef,
        /// The rest of a big file, in order.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more: Vec<FileRef>,
        /// A photo or video that can be looked at once.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        once: bool,
        /// A `once` photo that may be looked at twice: 2, then 1. Otherwise 0.
        #[serde(default, skip_serializing_if = "is_zero")]
        looks: u8,
        /// Before version 2 the whole file sat here, base64. Moved out on load.
        #[serde(default, skip_serializing)]
        data: String,
    },
    System(String),
    /// Its author took it back.
    Deleted,
    Poll(Poll),
    /// A view-once photo that has been looked at.
    Opened,
    /// The same for a video.
    OpenedVideo,
}

pub const VIDEOS: [&str; 6] = ["mp4", "mov", "m4v", "webm", "mkv", "3gp"];

pub fn is_video(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| VIDEOS.contains(&e.to_lowercase().as_str()))
}

/// A picture or a video.
pub fn is_visual(name: &str) -> bool {
    is_video(name) || [".jpg", ".jpeg", ".png", ".webp", ".gif"].iter().any(|e| name.to_lowercase().ends_with(e))
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Poll {
    pub question: String,
    pub options: Vec<String>,
    /// More than one answer allowed.
    pub multi: bool,
    /// Account -> numbers of the options it chose. Everyone in the chat sees who voted for what.
    #[serde(default)]
    pub votes: BTreeMap<String, BTreeSet<u8>>,
    #[serde(default)]
    pub closed: bool,
}

impl Poll {
    fn sane(&self) -> bool {
        let ok = |s: &str, max: usize| !s.trim().is_empty() && s.chars().count() <= max;
        ok(&self.question, 300) && (2..=12).contains(&self.options.len()) && self.options.iter().all(|o| ok(o, 100))
    }
}

impl MsgBody {
    /// Every piece of the attached file.
    pub fn parts(&self) -> Vec<&FileRef> {
        match self {
            MsgBody::File { file, more, .. } => std::iter::once(file).chain(more).collect(),
            _ => vec![],
        }
    }

    fn parts_mut(&mut self) -> Vec<&mut FileRef> {
        match self {
            MsgBody::File { file, more, .. } => std::iter::once(file).chain(more).collect(),
            _ => vec![],
        }
    }

    pub fn size(&self) -> u64 {
        self.parts().iter().fold(0, |n, p| n.saturating_add(p.size))
    }

    /// Of the whole file: the worst state among its pieces.
    pub fn file_state(&self) -> FileState {
        let p = self.parts();
        [FileState::Lost, FileState::Offered, FileState::Waiting].into_iter().find(|s| p.iter().any(|f| f.state == *s)).unwrap_or_default()
    }

    /// How much of it is here, 0 to 100.
    pub fn progress(&self) -> u8 {
        let p = self.parts();
        (p.iter().filter(|f| f.state == FileState::Ready).count() * 100 / p.len().max(1)) as u8
    }

    pub fn is_once(&self) -> bool {
        matches!(self, MsgBody::File { once: true, .. })
    }

    /// How many looks are left at a view-once photo, and whether one was already taken.
    pub fn looks(&self) -> (u8, bool) {
        match self {
            MsgBody::File { once: true, looks, .. } => ((*looks).max(1), *looks == 1),
            _ => (0, false),
        }
    }

    /// Whether what can be looked at once is, or was, a video.
    pub fn once_video(&self) -> bool {
        matches!(self, MsgBody::OpenedVideo) || matches!(self, MsgBody::File { name, once: true, .. } if is_video(name))
    }

    /// Takes one look at a view-once photo.
    fn look(&mut self) {
        match self {
            MsgBody::File { once: true, looks: looks @ 2.., .. } => *looks = 1,
            MsgBody::File { name, .. } if is_video(name) => *self = MsgBody::OpenedVideo,
            _ => *self = MsgBody::Opened,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default, Debug)]
pub enum FileState {
    #[default]
    Ready,
    /// Not downloaded yet.
    Waiting,
    /// Big: downloads when asked to.
    Offered,
    /// Expired on the relay, or changed on the way.
    Lost,
}

/// An attachment: ciphertext in its own file, the same bytes that crossed the relay. Its key lives only
/// in this message, so deleting the message makes the file unreadable.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct FileRef {
    pub id: String,
    key: String,
    pub size: u64,
    pub state: FileState,
}

impl FileRef {
    pub(crate) fn make(data: &[u8]) -> (Self, Vec<u8>) {
        let key = random::<32>();
        let id = random::<32>().iter().map(|b| format!("{b:02x}")).collect();
        (FileRef { id, key: b64(key), size: data.len() as u64, state: FileState::Ready }, seal(&key, &envelope::pad_file(data)))
    }

    /// One attachment, or several for a big file.
    pub fn cut(data: &[u8]) -> Vec<(Self, Vec<u8>)> {
        if data.len() <= MAX_AUTO {
            return vec![Self::make(data)];
        }
        data.chunks(PART).map(Self::make).collect()
    }

    /// None if the ciphertext isn't exactly what the sender encrypted.
    pub fn open(&self, ct: &[u8]) -> Option<Vec<u8>> {
        let key: [u8; 32] = b64d(&self.key).ok()?.try_into().ok()?;
        envelope::unpad_file(open(&key, ct)?)
    }
}

/// How far a message I sent has got.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default, Debug)]
pub enum State {
    /// Still on this device.
    Sending,
    /// The relay has it for every device.
    #[default]
    Sent,
    /// It reached the other side.
    Delivered,
    /// They opened it, and tell people so.
    Read,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Msg {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub state: State,
    pub mine: bool,
    /// Account id of the author.
    pub sender: String,
    pub ts: u64,
    pub expires: Option<u64>,
    pub body: MsgBody,
    /// Id of the message this answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    /// Account -> emoji.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reactions: BTreeMap<String, String>,
    /// Its author changed the text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    /// Accounts mentioned, one for each mark in the text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
pub struct Chat {
    pub name: String,
    /// Some(member accounts incl. me) for a group chat, None for 1:1 (key = peer account).
    pub group: Option<Vec<String>>,
    pub msgs: Vec<Msg>,
    pub ttl: Option<u64>,
    pub unread: u32,
    pub verified: bool,
    /// False for a stranger who wrote first: nothing is downloaded or confirmed to them until you accept.
    #[serde(default = "yes")]
    pub accepted: bool,
    /// The owner: chooses the other admins, and has the last word.
    #[serde(default)]
    pub admin: String,
    /// Others who can change the name and the members.
    #[serde(default)]
    pub admins: BTreeSet<String>,
    /// Number of the last change, and of the owner's last one.
    #[serde(default)]
    rev: u64,
    #[serde(default)]
    owner_rev: u64,
    /// I left this group or was removed: read only.
    #[serde(default)]
    pub left: bool,
    #[serde(default)]
    pub pinned: bool,
    /// No notifications, except when I'm mentioned.
    #[serde(default)]
    pub muted: bool,
    /// Something unread mentions me.
    #[serde(default)]
    pub mentioned: bool,
    /// Out of the way until someone writes there. A muted one stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// How this chat looks here; only the app knows what it means.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub theme: String,
    /// Messages pinned for everybody here, the newest last. Some may be gone since: see `Core::pins`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pins: Vec<String>,
    /// The call that is going on in this group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    room: Option<Going>,
}

impl Default for Chat {
    fn default() -> Self {
        Chat { name: String::new(), group: None, msgs: vec![], ttl: None, unread: 0, verified: false, accepted: true, admin: String::new(), admins: BTreeSet::new(), rev: 0, owner_rev: 0, left: false, pinned: false, muted: false, mentioned: false, archived: false, theme: String::new(), pins: vec![], room: None }
    }
}

impl Chat {
    pub fn last_ts(&self) -> u64 {
        self.msgs.last().map_or(0, |m| m.ts)
    }
}

// ---------- end-to-end plaintext (never seen by relay) ----------

#[derive(Serialize, Deserialize, Clone)]
struct Contact {
    id: String,
    name: String,
    verified: bool,
}

#[derive(Serialize, Deserialize, Clone)]
struct GroupInfo {
    #[serde(alias = "group")]
    id: String,
    name: String,
    members: Vec<String>,
    #[serde(default)]
    admin: String,
    #[serde(default)]
    rev: u64,
    #[serde(default)]
    admins: BTreeSet<String>,
    /// The owner's last change this one builds on.
    #[serde(default)]
    owner_rev: u64,
}

/// Where a piece of a file waits on the relay.
#[derive(Serialize, Deserialize, Clone)]
struct Part {
    id: String,
    key: String,
    size: u64,
}

impl Part {
    fn of(f: &FileRef) -> Self {
        Part { id: f.id.clone(), key: f.key.clone(), size: f.size }
    }

    fn waiting(self, state: FileState) -> FileRef {
        FileRef { id: self.id, key: self.key, size: self.size, state }
    }
}

#[derive(Serialize, Deserialize, Clone)]
enum Body {
    Text(String),
    /// The encrypted file waits on the relay under `id`.
    File {
        name: String,
        id: String,
        key: String,
        size: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more: Vec<Part>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        once: bool,
        /// Together with `once`, which is all an older app understands.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        twice: bool,
    },
    /// The sender's Megolm key, with the group as the sender knows it.
    GroupKey { #[serde(flatten)] group: GroupInfo, session_key: String },
    /// The admin changed the group. Goes to everyone in it before or after.
    Group(GroupInfo),
    Leave { group: String },
    /// Empty emoji = taken back.
    React { id: String, emoji: String },
    Delete { id: String },
    /// New text for a message of mine.
    Edit { id: String, text: String, #[serde(default)] mentions: Vec<String> },
    Poll { question: String, options: Vec<String>, multi: bool },
    /// My whole answer; empty takes it back.
    Vote { id: String, choices: BTreeSet<u8> },
    /// By the poll's author.
    ClosePoll { id: String },
    /// Keep this message at the top, for everyone in the chat; or no longer.
    Pin { id: String, on: bool },
    /// I'm writing, in this group or (None) in our own chat.
    Typing { group: Option<String> },
    /// I looked at a view-once photo. `chat` is only filled in for my own devices.
    Opened { chat: String, id: String },
    /// I added you: what do you call yourself?
    AskProfile,
    /// Let me into a group; the token is from its invite link.
    Join { group: String, token: String },
    /// For everyone I chat with, for a day. A text or a file.
    Story { body: Box<Body> },
    /// To its author: I looked at it, and maybe what I thought of it.
    StorySeen { id: String, emoji: String },
    StoryGone { id: String },
    /// About the call `id`.
    Call { id: String, part: call::Part },
    /// About the call `id` in this group.
    Room { group: String, id: String, part: room::Part },
    /// To my own devices only. None = no link any more.
    Invite { group: String, invite: Option<Invite> },
    /// Primary -> newly linked device: a file with everything said so far.
    History { parts: Vec<Part> },
    Profile(Profile),
    /// Primary -> newly linked device: who we are and who we talk to (no history).
    /// `waiting`: chats I haven't accepted yet, so they still wait there too.
    Provision { contacts: Vec<Contact>, groups: Vec<GroupInfo>, #[serde(default)] waiting: Vec<String>, #[serde(default)] blocked: HashSet<String>, #[serde(default)] link: String },
    /// To my own devices only.
    Block { id: String, on: bool },
    /// Primary -> newly linked device: what a contact calls themselves.
    ContactProfile { id: String, profile: Profile },
    /// These messages arrived. Only for 1:1 chats, only to people we accepted.
    Receipt { ids: Vec<String> },
    /// I opened these. The same limits, and only if I haven't turned it off.
    Read { ids: Vec<String> },
    /// What my own devices are called; the public list doesn't say.
    DeviceNames(HashMap<String, String>),
    /// To my own devices: this one signs out. The main one takes it off the list.
    Bye,
    /// From my main device to another one of mine, which becomes the main one.
    Main(Box<keep::Handover>),
    /// Its answer, to all of them: the list in which it comes first.
    MainTaken { list: String },
    /// From the owner to somebody on the team, who then answers reports; and on to all devices of theirs.
    Desk(proto::desk::Signed),
    /// To my own devices: we are the owner.
    Owner(crate::client::Owned),
}

#[derive(Serialize, Deserialize, Clone)]
struct Inner {
    #[serde(default)]
    id: String,
    ts: u64,
    ttl: Option<u64>,
    group: Option<String>,
    /// 1:1 peer account. Lets my other devices file a synced copy under the right chat.
    to: Option<String>,
    #[serde(default)]
    reply: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mentions: Vec<String>,
    body: Body,
}

/// The way into a group for anyone who has the link.
#[derive(Serialize, Deserialize, Clone)]
struct Invite {
    token: String,
    /// Removed by an admin: the link doesn't work for them.
    banned: BTreeSet<String>,
}

// ---------- inside the envelope: hidden from the relay, not yet trusted ----------

#[derive(Serialize, Deserialize)]
struct Letter {
    /// Sending device. Only a claim until the Olm or Megolm message inside proves it.
    from: String,
    payload: String,
}

#[derive(Serialize, Deserialize)]
enum Kind {
    /// `account`: sender's account. `list` (SignedList JSON) and `seal` (envelope key) come with
    /// session-opening messages, so the other side can answer without asking the relay about us.
    Olm { ty: usize, curve_sig: String, account: String, list: Option<String>, #[serde(default)] seal: Option<SignedKey> },
    /// The same with Signal's PQXDH and Triple Ratchet (pq.rs).
    Signal { ty: u8, sig: String, account: String, list: Option<String>, seal: Option<SignedKey> },
    Group { session: String },
}

#[derive(Serialize, Deserialize)]
struct Payload {
    kind: Kind,
    body: String,
}

/// Something to send, before it is sealed for a device.
#[derive(Serialize, Deserialize, Clone)]
struct Job {
    /// Inner JSON to Olm-encrypt per device; or, if `raw`, an already encrypted (Megolm) payload.
    body: String,
    raw: bool,
    /// The message of mine this carries, to know when it is sent.
    msg: Option<String>,
    /// Doesn't wake a sleeping phone.
    #[serde(default)]
    quiet: bool,
    /// Now or never.
    #[serde(default)]
    live: bool,
    /// About a call: before everything else.
    #[serde(default)]
    call: bool,
}

/// Version 1 kept waiting messages in this form.
#[derive(Deserialize)]
enum OldJob {
    Olm { inner: String, att: Option<String> },
    Raw { payload: String },
}

/// Work for the anonymous HTTP side, saved until the relay confirms it.
#[derive(Serialize, Deserialize, Clone)]
pub enum Item {
    Send { to: String, payload: String, msg: Option<String>, #[serde(default)] quiet: bool, #[serde(default)] live: bool, #[serde(default)] call: bool },
    /// `msg`: the message that must not go before it.
    Upload { id: String, #[serde(default)] msg: String },
    Reads { id: String, count: u32 },
    Done { id: String },
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Queued {
    pub n: u64,
    at: u64,
    pub item: Item,
    /// Don't try before this time.
    #[serde(skip)]
    after: u64,
}

#[derive(Serialize, Deserialize, Clone)]
struct Known {
    signed: SignedList,
    list: DeviceList,
    /// Not persisted: after a restart every list counts as stale.
    #[serde(skip)]
    fetched: u64,
}

/// A group session is looked up together with the device that shared it: a member who passes on somebody else's key as
/// their own must not get to be the author of what is said with it.
fn group_key(device: &str, session: &str) -> String {
    format!("{device}|{session}")
}

struct InGroup {
    sender: String,
    device: String,
    group: String,
    sess: InboundGroupSession,
    /// The device has a newer one: delete this at that time. 0 = it is the current one.
    until: u64,
    /// Message numbers already read. A Megolm message decrypts twice, so a replay must be caught here.
    seen: HashSet<u32>,
}

#[derive(Serialize, Deserialize)]
struct InGroupDisk {
    sender: String,
    device: String,
    group: String,
    pickle: InboundGroupSessionPickle,
    #[serde(default)]
    until: u64,
    #[serde(default)]
    seen: HashSet<u32>,
}

#[derive(Serialize, Deserialize)]
pub struct Disk {
    account: AccountPickle,
    account_key: Option<String>,
    me: Option<String>,
    device_name: String,
    lists: HashMap<String, Known>,
    sessions: HashMap<String, Vec<SessionPickle>>,
    out_groups: HashMap<String, GroupSessionPickle>,
    in_groups: HashMap<String, InGroupDisk>,
    stash: Vec<(String, String)>,
    #[serde(default, skip_serializing)]
    pending_dev: HashMap<String, Vec<(String, Option<String>)>>,
    #[serde(default, skip_serializing)]
    pending_acct: HashMap<String, Vec<OldJob>>,
    chats: BTreeMap<String, Chat>,
    pub server: String,
    #[serde(default)]
    saved: Saved,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Folder {
    pub name: String,
    pub chats: BTreeSet<String>,
}

/// A message that waits on this device.
#[derive(Serialize, Deserialize, Clone)]
pub struct Later {
    pub id: String,
    pub chat: String,
    pub at: u64,
    pub text: String,
}

/// State added in version 2; empty when an older profile is opened.
#[derive(Serialize, Deserialize, Default)]
pub struct Saved {
    /// Our envelope key pair (secret half).
    seal_sk: String,
    /// Post-quantum sessions, with every device whose app has them.
    #[serde(default)]
    pq: crate::pq::Keys,
    /// Other devices' envelope keys, checked against their signature.
    seals: HashMap<String, String>,
    fallback: Option<SignedKey>,
    fallback_at: u64,
    /// Waiting for a device's keys.
    wait_dev: HashMap<String, Vec<Job>>,
    /// Waiting for an account's device list.
    wait_acct: HashMap<String, Vec<Job>>,
    outbox: VecDeque<Queued>,
    next: u64,
    /// My message id -> (attachment, devices it was sent to), until all are sent.
    uploads: HashMap<String, (String, u32)>,
    /// The other pieces of big files, by the same message id.
    #[serde(default)]
    more_uploads: HashMap<String, Vec<String>>,
    /// Account -> its messages to confirm.
    receipts: BTreeMap<String, Vec<String>>,
    /// The same for messages I opened.
    #[serde(default)]
    reads: BTreeMap<String, Vec<String>>,
    /// Accounts whose messages are dropped unseen. They are not told.
    #[serde(default)]
    pub blocked: BTreeSet<String>,
    seen: VecDeque<String>,
    /// Only in the link code of a new device: whoever links it must have seen the code.
    #[serde(default)]
    link: String,
    /// My own devices' names.
    names: HashMap<String, String>,
    /// Where the relay sends an empty wake-up ping.
    push: Option<String>,
    /// SOCKS5 proxy (Tor) for every connection to the relay.
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default)]
    pub has_duress: bool,
    /// Encrypts account backups; made from the recovery phrase.
    #[serde(default)]
    backup_key: Option<String>,
    /// Freshly restored from a backup: our device list isn't published yet.
    #[serde(default)]
    restore: Option<Restore>,
    /// My own profile, everyone else's, and who has the current version of mine.
    #[serde(default)]
    profile: Profile,
    #[serde(default)]
    profiles: HashMap<String, Profile>,
    #[serde(default)]
    shared: HashSet<String>,
    /// Groups I left and deleted, up to which change: a late message must not bring them back.
    #[serde(default)]
    gone: HashMap<String, u64>,
    /// Group keys from people the admin hasn't told me about yet: (account, device, body).
    #[serde(default)]
    early: Vec<(String, String, String)>,
    /// Votes that came before their poll: (chat, account, poll, choices).
    #[serde(default)]
    early_votes: Vec<(String, String, String, BTreeSet<u8>)>,
    /// Links into my groups.
    #[serde(default)]
    invites: HashMap<String, Invite>,
    /// Groups I asked to join: the admin I asked, and when.
    #[serde(default)]
    joining: HashMap<String, (String, u64)>,
    /// Disappearing timer that chats I start begin with.
    #[serde(default)]
    pub default_ttl: Option<u64>,
    /// Don't show my name and photo to someone who added me until I accept them.
    #[serde(default)]
    pub hide_profile: bool,
    /// Everyone's stories of the last day. Of mine: `reactions` says who looked. Of others: `Read` = I did.
    #[serde(default)]
    pub stories: Vec<Msg>,
    /// Who doesn't get mine.
    #[serde(default)]
    pub story_hide: BTreeSet<String>,
    /// My own folders above the chat list.
    #[serde(default)]
    pub folders: Vec<Folder>,
    /// Messages to send at a certain time.
    #[serde(default)]
    pub later: Vec<Later>,
    /// Who asked for my profile, and when, so nobody can make this device answer all day.
    #[serde(default)]
    answered: HashMap<String, u64>,
    /// Chat history on its way to this new device.
    #[serde(default)]
    history: Vec<FileRef>,
    /// Reports of problems I made, newest first.
    #[serde(default)]
    pub tickets: Vec<crate::client::Report>,
    /// What the owner signed last: where reports go, who is on the team, what is announced.
    #[serde(default)]
    pub board: proto::desk::Board,
    /// Announcements not to show again.
    #[serde(default)]
    pub hushed: Vec<String>,
    /// I'm on the team that answers reports; and the newest ticket this device knows of.
    #[serde(default)]
    pub pass: Option<(proto::desk::Signed, proto::desk::Pass)>,
    /// I'm the owner.
    #[serde(default)]
    pub owned: Option<crate::client::Owned>,
    #[serde(default)]
    pub desk_seen: i64,
    /// Chat background, kept like an attachment.
    #[serde(default)]
    pub wallpaper: Option<FileRef>,
    /// What downloads by itself on this device.
    #[serde(default)]
    pub load_photos: Load,
    #[serde(default)]
    pub load_files: Load,
    /// When the last backup was written, and where this device writes one every day.
    #[serde(default)]
    pub backup_at: u64,
    #[serde(default)]
    pub auto_backup: Option<AutoBackup>,
    /// The copy on the server that the 12 words alone bring back. None: from before there was one, and never decided.
    #[serde(default)]
    pub safe: Option<Safe>,
    /// Names of copies that shouldn't be there any more.
    #[serde(default)]
    old_safes: Vec<String>,
    /// Don't remind of a backup before this. 0 = there was nothing to lose yet.
    #[serde(default)]
    pub remind: u64,
    /// The device I asked to become the main one.
    #[serde(default)]
    pub handing: Option<String>,
    /// The one that was it before me: my chat history may still come from there.
    #[serde(default)]
    was_main: Option<String>,
}

pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub this: bool,
}

pub struct Core {
    acc: Account,
    /// Signs our device list. Only on the device that created the account (the primary).
    account_key: Option<Ed25519SecretKey>,
    /// Our account id; None until this device has been linked.
    pub me: Option<String>,
    pub device: String,
    pub device_name: String,
    lists: HashMap<String, Known>,
    sessions: HashMap<String, Vec<Session>>,
    out_groups: HashMap<String, GroupSession>,
    in_groups: HashMap<String, InGroup>,
    /// Group payloads that arrived before their key: (from device, payload json).
    stash: Vec<(String, String)>,
    pub v2: Saved,
    /// Attachments (ciphertext) not written to disk yet.
    pub files: HashMap<String, Vec<u8>>,
    /// Set when a message with a file may have gone, so its file can be deleted.
    pub tidy: bool,
    /// Lookups wanted: devices' keys and accounts' device lists.
    pub want_keys: Vec<String>,
    pub want_devices: Vec<String>,
    pub chats: BTreeMap<String, Chat>,
    pub server: String,
    pub out: Vec<Out>,
    /// The relay's key at Google's push service, once it told us.
    pub vapid: Option<String>,
    pub dirty: bool,
    pub notice: Option<String>,
    /// This device was removed from its account: the app must wipe it.
    pub revoked: bool,
    /// Accounts / devices already reported as unreachable, so retries don't repeat the notice.
    unreachable: HashSet<String>,
    /// The last few notices, for a report of a problem. In memory only.
    recent: VecDeque<String>,
    /// Devices with only an Olm session: when their keys were last asked for, to see if their app is newer now.
    asked: HashMap<String, u64>,
    /// The board is older than what I just heard of.
    pub want_board: bool,
    /// Chats that received something since the app last took this (for notifications).
    pub incoming: HashSet<String>,
    /// Chat -> who is writing there -> until when to show it.
    typing: HashMap<String, HashMap<String, u64>>,
    /// Now on a connection that costs by the megabyte.
    metered: bool,
    /// When I last said that I'm writing, by chat; and when I last heard from people.
    typed: HashMap<String, u64>,
    heard: HashMap<String, u64>,
    /// The one call there can be. Never saved.
    pub call: Option<Call>,
    /// Or this one, in a group.
    pub room: Option<Room>,
}

fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("serialize")
}

fn verify(id: &str, msg: &str, sig: &str) -> Result<(), String> {
    let k = Ed25519PublicKey::from_base64(id).map_err(|e| e.to_string())?;
    let s = Ed25519Signature::from_base64(sig).map_err(|e| e.to_string())?;
    k.verify(msg.as_bytes(), &s).map_err(|_| "bad signature".to_string())
}

/// A message that isn't shown in a chat.
fn control(body: Body) -> Job {
    let inner = Inner { id: String::new(), ts: now(), ttl: None, group: None, to: None, reply: None, mentions: vec![], body };
    let quiet = matches!(inner.body, Body::Receipt { .. } | Body::Read { .. } | Body::Opened { .. } | Body::AskProfile | Body::Profile(_) | Body::StorySeen { .. } | Body::StoryGone { .. } | Body::Typing { .. })
        || matches!(&inner.body, Body::Call { part, .. } if !matches!(part, call::Part::Offer { .. }));
    let live = matches!(inner.body, Body::Typing { .. });
    Job { body: json(&inner), raw: false, msg: None, quiet, live, call: false }
}

/// None = from a newer app that can say things this one doesn't know.
fn read_inner(pt: &[u8]) -> Result<Option<Inner>, String> {
    match serde_json::from_slice(pt) {
        Ok(i) => Ok(Some(i)),
        Err(_) if serde_json::from_slice::<serde_json::Value>(pt).is_ok_and(|v| v["body"].is_object() || v["body"].is_string()) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn valid_id(id: &str) -> bool {
    Ed25519PublicKey::from_base64(id).is_ok()
}

pub fn short_id(id: &str) -> String {
    format!("anon-{}", id.chars().filter(|c| c.is_ascii_alphanumeric()).take(6).collect::<String>())
}

/// Signal-style safety number: 60 digits from both account keys, same on both sides.
pub fn safety_number(a: &str, b: &str) -> String {
    use sha2::{Digest, Sha512};
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    let h = Sha512::digest(format!("ghosting-safety:{x}:{y}"));
    h.chunks(5)
        .take(12)
        .map(|c| format!("{:05}", c.iter().fold(0u64, |acc, b| acc << 8 | *b as u64) % 100_000))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether what somebody was told by `them` (their safety number, public key or QR code) fits the key we have.
pub fn same_identity(me: &str, them: &str, said: &str) -> bool {
    let said: String = said.split_whitespace().collect();
    let key = said.strip_prefix(CONTACT_PREFIX).map_or(said.as_str(), |c| c.split(':').next().unwrap_or(""));
    key == them || said == safety_number(me, them).replace(' ', "")
}

pub fn ttl_label(t: Option<u64>) -> String {
    match t {
        None => "off".into(),
        Some(s) if s < 60 => format!("{s} sec"),
        Some(s) if s < 3600 => format!("{} min", s / 60),
        Some(s) if s < 86400 => format!("{} hr", s / 3600),
        Some(s) => format!("{} days", s / 86400),
    }
}

impl Core {
    fn blank(server: String, device_name: String) -> Disk {
        Disk {
            account: Account::new().pickle(),
            account_key: None,
            me: None,
            device_name,
            lists: HashMap::new(),
            sessions: HashMap::new(),
            out_groups: HashMap::new(),
            in_groups: HashMap::new(),
            stash: vec![],
            pending_dev: HashMap::new(),
            pending_acct: HashMap::new(),
            chats: BTreeMap::new(),
            server,
            saved: Saved::default(),
        }
    }

    /// A brand-new account; this device becomes its primary.
    pub fn new_account(server: String, device_name: String) -> Self {
        let key = Ed25519SecretKey::new();
        let mut d = Self::blank(server, device_name);
        d.account_key = Some(key.to_base64());
        d.me = Some(key.public_key().to_base64());
        let mut c = Self::from_disk(d);
        let me = c.device.clone();
        c.v2.names.insert(me.clone(), c.device_name.clone());
        c.publish_list(vec![me]);
        c
    }

    /// A device waiting to be linked to an existing account by scanning `link_code()`.
    pub fn new_unlinked(server: String, device_name: String) -> Self {
        let mut d = Self::blank(server, device_name);
        d.saved.link = b64(random::<16>());
        Self::from_disk(d)
    }

    pub fn from_disk(d: Disk) -> Self {
        let acc = Account::from_pickle(d.account);
        let mut v2 = d.saved;
        if v2.seal_sk.is_empty() {
            v2.seal_sk = envelope::keypair().0;
        }
        v2.pq.ready();
        let mut c = Core {
            device: acc.ed25519_key().to_base64(),
            acc,
            account_key: d.account_key.and_then(|k| Ed25519SecretKey::from_base64(&k).ok()),
            me: d.me,
            device_name: d.device_name,
            lists: d.lists,
            sessions: d.sessions.into_iter().map(|(k, v)| (k, v.into_iter().map(Session::from_pickle).collect())).collect(),
            out_groups: d.out_groups.into_iter().map(|(k, v)| (k, GroupSession::from_pickle(v))).collect(),
            in_groups: d
                .in_groups
                .into_iter()
                .map(|(k, v)| {
                    let sess = InboundGroupSession::from_pickle(v.pickle);
                    // Up to 0.6 the device wasn't part of the name.
                    let k = if k.contains('|') { k } else { group_key(&v.device, &k) };
                    (k, InGroup { until: v.until, sender: v.sender, device: v.device, group: v.group, sess, seen: v.seen })
                })
                .collect(),
            stash: d.stash,
            v2,
            files: HashMap::new(),
            tidy: true,
            want_keys: vec![],
            want_devices: vec![],
            chats: d.chats,
            server: d.server,
            out: vec![],
            dirty: false,
            notice: None,
            revoked: false,
            unreachable: HashSet::new(),
            asked: HashMap::new(),
            want_board: false,
            recent: VecDeque::new(),
            vapid: None,
            incoming: HashSet::new(),
            typing: HashMap::new(),
            metered: false,
            typed: HashMap::new(),
            heard: HashMap::new(),
            call: None,
            room: None,
        };
        c.upgrade(d.pending_dev, d.pending_acct);
        c
    }

    /// Bring a version 1 profile up to date. Does nothing to a current one.
    fn upgrade(&mut self, dev: HashMap<String, Vec<(String, Option<String>)>>, acct: HashMap<String, Vec<OldJob>>) {
        let mut dropped = false;
        let mut job = |body: String, raw: bool, att: bool| {
            dropped |= att;
            (!att).then_some(Job { body, raw, msg: None, quiet: false, live: false, call: false })
        };
        for (id, v) in dev {
            self.v2.wait_dev.entry(id).or_default().extend(v.into_iter().filter_map(|(inner, att)| job(inner, false, att.is_some())));
        }
        for (id, v) in acct {
            self.v2.wait_acct.entry(id).or_default().extend(v.into_iter().filter_map(|j| match j {
                OldJob::Olm { inner, att } => job(inner, false, att.is_some()),
                OldJob::Raw { payload } => job(payload, true, false),
            }));
        }
        if dropped {
            self.notice = Some("A file was still waiting to be sent in the old format. Please send it again.".into());
        }
        for m in self.chats.values_mut().flat_map(|c| &mut c.msgs) {
            if let MsgBody::File { file, data, .. } = &mut m.body {
                if let Some(bytes) = (!data.is_empty()).then(|| b64d(std::mem::take(data)).ok()).flatten() {
                    let (f, ct) = FileRef::make(&bytes);
                    self.files.insert(f.id.clone(), ct);
                    *file = f;
                    self.dirty = true;
                }
            }
        }
        for c in self.chats.values_mut() {
            // Groups made before there were admins: the creator is the last one on the list.
            if let (Some(m), true) = (&c.group, c.admin.is_empty()) {
                c.admin = m.last().cloned().unwrap_or_default();
            }
            // Everything can be picked, answered and deleted by id.
            for m in c.msgs.iter_mut().filter(|m| m.id.is_empty()) {
                m.id = b64(random::<16>());
                self.dirty = true;
            }
        }
        // Device names used to be public in the signed list; take them out of it.
        let named: Vec<Device> = self.me.as_ref().and_then(|m| self.lists.get(m)).map_or(vec![], |k| k.list.devices.clone());
        if named.iter().any(|d| !d.name.is_empty()) {
            self.v2.names.extend(named.iter().filter(|d| !d.name.is_empty()).map(|d| (d.id.clone(), d.name.clone())));
            self.publish_list(named.into_iter().map(|d| d.id).collect());
        }
    }

    pub fn to_disk(&self) -> Vec<u8> {
        let d = Disk {
            account: self.acc.pickle(),
            account_key: self.account_key.as_ref().map(|k| k.to_base64()),
            me: self.me.clone(),
            device_name: self.device_name.clone(),
            lists: self.lists.clone(),
            sessions: self.sessions.iter().map(|(k, v)| (k.clone(), v.iter().map(|s| s.pickle()).collect())).collect(),
            out_groups: self.out_groups.iter().map(|(k, v)| (k.clone(), v.pickle())).collect(),
            in_groups: self
                .in_groups
                .iter()
                .map(|(k, v)| {
                    let d = InGroupDisk { until: v.until, sender: v.sender.clone(), device: v.device.clone(), group: v.group.clone(), pickle: v.sess.pickle(), seen: v.seen.clone() };
                    (k.clone(), d)
                })
                .collect(),
            stash: self.stash.clone(),
            pending_dev: HashMap::new(),
            pending_acct: HashMap::new(),
            chats: BTreeMap::new(),
            server: self.server.clone(),
            saved: Saved::default(),
        };
        // big parts serialized by reference to avoid cloning every message
        let mut v = serde_json::to_value(&d).expect("serialize");
        v["chats"] = serde_json::to_value(&self.chats).expect("serialize");
        v["saved"] = serde_json::to_value(&self.v2).expect("serialize");
        serde_json::to_vec(&v).expect("serialize")
    }

    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice::<Disk>(bytes).map(Self::from_disk).map_err(|e| e.to_string())
    }

    fn send(&mut self, m: C2S) {
        self.out.push(Out::Msg(json(&m)));
    }

    fn me(&self) -> &str {
        self.me.as_deref().unwrap_or("")
    }

    pub fn is_primary(&self) -> bool {
        self.account_key.is_some()
    }

    /// Marked as part of the Ghosting team, as its owner signed it.
    pub fn on_team(&self, account: &str) -> bool {
        !self.v2.board.team.is_empty() && self.v2.board.on_team(account)
    }

    pub fn name_of(&self, id: &str) -> String {
        if Some(id) == self.me.as_deref() {
            return "You".into();
        }
        self.title(id)
    }

    fn sign_key(&self, k: Curve25519PublicKey) -> SignedKey {
        let key = k.to_base64();
        SignedKey { sig: self.acc.sign(key_message(&key)).to_base64(), key }
    }

    // ---------- devices ----------

    /// Shown as a QR code on a new device; the primary scans it to link.
    pub fn link_code(&self) -> String {
        format!("{LINK_PREFIX}{}:{}:{}", self.device, self.device_name, self.v2.link)
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        let Some(k) = self.me.as_ref().and_then(|m| self.lists.get(m)) else { return vec![] };
        k.list.devices.iter().map(|d| {
            let this = d.id == self.device;
            let name = if this { Some(&self.device_name) } else { self.v2.names.get(&d.id) };
            DeviceInfo { id: d.id.clone(), name: name.cloned().unwrap_or_else(|| short_id(&d.id)), this }
        }).collect()
    }

    /// The keys of an account's devices, as its signed list names them.
    pub fn device_keys(&self, account: &str) -> Vec<String> {
        self.lists.get(account).map_or(vec![], |k| k.list.devices.iter().map(|d| d.id.clone()).collect())
    }

    fn has_device(&self, account: &str, device: &str) -> bool {
        self.lists.get(account).is_some_and(|k| k.list.devices.iter().any(|d| d.id == device))
    }

    fn owner(&self, device: &str) -> Option<&str> {
        self.lists.values().find(|k| k.list.devices.iter().any(|d| d.id == device)).map(|k| k.list.account.as_str())
    }

    /// Primary only: sign and publish a new version of our device list.
    fn publish_list(&mut self, devices: Vec<String>) {
        self.publish_after(0, devices);
    }

    /// `version`: the newest one known to exist, if that isn't in `lists`.
    fn publish_after(&mut self, version: u64, devices: Vec<String>) {
        let Some(key) = &self.account_key else { return };
        let account = key.public_key().to_base64();
        // The clock, so a list from a restored backup is newer than any the lost device published.
        let version = self.lists.get(&account).map_or(0, |k| k.list.version).max(version).saturating_add(1).max(now());
        let devices = devices.into_iter().map(|id| Device { id, name: String::new() }).collect();
        let list = json(&DeviceList { account: account.clone(), version, devices });
        let signed = SignedList { sig: key.sign(list_message(&list).as_bytes()).to_base64(), list };
        self.send(C2S::PublishDevices { list: json(&signed) });
        if let Err(e) = self.accept_list(&account, &json(&signed)) {
            self.notice = Some(e);
        }
    }

    /// Tell the relay which account this device is in, so it can pass on a revocation at once.
    fn claim_account(&mut self) {
        if let Some(k) = self.me.as_ref().and_then(|m| self.lists.get(m)) {
            let list = json(&k.signed);
            self.send(C2S::PublishDevices { list });
        }
    }

    /// Returns the new device's id.
    pub fn link_device(&mut self, code: &str) -> Result<String, String> {
        if !self.is_primary() {
            return Err("Only the main device can add devices".into());
        }
        let (id, name) = code.trim().strip_prefix(LINK_PREFIX).and_then(|r| r.split_once(':')).ok_or("Invalid link code")?;
        // A device from before 0.7 shows no secret.
        let (name, secret) = name.rsplit_once(':').filter(|(_, s)| b64d(s).is_ok_and(|s| s.len() == 16)).unwrap_or((name, ""));
        if !valid_id(id) {
            return Err("Invalid link code".into());
        }
        let mut devices: Vec<String> = self.lists[self.me()].list.devices.iter().map(|d| d.id.clone()).collect();
        if devices.iter().any(|d| d == id) {
            return Err("This device is already linked".into());
        }
        if devices.len() >= MAX_DEVICES {
            return Err("There are too many devices".into());
        }
        devices.push(id.to_string());
        self.v2.names.insert(id.to_string(), name.chars().take(40).collect());
        self.publish_list(devices);
        let contacts = self
            .chats
            .iter()
            .filter(|(_, c)| c.group.is_none())
            .map(|(k, c)| Contact { id: k.clone(), name: c.name.clone(), verified: c.verified })
            .collect();
        let groups = self
            .chats
            .iter()
            .filter_map(|(k, c)| self.group_info(k).filter(|_| !c.left))
            .collect();
        let waiting = self.chats.iter().filter(|(_, c)| !c.accepted).map(|(k, _)| k.clone()).collect();
        let blocked = self.v2.blocked.iter().cloned().collect();
        self.post(id, control(Body::Provision { contacts, groups, waiting, blocked, link: secret.into() }));
        // One each: a photo is up to 64 KB and all of them would not fit in one message.
        for (contact, profile) in self.v2.profiles.clone() {
            self.post(id, control(Body::ContactProfile { id: contact, profile }));
        }
        if self.v2.profile != Profile::default() {
            self.post(id, control(Body::Profile(self.v2.profile.clone())));
        }
        let me = self.me().to_string();
        self.deliver(&[me], control(Body::DeviceNames(self.v2.names.clone())));
        self.share_desk();
        self.dirty = true;
        Ok(id.to_string())
    }

    pub fn revoke_device(&mut self, id: &str) -> Result<(), String> {
        if !self.is_primary() {
            return Err("Only the main device can revoke devices".into());
        }
        if id == self.device {
            return Err("The main device can't be revoked".into());
        }
        self.v2.handing.take_if(|h| h == id);
        let devices = self.lists[self.me()].list.devices.iter().map(|d| d.id.clone()).filter(|d| d != id).collect();
        self.publish_list(devices);
        self.dirty = true;
        Ok(())
    }

    /// This device signs out; its data goes once the outbox is empty.
    pub fn bye(&mut self) {
        self.end_call();
        self.end_room();
        self.set_push(None);
        if let Some(me) = self.me.clone().filter(|_| !self.is_primary()) {
            self.deliver(&[me], control(Body::Bye));
        }
        self.dirty = true;
    }

    pub fn all_sent(&self) -> bool {
        self.v2.outbox.is_empty()
    }

    /// Take a signed list if it is newer than what we have; forget removed devices.
    fn accept_list(&mut self, account: &str, signed: &str) -> Result<(), String> {
        if signed.len() > MAX_LIST {
            return Err("the device list is too long".into());
        }
        let s: SignedList = serde_json::from_str(signed).map_err(|e| e.to_string())?;
        let list = s.verify().ok_or("device list has a bad signature")?;
        if list.account != account {
            return Err("device list for the wrong account".into());
        }
        if list.devices.len() > MAX_DEVICES {
            return Err("the device list is too long".into());
        }
        if self.v2.restore.is_some() && Some(account) == self.me.as_deref() {
            return Ok(()); // still says we don't exist; finish_restore replaces it
        }
        let old = self.lists.get(account).map(|k| k.list.clone());
        if let Some(o) = &old {
            if list.version <= o.version {
                // rollback attempt (or stale relay), or nothing new: keep ours, it is still the newest we trust
                self.lists.get_mut(account).expect("present").fetched = now();
                return Ok(());
            }
        }
        let mut again = (vec![], vec![]);
        if old.as_ref().is_none_or(|o| list.version > o.version) {
            let removed: Vec<String> =
                old.iter().flat_map(|o| &o.devices).map(|d| d.id.clone()).filter(|id| !list.devices.iter().any(|d| d.id == *id)).collect();
            // Anyone can put someone else's device in their own list; dropping it there must not touch the real one.
            let removed: Vec<String> =
                removed.into_iter().filter(|d| !self.lists.iter().any(|(a, k)| a != account && k.list.devices.iter().any(|x| x.id == *d))).collect();
            for d in &removed {
                self.sessions.remove(d);
                self.v2.pq.forget(d);
                self.v2.seals.remove(d);
                self.v2.wait_dev.remove(d);
            }
            let to_removed = |q: &Queued| matches!(&q.item, Item::Send { to, .. } if removed.contains(to));
            let msgs: Vec<String> = self.v2.outbox.iter().filter(|q| to_removed(q)).filter_map(|q| if let Item::Send { msg, .. } = &q.item { msg.clone() } else { None }).collect();
            self.v2.outbox.retain(|q| !to_removed(q));
            // What was on its way to a device that has been replaced goes to its replacement (below).
            let added: Vec<String> = list.devices.iter().map(|d| d.id.clone()).filter(|id| !old.iter().flat_map(|o| &o.devices).any(|d| d.id == *id)).collect();
            again = (msgs, added);
            self.in_groups.retain(|_, g| !removed.contains(&g.device));
            // New or removed devices must not reuse (or keep) our current group keys.
            let gids: Vec<String> = self
                .chats
                .iter()
                .filter(|(_, c)| c.group.as_ref().is_some_and(|m| m.iter().any(|x| x == account)))
                .map(|(k, _)| k.clone())
                .collect();
            for g in gids {
                self.out_groups.remove(&g);
            }
            if Some(account) == self.me.as_deref() && !list.devices.iter().any(|d| d.id == self.device) {
                self.revoked = true;
            }
        }
        let (main, before) = (list.devices.first().map(|d| d.id.clone()), old.filter(|_| Some(account) == self.me.as_deref()));
        self.lists.insert(account.to_string(), Known { signed: s, list, fetched: now() });
        if let (Some(main), Some(before)) = (main, before) {
            self.look_at_main(&main, &before);
        }
        for m in again.0 {
            self.resend(&m, &again.1);
            self.settle(&m);
        }
        self.dirty = true;
        Ok(())
    }

    // ---------- server events ----------

    pub fn on_server(&mut self, m: S2C) {
        match m {
            S2C::Challenge { nonce } => {
                let sig = self.acc.sign(proto::auth_message(&nonce)).to_base64();
                self.out.push(Out::Hello(json(&C2S::Hello { id: self.device.clone(), sig })));
            }
            S2C::Ready { otk_count, pq, vapid } => {
                self.vapid = vapid;
                self.publish_keys(otk_count);
                if let Some(left) = pq {
                    self.publish_pq(left);
                }
                // The relay may not have our list any more.
                self.claim_account();
                if self.v2.push.is_some() {
                    let endpoint = self.v2.push.clone();
                    self.send(C2S::Push { endpoint });
                }
                self.retry();
            }
            S2C::Deliver { id, payload } => {
                self.on_envelope(&payload);
                // Ack is flushed only after the app has saved state to disk. 0 = the relay didn't keep it.
                if id != 0 {
                    self.send(C2S::Ack { id });
                }
                self.dirty = true;
            }
            // Believed only if our own account key signed us out; a hostile relay can't erase anyone.
            S2C::Revoked { list } => {
                if let Some(me) = self.me.clone() {
                    let _ = self.accept_list(&me, &list);
                }
            }
        }
    }

    fn on_envelope(&mut self, envelope: &str) {
        use sha2::{Digest, Sha256};
        let Ok(raw) = b64d(envelope) else { return };
        let hash = b64(&Sha256::digest(raw)[..16]);
        if self.v2.seen.contains(&hash) {
            return;
        }
        // Not sealed for us: junk, nothing to tell the user.
        let Some(l) = envelope::open(&self.v2.seal_sk, &self.device, envelope).and_then(|b| serde_json::from_slice::<Letter>(&b).ok()) else { return };
        self.v2.seen.push_back(hash);
        if self.v2.seen.len() > MAX_SEEN {
            self.v2.seen.pop_front();
        }
        if let Err(e) = self.on_payload(&l.from, &l.payload) {
            let who = self.owner(&l.from).map_or_else(|| short_id(&l.from), |a| self.name_of(a));
            self.notice = Some(format!("Couldn't decrypt a message from {who}: {e}"));
        }
    }

    /// Ask again for whatever a waiting message still needs (the other side had never been online,
    /// or the relay restarted and lost it). Without this it would wait for the next message typed.
    pub fn retry(&mut self) {
        self.want_devices.extend(self.me.clone().filter(|_| self.v2.restore.is_some()));
        self.want_devices.extend(self.v2.wait_acct.keys().cloned());
        self.want_keys.extend(self.v2.wait_dev.keys().cloned());
    }

    fn publish_keys(&mut self, otk_count: usize) {
        self.acc.generate_one_time_keys(TARGET_OTKS.saturating_sub(otk_count));
        // Not on every connection: only one older fallback key is kept, and messages made with it may still be on the way.
        if self.v2.fallback.is_none() || now().saturating_sub(self.v2.fallback_at) > FALLBACK_AGE {
            self.acc.generate_fallback_key();
            let k = self.acc.fallback_key().into_values().next().expect("just generated");
            self.v2.fallback = Some(self.sign_key(k));
            self.v2.fallback_at = now();
        }
        let otks = self.acc.one_time_keys().into_values().map(|k| self.sign_key(k)).collect();
        let fallback = self.v2.fallback.clone().expect("set above");
        let m = C2S::PublishKeys { identity: self.sign_key(self.acc.curve25519_key()), seal: self.seal_key(), fallback, otks };
        self.acc.mark_keys_as_published();
        self.send(m);
        self.dirty = true;
    }

    fn publish_pq(&mut self, left: usize) {
        let acc = &self.acc;
        match self.v2.pq.publish(TARGET_OTKS.saturating_sub(left), now(), FALLBACK_AGE, &|m| acc.sign(m).to_base64()) {
            Ok((last, one)) => self.send(C2S::PublishPq { last, one }),
            Err(e) => self.notice = Some(e),
        }
        self.dirty = true;
    }

    pub fn recent(&self) -> impl Iterator<Item = &String> {
        self.recent.iter()
    }

    /// For the app to show, once.
    pub fn take_notice(&mut self) -> Option<String> {
        let n = self.notice.take()?;
        // Without the name in it.
        let quiet = n.strip_prefix("Couldn't decrypt a message from ").and_then(|r| r.split_once(": ")).map(|(_, e)| format!("Couldn't decrypt a message: {e}"));
        self.recent.push_back(quiet.unwrap_or_else(|| n.clone()));
        if self.recent.len() > 5 {
            self.recent.pop_front();
        }
        Some(n)
    }

    /// Something can be encrypted for this device right away.
    fn has_session(&self, device: &str) -> bool {
        self.v2.pq.knows(device) || (!self.v2.pq.met(device) && self.sessions.get(device).is_some_and(|v| !v.is_empty()))
    }

    fn seal_key(&self) -> SignedKey {
        let key = envelope::public(&self.v2.seal_sk).expect("our own key");
        SignedKey { sig: self.acc.sign(seal_message(&key)).to_base64(), key }
    }

    fn learn_seal(&mut self, device: &str, k: &SignedKey) -> Result<(), String> {
        verify(device, &seal_message(&k.key), &k.sig)?;
        self.v2.seals.insert(device.to_string(), k.key.clone());
        Ok(())
    }

    pub fn on_keys(&mut self, id: String, keys: Option<PreKeys>) {
        // A second answer to a retried request: nothing is waiting any more.
        if !self.v2.wait_dev.contains_key(&id) && !self.asked.contains_key(&id) {
            return;
        }
        let res = keys.ok_or_else(|| "This device has never been online".to_string()).and_then(|k| {
            // The relay is untrusted: every key must be signed by the device we asked for.
            self.learn_seal(&id, &k.seal)?;
            if self.v2.pq.knows(&id) {
                return Ok(());
            }
            if let Some(b) = &k.pq {
                let me = self.device.clone();
                return self.v2.pq.start(&me, &id, b, |m, s| verify(&id, m, s));
            }
            // shortcut: a relay that hides `pq` from us gets Olm inside the post-quantum envelope. Refuse once 0.5 is gone.
            if self.v2.pq.met(&id) {
                return Err("The server gave no keys for this device".into());
            }
            if self.sessions.contains_key(&id) {
                return Ok(());
            }
            verify(&id, &key_message(&k.identity.key), &k.identity.sig)?;
            verify(&id, &key_message(&k.otk.key), &k.otk.sig)?;
            let ik = Curve25519PublicKey::from_base64(&k.identity.key).map_err(|e| e.to_string())?;
            let otk = Curve25519PublicKey::from_base64(&k.otk.key).map_err(|e| e.to_string())?;
            let s = self.acc.create_outbound_session(SessionConfig::version_2(), ik, otk).map_err(|e| e.to_string())?;
            self.add_session(&id, s);
            Ok(())
        });
        match res {
            Ok(()) => {
                self.unreachable.remove(&id);
                let jobs = self.v2.wait_dev.remove(&id).unwrap_or_default();
                let msgs: Vec<String> = jobs.iter().filter_map(|j| j.msg.clone()).collect();
                for j in jobs {
                    self.post(&id, j);
                }
                msgs.iter().for_each(|m| self.settle(m));
            }
            // keep waiting: retried by retry()
            Err(e) => {
                if self.unreachable.insert(id) {
                    self.notice = Some(e);
                }
            }
        }
        self.dirty = true;
    }

    pub fn on_devices(&mut self, account: String, list: Option<String>) {
        if self.v2.restore.is_some() && Some(&account) == self.me.as_ref() {
            self.finish_restore(list);
            return;
        }
        let res = list.ok_or_else(|| format!("Account not found on the server (never online): {}", short_id(&account)));
        match res.and_then(|l| self.accept_list(&account, &l)) {
            Ok(()) => {
                self.unreachable.remove(&account);
                let jobs = self.v2.wait_acct.remove(&account).unwrap_or_default();
                let msgs: Vec<String> = jobs.iter().filter_map(|j| j.msg.clone()).collect();
                for j in jobs {
                    self.run_job(&account, j);
                }
                msgs.iter().for_each(|m| self.settle(m));
            }
            // keep waiting: retried by retry()
            Err(e) => {
                if self.unreachable.insert(account) {
                    self.notice = Some(e);
                }
            }
        }
        self.dirty = true;
    }

    fn add_session(&mut self, device: &str, s: Session) {
        let v = self.sessions.entry(device.to_string()).or_default();
        v.push(s);
        let extra = v.len().saturating_sub(MAX_SESSIONS_PER_DEVICE);
        v.drain(..extra);
    }

    // ---------- sending ----------

    /// What makes this account part of the team, or its owner, goes to all my devices.
    pub(crate) fn share_desk(&mut self) {
        let Some(me) = self.me.clone() else { return };
        if let Some(o) = self.v2.owned.clone() {
            self.deliver(&[me.clone()], control(Body::Owner(o)));
        }
        if let Some((s, _)) = self.v2.pass.clone() {
            self.deliver(&[me], control(Body::Desk(s)));
        }
    }

    /// Somebody else is on the team now, or stays on it with new keys.
    pub(crate) fn give_pass(&mut self, id: &str, pass: proto::desk::Signed) {
        self.deliver(&[id.to_string()], control(Body::Desk(pass)));
    }

    /// Only what the owner signed for this account, and never an older one again.
    pub(crate) fn take_pass(&mut self, s: proto::desk::Signed) {
        let p = proto::desk::Owner::ours().and_then(|o| o.read::<proto::desk::Pass>(&s));
        let Some(p) = p.filter(|p| self.me.as_ref().is_some_and(|me| p.is_for(me))) else { return };
        if self.v2.pass.as_ref().is_none_or(|(_, old)| old.seq < p.seq) {
            self.want_board |= p.seq > self.v2.board.seq;
            self.v2.pass = Some((s, p));
            self.dirty = true;
        }
    }

    /// Run `job` for every device of every account (our own other devices included).

    fn deliver(&mut self, accounts: &[String], job: Job) {
        for a in accounts {
            if self.lists.get(a).is_some_and(|k| now().saturating_sub(k.fetched) < LIST_TTL) {
                self.run_job(a, job.clone());
            } else {
                self.v2.wait_acct.entry(a.clone()).or_default().push(job.clone());
                self.want_devices.push(a.clone());
            }
        }
        if let Some(m) = &job.msg {
            self.settle(m);
        }
    }

    fn run_job(&mut self, account: &str, job: Job) {
        let devs: Vec<String> =
            self.lists.get(account).map_or(vec![], |k| k.list.devices.iter().map(|d| d.id.clone()).filter(|d| *d != self.device).collect());
        for d in devs {
            self.post(&d, job.clone());
        }
    }

    /// Encrypt for one device and put it in the outbox, or wait for its keys.
    fn post(&mut self, to: &str, job: Job) {
        let seal_pk = self.v2.seals.get(to).cloned();
        let ready = seal_pk.filter(|_| job.raw || self.has_session(to));
        let Some(seal_pk) = ready else {
            self.v2.wait_dev.entry(to.to_string()).or_default().push(job);
            self.want_keys.push(to.to_string());
            return;
        };
        // Perhaps that app has been updated since.
        if !job.raw && !self.v2.pq.met(to) && self.asked.get(to).is_none_or(|t| now().saturating_sub(*t) > 86400) {
            self.asked.insert(to.into(), now());
            self.want_keys.push(to.into());
        }
        let sealed = self.payload_for(to, &job).and_then(|payload| {
            let letter = Letter { from: self.device.clone(), payload };
            envelope::seal(&seal_pk, to, json(&letter).as_bytes())
        });
        match sealed {
            Ok(payload) => {
                if let Some((_, n)) = job.msg.as_ref().and_then(|m| self.v2.uploads.get_mut(m)) {
                    *n += 1;
                }
                self.enqueue(Item::Send { to: to.to_string(), payload, msg: job.msg, quiet: job.quiet, live: job.live, call: job.call });
            }
            Err(e) => self.notice = Some(e),
        }
    }

    fn payload_for(&mut self, to: &str, job: &Job) -> Result<String, String> {
        if job.raw {
            return Ok(job.body.clone());
        }
        let account = self.me().to_string();
        if self.v2.pq.knows(to) {
            let acc = &self.acc;
            let (ty, ct, sig) = self.v2.pq.encrypt(&self.device, to, job.body.as_bytes(), &|m| acc.sign(m).to_base64())?;
            // Signed only in messages that open a session.
            let first = !sig.is_empty();
            let list = first.then(|| self.lists.get(&account).map(|k| json(&k.signed))).flatten();
            let kind = Kind::Signal { ty, sig, account, list, seal: first.then(|| self.seal_key()) };
            return Ok(json(&Payload { kind, body: b64(ct) }));
        }
        let curve_sig = self.sign_key(self.acc.curve25519_key()).sig;
        let s = self.sessions.get_mut(to).and_then(|v| v.last_mut()).ok_or("No session")?;
        let msg = s.encrypt(&job.body).map_err(|e| e.to_string())?;
        let first = matches!(msg, OlmMessage::PreKey(_));
        let list = first.then(|| self.lists.get(&account).map(|k| json(&k.signed))).flatten();
        let (ty, ct) = msg.to_parts();
        let kind = Kind::Olm { ty, curve_sig, account, list, seal: first.then(|| self.seal_key()) };
        Ok(json(&Payload { kind, body: b64(ct) }))
    }

    // ---------- outbox: survives a crash, a lock and being offline ----------

    fn enqueue(&mut self, item: Item) {
        self.v2.next += 1;
        self.v2.outbox.push_back(Queued { n: self.v2.next, at: now(), item, after: 0 });
        self.dirty = true;
    }

    /// Something about a call, which doesn't wait for anything.
    pub fn next_call_item(&self) -> Option<&Queued> {
        self.v2.outbox.iter().find(|q| matches!(q.item, Item::Send { call: true, .. }) && q.after <= now())
    }

    /// The next thing for the relay. A message waits for its file, and whatever else goes to the same device waits
    /// with it: Olm keeps only a few keys for messages that arrive out of order. Everyone else needn't wait.
    pub fn next_item(&self) -> Option<&Queued> {
        let t = now();
        let (mut files, mut devices) = (HashSet::new(), HashSet::new());
        let mut other = None;
        for q in &self.v2.outbox {
            match &q.item {
                Item::Send { call: true, .. } => {}
                Item::Send { to, msg, .. } => {
                    if devices.contains(to) || msg.as_ref().is_some_and(|m| files.contains(m)) {
                        devices.insert(to);
                    } else if q.after <= t {
                        return Some(q);
                    }
                }
                // Queued by an older version, which didn't say for which message.
                Item::Upload { msg, .. } if msg.is_empty() => return other.or(Some(q)),
                Item::Upload { msg, .. } => {
                    files.insert(msg);
                    other = other.or(Some(q));
                }
                _ => other = other.or(Some(q)),
            }
        }
        other.filter(|q| q.after <= t)
    }

    /// What became of outbox entry `n`.
    pub fn item_done(&mut self, n: u64, r: Outcome) {
        let Some(i) = self.v2.outbox.iter().position(|q| q.n == n) else { return };
        let q = &mut self.v2.outbox[i];
        let keep = match r {
            _ if matches!(q.item, Item::Send { live: true, .. }) => false,
            Outcome::Ok | Outcome::Never => false,
            Outcome::Later | Outcome::Offline => now().saturating_sub(q.at) < OUTBOX_AGE,
        };
        if keep {
            // One full mailbox must not hold up everyone else. An upload must stay ahead of its message, though.
            if let (Outcome::Later, Item::Send { to, .. }) = (&r, &q.item) {
                q.after = now() + 60;
                // Perhaps that device is gone and there is another.
                let to = to.clone();
                self.want_devices.extend(self.owner(&to).map(String::from));
            }
            return;
        }
        let q = self.v2.outbox.remove(i).expect("found above");
        match q.item {
            Item::Send { msg: Some(m), .. } => self.settle(&m),
            // A view-once photo isn't kept here once it is gone.
            Item::Upload { .. } => self.tidy = true,
            _ => {}
        }
        self.dirty = true;
    }

    /// Nothing left to send for this message: mark it sent, and tell the relay how many devices will fetch its file.
    fn settle(&mut self, msg: &str) {
        let is = |m: &Option<String>| m.as_deref() == Some(msg);
        let waiting = self.v2.outbox.iter().any(|q| matches!(&q.item, Item::Send { msg, .. } if is(msg)))
            || self.v2.wait_dev.values().chain(self.v2.wait_acct.values()).flatten().any(|j| is(&j.msg));
        if waiting {
            return;
        }
        if let Some(m) = self.find(msg).filter(|m| m.state == State::Sending) {
            m.state = State::Sent;
        }
        if let Some((id, count)) = self.v2.uploads.remove(msg) {
            let more = self.v2.more_uploads.remove(msg).unwrap_or_default();
            for id in std::iter::once(id).chain(more) {
                self.enqueue(Item::Reads { id, count });
            }
        }
        self.dirty = true;
    }

    fn find(&mut self, msg: &str) -> Option<&mut Msg> {
        self.chats.values_mut().flat_map(|c| c.msgs.iter_mut().rev()).chain(&mut self.v2.stories).find(|m| m.mine && m.id == msg)
    }

    /// Confirm what arrived since the last call, one message per person.
    pub fn flush_receipts(&mut self) {
        for (account, ids) in std::mem::take(&mut self.v2.receipts) {
            self.deliver(&[account], control(Body::Receipt { ids }));
        }
        for (account, ids) in std::mem::take(&mut self.v2.reads) {
            self.deliver(&[account], control(Body::Read { ids }));
        }
    }

    // ---------- attachments ----------

    /// The next attachment to download.
    pub fn next_download(&self, skip: &HashSet<String>) -> Option<&FileRef> {
        let shown = self.chats.values().filter(|c| c.accepted).flat_map(|c| &c.msgs).chain(&self.v2.stories).flat_map(|m| m.body.parts());
        self.v2.history.iter().chain(shown).find(|f| f.state == FileState::Waiting && !skip.contains(&f.id))
    }

    /// `ct` = what the relay had; None = it is gone.
    pub fn downloaded(&mut self, id: &str, ct: Option<Vec<u8>>) {
        let mut done = false;
        let shown = self.chats.values_mut().flat_map(|c| &mut c.msgs).chain(&mut self.v2.stories).flat_map(|m| m.body.parts_mut());
        for file in self.v2.history.iter_mut().chain(shown) {
            if file.id != id || file.state != FileState::Waiting {
                continue;
            }
            // GCM tag = integrity check: any tampering on the relay fails here.
            file.state = match &ct {
                Some(ct) if file.open(ct).is_some() => FileState::Ready,
                _ => FileState::Lost,
            };
            done |= file.state == FileState::Ready;
            self.dirty = true;
        }
        if let (true, Some(ct)) = (done, ct) {
            self.files.insert(id.to_string(), ct);
            self.enqueue(Item::Done { id: id.to_string() });
        }
    }

    /// Ids of every attachment still in a chat or waiting to be uploaded.
    pub fn file_ids(&self) -> HashSet<String> {
        // Not my own view-once photos: they only stay until they are uploaded.
        let shown = self.chats.values().flat_map(|c| &c.msgs).chain(&self.v2.stories).filter(|m| !(m.mine && m.body.is_once())).flat_map(|m| m.body.parts());
        let leaving = self.v2.outbox.iter().filter_map(|q| if let Item::Upload { id, .. } = &q.item { Some(id.clone()) } else { None });
        shown.chain(&self.v2.history).chain(&self.v2.wallpaper).map(|f| f.id.clone()).chain(leaving).collect()
    }

    /// Let this person in: their files download, and what they already sent is confirmed.
    pub fn accept_chat(&mut self, chat: &str) {
        let Some(c) = self.chats.get_mut(chat).filter(|c| !c.accepted) else { return };
        c.accepted = true;
        if c.group.is_none() {
            let ids: Vec<String> = c.msgs.iter().filter(|m| !m.mine && !m.id.is_empty()).map(|m| m.id.clone()).collect();
            let seen = c.unread == 0;
            self.v2.receipts.entry(chat.to_string()).or_default().extend(ids.clone());
            if seen {
                self.confirm_read(chat, ids);
            }
            self.share_profile(vec![chat.to_string()]);
        }
        self.dirty = true;
    }

    /// Where the relay should send an empty wake-up ping, or None.
    pub fn set_push(&mut self, endpoint: Option<String>) {
        if self.v2.push != endpoint {
            self.v2.push = endpoint.clone();
            self.dirty = true;
            self.send(C2S::Push { endpoint });
        }
    }

    /// Create (or rotate) our Megolm session for a group and share its key via Olm.
    fn group_session(&mut self, gid: &str) -> Option<&mut GroupSession> {
        let chat = self.chats.get(gid)?;
        let members = chat.group.clone().filter(|_| !chat.left)?;
        let rotate = self.out_groups.get(gid).is_none_or(|g| g.message_index() >= MEGOLM_ROTATE);
        if rotate {
            let gs = GroupSession::new(vodozemac::megolm::SessionConfig::version_2());
            let key = control(Body::GroupKey { group: self.group_info(gid)?, session_key: gs.session_key().to_base64() });
            self.deliver(&members, key);
            self.out_groups.insert(gid.to_string(), gs);
        }
        self.out_groups.get_mut(gid)
    }

    /// For my QR code: my ID and the name I chose, so whoever scans it sees the name at once.
    pub fn contact_code(&self) -> String {
        match (self.me(), &self.v2.profile.name) {
            (me, name) if name.is_empty() => me.to_string(),
            (me, name) => format!("{CONTACT_PREFIX}{me}:{name}"),
        }
    }

    /// `id`: a bare ID or a `contact_code`. Returns the ID.
    pub fn add_contact(&mut self, id: &str, name: &str) -> Result<String, String> {
        let (id, theirs) = match id.trim().strip_prefix(CONTACT_PREFIX) {
            Some(code) => code.split_once(':').ok_or("Invalid ID")?,
            None => (id.trim(), ""),
        };
        if !valid_id(id) {
            return Err("Invalid ID".into());
        }
        if Some(id) == self.me.as_deref() {
            return Err("That's your own ID".into());
        }
        let name = if name.trim().is_empty() { short_id(id) } else { name.trim().to_string() };
        let ttl = self.v2.default_ttl;
        let c = self.chats.entry(id.to_string()).or_insert_with(|| Chat { ttl, ..Default::default() });
        c.name = name;
        if self.is_blocked(id) {
            self.set_blocked(id, false);
        }
        self.accept_chat(id);
        if !theirs.is_empty() && !self.v2.profiles.contains_key(id) {
            self.on_profile(id, Profile { name: theirs.into(), ..Default::default() });
        }
        self.deliver(&[id.to_string()], control(Body::AskProfile));
        self.dirty = true;
        Ok(id.to_string())
    }

    pub fn create_group(&mut self, name: String, mut members: Vec<String>) -> String {
        let gid = b64(random::<16>());
        let me = self.me().to_string();
        members.retain(|m| *m != me);
        members.push(me.clone());
        self.chats.insert(gid.clone(), Chat { name, group: Some(members), admin: me, ttl: self.v2.default_ttl, ..Default::default() });
        self.group_session(&gid);
        self.system(&gid, "Group created");
        gid
    }

    pub fn send_text(&mut self, chat: &str, text: String) {
        self.send_reply(chat, text, None);
    }

    /// `reply`: id of the message this answers.
    pub fn send_reply(&mut self, chat: &str, text: String, reply: Option<String>) {
        if text.len() > MAX_TEXT {
            self.notice = Some("This message is too long. Send it as a file instead.".into());
            return;
        }
        let (text, mentions) = self.find_mentions(chat, &text);
        self.send_body(chat, Body::Text(text.clone()), MsgBody::Text(text), reply, mentions);
    }

    /// Photos, videos and sounds lose their metadata and file name here, whatever the app did before.
    pub fn send_file(&mut self, chat: &str, name: String, data: &[u8]) {
        match prepare(name, data) {
            Ok((name, pieces)) => {
                let (parts, cts): (Vec<_>, Vec<_>) = pieces.into_iter().unzip();
                self.files.extend(parts.iter().map(|p| p.id.clone()).zip(cts));
                self.send_parts(chat, name, parts, 0);
            }
            Err(e) => self.notice = Some(e),
        }
    }

    /// `parts`: from `prepare`, with their ciphertext on disk or in `files`. `looks`: a photo or video to be looked at once or twice; 0 = as often as they like.
    pub fn send_parts(&mut self, chat: &str, name: String, parts: Vec<FileRef>, looks: u8) {
        self.tidy = true; // whatever doesn't get sent below
        let mut parts = parts.into_iter();
        let Some(file) = parts.next() else { return };
        let more: Vec<_> = parts.collect();
        let local = MsgBody::File { name, file, more, once: looks > 0, looks: if looks > 1 { 2 } else { 0 }, data: String::new() };
        let Some(body) = wire(&local) else { return };
        self.send_body(chat, body, local, None, vec![]);
    }

    pub fn send_poll(&mut self, chat: &str, question: &str, options: Vec<String>, multi: bool) -> Result<(), String> {
        let options = options.iter().map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect();
        let p = Poll { question: question.trim().into(), options, multi, ..Default::default() };
        if !p.sane() {
            return Err("A poll needs a question and 2 to 12 short answers".into());
        }
        let local = MsgBody::Poll(p);
        if let Some(body) = wire(&local) {
            self.send_body(chat, body, local, None, vec![]);
        }
        Ok(())
    }

    fn send_body(&mut self, chat_id: &str, body: Body, local: MsgBody, reply: Option<String>, mentions: Vec<String>) {
        let Some(me) = self.me.clone() else { return };
        if self.is_blocked(chat_id) {
            self.notice = Some("You blocked this person".into());
            return;
        }
        self.accept_chat(chat_id);
        let Some(chat) = self.chats.get(chat_id) else { return };
        let ttl = chat.ttl;
        let id = b64(random::<16>());
        if chat.left {
            self.notice = Some("You are no longer in this group".into());
            return;
        }
        let to = chat.group.clone().unwrap_or_else(|| vec![chat_id.to_string()]);
        let parts: Vec<String> = local.parts().iter().map(|p| p.id.clone()).collect();
        self.upload(&id, parts);
        self.typed.remove(chat_id);
        let ts = now();
        let msg = Msg { id: id.clone(), state: State::Sending, mine: true, sender: me, ts, expires: ttl.map(|t| ts + t), body: local, reply: reply.clone(), reactions: BTreeMap::new(), edited: false, mentions: mentions.clone() };
        self.push(chat_id, msg);
        self.dispatch(chat_id, body, reply, mentions, Some(id));
        self.share_profile(to);
    }

    /// Queue these attachments ahead of message `msg`.
    fn upload(&mut self, msg: &str, parts: Vec<String>) {
        for id in &parts {
            self.enqueue(Item::Upload { id: id.clone(), msg: msg.into() });
        }
        let mut parts = parts.into_iter();
        if let Some(first) = parts.next() {
            self.v2.uploads.insert(msg.into(), (first, 0));
            let more: Vec<_> = parts.collect();
            if !more.is_empty() {
                self.v2.more_uploads.insert(msg.into(), more);
            }
        }
    }

    /// Encrypt for everyone in the chat and my other devices. `msg`: the message of mine it carries, if any.
    fn dispatch(&mut self, chat_id: &str, body: Body, reply: Option<String>, mentions: Vec<String>, msg: Option<String>) {
        let Some(chat) = self.chats.get(chat_id) else { return };
        let (ttl, group) = (chat.ttl, chat.group.clone());
        let inner = Inner {
            id: msg.clone().unwrap_or_default(),
            ts: now(),
            ttl,
            group: group.as_ref().map(|_| chat_id.to_string()),
            to: group.is_none().then(|| chat_id.to_string()),
            reply,
            mentions,
            body,
        };
        match group {
            None => {
                let mut to = vec![chat_id.to_string(), self.me().to_string()];
                to.dedup(); // notes to myself
                self.deliver(&to, Job { body: json(&inner), raw: false, msg, quiet: false, live: false, call: false });
            }
            Some(members) => {
                let Some(gs) = self.group_session(chat_id) else { return };
                let session = gs.session_id();
                let body = gs.encrypt(json(&inner)).to_base64();
                let payload = json(&Payload { kind: Kind::Group { session }, body });
                self.deliver(&members, Job { body: payload, raw: true, msg, quiet: false, live: false, call: false });
            }
        }
    }

    /// The same message once more, for devices that weren't there when it was sent.
    fn resend(&mut self, msg: &str, devices: &[String]) {
        let Some((id, c)) = self.chats.iter().find(|(_, c)| c.msgs.iter().any(|m| m.mine && m.id == msg)) else { return };
        let m = c.msgs.iter().find(|m| m.id == msg).expect("just found");
        let Some(body) = wire(&m.body) else { return };
        let (chat, group) = (id.clone(), c.group.is_some());
        let inner = Inner { id: m.id.clone(), ts: m.ts, ttl: c.ttl, group: group.then(|| id.clone()), to: (!group).then(|| id.clone()), reply: m.reply.clone(), mentions: m.mentions.clone(), body };
        let mut job = Job { body: json(&inner), raw: false, msg: Some(msg.into()), quiet: false, live: false, call: false };
        if group {
            let Some(gs) = self.group_session(&chat) else { return };
            let session = gs.session_id();
            job = Job { body: json(&Payload { kind: Kind::Group { session }, body: gs.encrypt(&job.body).to_base64() }), raw: true, ..job };
        }
        for d in devices {
            self.post(d, job.clone());
        }
    }

    pub fn set_ttl(&mut self, chat: &str, ttl: Option<u64>) {
        if let Some(c) = self.chats.get_mut(chat) {
            c.ttl = ttl;
        }
        self.system(chat, &format!("Disappearing messages: {}", ttl_label(ttl)));
    }

    pub fn set_verified(&mut self, chat: &str, v: bool) {
        if let Some(c) = self.chats.get_mut(chat) {
            c.verified = v;
            self.dirty = true;
        }
    }

    pub fn rename(&mut self, chat: &str, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        // The admin renames a group for everyone.
        if self.can_edit(chat) {
            self.change_group(chat, |g| g.name = name.to_string());
        } else if let Some(c) = self.chats.get_mut(chat) {
            c.name = name.to_string();
            self.dirty = true;
        }
    }

    /// Other devices and the other side keep their copy. A group is left first, or it would come right back.
    pub fn delete_chat(&mut self, chat: &str) {
        if let Some(c) = self.chats.get(chat).filter(|c| c.group.is_some()) {
            // Strangers don't get to know that anyone looked.
            let until = if c.accepted { now().max(c.rev + 1) } else { u64::MAX };
            if c.accepted {
                self.leave_group(chat);
            }
            self.v2.gone.insert(chat.to_string(), until);
        }
        self.chats.remove(chat);
        self.v2.later.retain(|l| l.chat != chat);
        self.v2.folders.iter_mut().for_each(|f| f.chats.retain(|c| c != chat));
        self.out_groups.remove(chat);
        self.tidy = true;
        self.dirty = true;
    }

    pub fn mark_read(&mut self, chat: &str) {
        if let Some(c) = self.chats.get_mut(chat).filter(|c| c.unread > 0) {
            let new = c.msgs.iter().rev().filter(|m| !m.mine && !m.id.is_empty()).take(c.unread as usize).map(|m| m.id.clone()).collect();
            c.unread = 0;
            c.mentioned = false;
            self.dirty = true;
            if c.accepted && c.group.is_none() {
                self.confirm_read(chat, new);
            }
        }
    }

    fn push(&mut self, chat: &str, m: Msg) {
        let named = self.me.as_ref().is_some_and(|me| m.mentions.contains(me));
        if let Some(t) = self.typing.get_mut(chat) {
            t.remove(&m.sender);
        }
        if let Some(c) = self.chats.get_mut(chat) {
            if !m.mine {
                c.mentioned |= named;
                if !c.muted || named {
                    self.incoming.insert(chat.to_string());
                    c.archived = false;
                }
                c.unread += 1;
            }
            c.msgs.push(m);
        }
        self.dirty = true;
    }

    fn system(&mut self, chat: &str, text: &str) {
        let me = self.me().to_string();
        self.push(chat, Msg { id: b64(random::<16>()), state: State::Sent, mine: true, sender: me, ts: now(), expires: None, body: MsgBody::System(text.into()), reply: None, reactions: BTreeMap::new(), edited: false, mentions: vec![] });
    }

    /// Drop expired messages. Returns true if anything was removed.
    pub fn sweep(&mut self) -> bool {
        let t = now();
        let mut changed = false;
        for c in self.chats.values_mut() {
            let n = c.msgs.len();
            c.msgs.retain(|m| m.expires.is_none_or(|e| e > t));
            changed |= n != c.msgs.len();
        }
        self.start_reminding();
        let n = self.v2.stories.len();
        self.v2.stories.retain(|m| m.expires.is_none_or(|e| e > t));
        let k = self.in_groups.len();
        self.in_groups.retain(|_, g| g.until == 0 || g.until > t);
        self.dirty |= k != self.in_groups.len();
        changed |= n != self.v2.stories.len();
        self.dirty |= changed;
        self.tidy |= changed;
        self.sweep_call();
        self.sweep_room();
        // An offer nobody could be told of for a minute is no use either.
        self.v2.outbox.retain(|q| !matches!(q.item, Item::Send { call: true, .. }) || q.at + 60 > t);
        // Typing that couldn't be told at once is stale.
        self.v2.outbox.retain(|q| !matches!(q.item, Item::Send { live: true, .. }) || q.at + TYPING_SHOWN > t);
        changed
    }

    // ---------- receiving ----------

    fn on_payload(&mut self, from: &str, payload: &str) -> Result<(), String> {
        let p: Payload = serde_json::from_str(payload).map_err(|e| e.to_string())?;
        match &p.kind {
            Kind::Olm { account, list, seal, .. } | Kind::Signal { account, list, seal, .. } => {
                let (account, list, seal) = (account.clone(), list.clone(), seal.clone());
                if let Some(l) = list {
                    self.accept_list(&account, &l)?;
                }
                // The letter names the sending device; its account's signed list must contain it.
                if !self.has_device(&account, from) {
                    return Err("The sending device isn't in that account (it may have been revoked)".into());
                }
                let ct = b64d(&p.body).map_err(|e| e.to_string())?;
                let pt = match &p.kind {
                    Kind::Olm { ty, curve_sig, .. } => self.olm_decrypt(from, &OlmMessage::from_parts(*ty, &ct).map_err(|e| e.to_string())?, curve_sig)?,
                    Kind::Signal { ty, sig, .. } => self.v2.pq.decrypt(&self.device, from, *ty, &ct, sig, |m, s| verify(from, m, s))?,
                    Kind::Group { .. } => unreachable!("matched above"),
                };
                // Only now is `from` proven.
                if let Some(k) = seal {
                    self.learn_seal(from, &k)?;
                }
                let Some(inner) = read_inner(&pt)? else { return Ok(()) };
                self.accept(&account, from, inner, None)
            }
            Kind::Group { session } => {
                let Some(ig) = self.in_groups.get_mut(&group_key(from, session)) else {
                    // key not here yet (Olm key-share may still be in flight)
                    if payload.len() > MAX_WAITING / 4 {
                        return Err("the message is too long".into());
                    }
                    let mut bytes = self.stash.iter().map(|(_, p)| p.len()).sum::<usize>() + payload.len();
                    while self.stash.len() >= MAX_STASH || bytes > MAX_WAITING {
                        // Whoever we know nothing of goes first: a stranger's junk must not push out what a friend said.
                        let i = self.stash.iter().position(|(f, _)| self.owner(f).is_none()).unwrap_or(0);
                        bytes -= self.stash.remove(i).1.len();
                    }
                    self.stash.push((from.to_string(), payload.to_string()));
                    return Ok(());
                };
                let msg = MegolmMessage::from_base64(&p.body).map_err(|e| e.to_string())?;
                let d = ig.sess.decrypt(&msg).map_err(|e| e.to_string())?;
                if !ig.seen.insert(d.message_index) {
                    return Err("The same message was sent twice".into());
                }
                let pt = d.plaintext;
                // Sender identity comes from who shared the Megolm key over Olm, not from the letter.
                let (sender, device, group) = (ig.sender.clone(), ig.device.clone(), ig.group.clone());
                let Some(inner) = read_inner(&pt)? else { return Ok(()) };
                if inner.group.as_deref() != Some(group.as_str()) {
                    return Err("group mismatch".into());
                }
                self.accept(&sender, &device, inner, Some(group))
            }
        }
    }

    fn olm_decrypt(&mut self, from: &str, msg: &OlmMessage, curve_sig: &str) -> Result<Vec<u8>, String> {
        if let Some(v) = self.sessions.get_mut(from) {
            for s in v.iter_mut().rev() {
                if let Ok(pt) = s.decrypt(msg) {
                    return Ok(pt);
                }
            }
        }
        let OlmMessage::PreKey(pk) = msg else { return Err("No session".into()) };
        // A session we already have but that can't read this: a replay, which a fallback key would accept again.
        if self.sessions.get(from).is_some_and(|v| v.iter().any(|s| s.session_id() == pk.session_id())) {
            return Err("The same message was sent twice".into());
        }
        // Bind the sender's Curve25519 key to the Ed25519 device id the letter claims.
        verify(from, &key_message(&pk.identity_key().to_base64()), curve_sig)?;
        let r = self.acc.create_inbound_session(SessionConfig::version_2(), pk.identity_key(), pk).map_err(|e| e.to_string())?;
        self.add_session(from, r.session);
        Ok(r.plaintext)
    }

    fn accept(&mut self, from: &str, device: &str, mut inner: Inner, group: Option<String>) -> Result<(), String> {
        let mine = Some(from) == self.me.as_deref();
        // Not linked to anyone yet: nobody else has anything to say.
        if self.me.is_none() && !matches!(inner.body, Body::Provision { .. }) {
            return Ok(());
        }
        if inner.id.len() > MAX_ID {
            return Err("bad message".into());
        }
        inner.reply = inner.reply.filter(|r| r.len() <= MAX_ID);
        inner.mentions.retain(|m| m.len() <= MAX_ID);
        if !mine && self.is_blocked(from) {
            // Groups we share keep working; what this person says or does in them is not shown.
            let needed = match &inner.body {
                Body::Leave { .. } => true,
                Body::Group(g) | Body::GroupKey { group: g, .. } => self.chats.contains_key(&g.id),
                _ => false,
            };
            if !needed {
                return Ok(());
            }
        }
        if !mine && now().saturating_sub(inner.ts) < HEARD {
            self.heard.insert(from.to_string(), now());
        }
        let body = match inner.body {
            Body::Provision { contacts, groups, waiting, blocked, link } => {
                // Only an unlinked device takes this, and only for an account whose signed list names it.
                let ok = self.me.is_none() && self.has_device(from, &self.device);
                if !ok {
                    return Err("unexpected provisioning message".into());
                }
                // The relay knows this device's key too and could name it in a list of its own; the code it hasn't seen.
                if link != self.v2.link {
                    self.notice = Some("This device wasn't linked: update Ghosting on your main device, remove this one there and link it again".into());
                    return Ok(());
                }
                self.me = Some(from.to_string());
                self.claim_account();
                self.v2.blocked.extend(blocked);
                for c in contacts {
                    self.chats.insert(c.id, Chat { name: c.name, verified: c.verified, ..Default::default() });
                }
                for g in groups {
                    self.chats.insert(g.id, Chat { name: g.name, group: Some(g.members), admin: g.admin, admins: g.admins, rev: g.rev, owner_rev: g.owner_rev, ..Default::default() });
                }
                for id in waiting {
                    if let Some(c) = self.chats.get_mut(&id) {
                        c.accepted = false;
                    }
                }
                self.dirty = true;
                return Ok(());
            }
            Body::ContactProfile { id, profile } => {
                if !mine || id == from {
                    return Err("unexpected contact profile".into());
                }
                self.on_profile(&id, profile);
                return Ok(());
            }
            Body::GroupKey { group, session_key } => return self.on_group_key(from, device, group, session_key),
            Body::Group(info) => {
                self.apply_group(from, device, info)?;
                self.retry_early();
                return Ok(());
            }
            Body::Leave { group } => {
                self.on_leave(from, &group);
                return Ok(());
            }
            Body::React { .. } | Body::Delete { .. } | Body::Edit { .. } | Body::Vote { .. } | Body::ClosePoll { .. } | Body::Pin { .. } => return self.on_change(from, inner, group),
            Body::Profile(p) => {
                self.on_profile(from, p);
                return Ok(());
            }
            // A little more, because names in it became marks.
            Body::Text(t) if t.len() > MAX_TEXT + (4 << 10) => return Err("the message is too long".into()),
            Body::Text(t) => MsgBody::Text(t),
            Body::Poll { question, options, multi } => {
                let p = Poll { question, options, multi, ..Default::default() };
                if !p.sane() {
                    return Err("bad poll".into());
                }
                MsgBody::Poll(p)
            }
            b @ Body::File { .. } => self.hold(file_body(b)?),
            Body::Story { body } => return self.on_story(from, inner.id, inner.ts, *body),
            Body::StorySeen { id, emoji } => {
                self.on_story_seen(from, &id, emoji);
                return Ok(());
            }
            Body::StoryGone { id } => {
                self.on_story_gone(from, &id);
                return Ok(());
            }
            Body::Call { id, part } => {
                self.on_call(from, inner.ts, id, part);
                return Ok(());
            }
            Body::Room { group, id, part } => {
                self.on_room(from, inner.ts, group, id, part);
                return Ok(());
            }
            Body::Typing { group } => {
                self.on_typing(from, group);
                return Ok(());
            }
            Body::Opened { chat, id } => {
                self.on_opened(from, &chat, &id);
                return Ok(());
            }
            Body::AskProfile => {
                self.on_ask_profile(from);
                return Ok(());
            }
            Body::Join { group, token } => {
                self.on_join(from, &group, &token);
                return Ok(());
            }
            Body::Invite { group, invite } => {
                if mine {
                    self.keep_invite(&group, invite);
                }
                return Ok(());
            }
            Body::History { parts } => {
                // From the main device, which linked this one.
                let main = mine && self.lists.get(from).and_then(|k| k.list.devices.first()).is_some_and(|d| d.id == device) || (mine && self.v2.was_main.as_deref() == Some(device));
                if !main || parts.len() > 100 || parts.iter().any(|p| !proto::valid_blob(&p.id)) {
                    return Err("unexpected chat history".into());
                }
                self.v2.history = parts.into_iter().map(|p| p.waiting(FileState::Waiting)).collect();
                self.dirty = true;
                return Ok(());
            }
            Body::Receipt { ids } => {
                self.on_receipt(from, &ids, State::Delivered);
                return Ok(());
            }
            Body::Read { ids } => {
                self.on_receipt(from, &ids, State::Read);
                return Ok(());
            }
            Body::Block { id, on } => {
                if mine {
                    self.apply_block(&id, on);
                }
                return Ok(());
            }
            Body::Bye => {
                if mine && self.is_primary() {
                    self.revoke_device(device)?;
                }
                return Ok(());
            }
            Body::Main(h) => return self.on_main(from, device, *h),
            Body::MainTaken { list } => return self.on_main_taken(from, device, &list),
            Body::Desk(s) => {
                self.take_pass(s);
                return Ok(());
            }
            Body::Owner(o) => {
                if mine && self.v2.owned.as_ref().is_none_or(|old| old.seq < o.seq) {
                    self.want_board |= o.seq > self.v2.board.seq;
                    self.v2.owned = Some(o);
                    self.dirty = true;
                }
                return Ok(());
            }
            Body::DeviceNames(names) => {
                if mine {
                    self.v2.names = names;
                    self.dirty = true;
                }
                return Ok(());
            }
        };
        // A copy of what I sent from another device goes under the chat it was sent to.
        let chat_id = self.route(from, &inner.to, &group)?;
        if group.as_ref().is_some_and(|g| !self.chats.contains_key(g) && self.v2.gone.contains_key(g)) {
            return Ok(());
        }
        if group.is_none() && !self.chats.contains_key(&chat_id) {
            self.chats.insert(chat_id.clone(), Chat { name: short_id(&chat_id), accepted: mine, ..Default::default() });
        }
        let chat = self.chats.get_mut(&chat_id).ok_or("unknown chat")?;
        if let Some(m) = &chat.group {
            if !m.iter().any(|x| x == from) {
                return Err("sender not in group".into());
            }
        }
        if !mine && group.is_none() && chat.accepted && !inner.id.is_empty() {
            self.v2.receipts.entry(from.to_string()).or_default().push(inner.id.clone());
        }
        // Ids name messages here (replies, deleting, list rows), so one chat never holds the same id twice.
        if !inner.id.is_empty() && chat.msgs.iter().any(|m| m.id == inner.id) {
            return Ok(());
        }
        if !self.is_new_file(&body) {
            return Err("bad file".into());
        }
        let chat = self.chats.get_mut(&chat_id).ok_or("unknown chat")?;
        let id = if inner.id.is_empty() { b64(random::<16>()) } else { inner.id };
        // The other side picks these numbers: no dates in the future, no overflowing timers.
        let ts = inner.ts.min(now());
        let ttl = inner.ttl.map(|t| t.clamp(1, MAX_TTL));
        chat.accepted |= mine;
        let mentions = if group.is_some() { inner.mentions } else { vec![] };
        if chat.ttl != ttl {
            chat.ttl = ttl;
            let label = format!("{} set disappearing messages: {}", self.name_of(from), ttl_label(ttl));
            self.system(&chat_id, &label);
        }
        let msg = Msg { id, state: State::Sent, mine, sender: from.to_string(), ts, expires: ttl.map(|t| now() + t), body, reply: inner.reply, reactions: BTreeMap::new(), edited: false, mentions: mentions.into_iter().take(MAX_MENTIONS).collect() };
        let poll = matches!(msg.body, MsgBody::Poll(_)).then(|| msg.id.clone());
        self.push(&chat_id, msg);
        if let Some(poll) = poll {
            self.count_early(&chat_id, &poll);
        }
        Ok(())
    }
}

impl Core {
    /// A file is stored under the name its sender gave it, so one that is here already (they know some, from a group)
    /// would be overwritten.
    fn is_new_file(&self, b: &MsgBody) -> bool {
        let parts = b.parts();
        let ids: HashSet<&str> = parts.iter().map(|p| p.id.as_str()).collect();
        ids.len() == parts.len() && (parts.is_empty() || !self.file_ids().iter().any(|i| ids.contains(i.as_str())))
    }
}

/// Characters that nobody sees but that reorder or hide the text around them.
fn is_hidden(c: char) -> bool {
    c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
}

/// A name to show and to save under: without a folder in it, and nothing that makes "exe" look like "jpg". The end stays,
/// since it says what kind of file it is.
fn file_name(s: &str) -> String {
    let all: Vec<char> = s.chars().filter(|c| !is_hidden(*c)).map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let name: String = all[all.len().saturating_sub(200)..].iter().collect();
    Some(name.trim().trim_end_matches('.')).filter(|n| !n.is_empty()).unwrap_or("file").into()
}

/// A file as the other side describes it.
fn file_body(b: Body) -> Result<MsgBody, String> {
    let Body::File { name, id, key, size, more, once, twice } = b else { return Err("bad file".into()) };
    let total = more.iter().fold(size, |n, p| n.saturating_add(p.size));
    if !proto::valid_blob(&id) || more.iter().any(|p| !proto::valid_blob(&p.id)) || more.len() > MAX_FILE / PART || total > MAX_FILE as u64 {
        return Err("bad file".into());
    }
    let name = file_name(&name);
    let state = if total > MAX_AUTO as u64 { FileState::Offered } else { FileState::Waiting };
    let file = Part { id, key, size }.waiting(state);
    Ok(MsgBody::File { name, file, more: more.into_iter().map(|p| p.waiting(state)).collect(), once, looks: if once && twice { 2 } else { 0 }, data: String::new() })
}

/// What the others get for a message of mine.
fn wire(m: &MsgBody) -> Option<Body> {
    Some(match m {
        MsgBody::Text(t) => Body::Text(t.clone()),
        MsgBody::File { name, file, more, once, looks, .. } => {
            Body::File { name: name.clone(), id: file.id.clone(), key: file.key.clone(), size: file.size, more: more.iter().map(Part::of).collect(), once: *once, twice: *looks == 2 }
        }
        MsgBody::Poll(p) => Body::Poll { question: p.question.clone(), options: p.options.clone(), multi: p.multi },
        MsgBody::System(_) | MsgBody::Deleted | MsgBody::Opened | MsgBody::OpenedVideo => return None,
    })
}

/// Take out the metadata and encrypt. Slow for a big file; needs nothing from the profile, so it can run anywhere.
pub fn prepare(name: String, data: &[u8]) -> Result<(String, Vec<(FileRef, Vec<u8>)>), String> {
    if data.len() > MAX_FILE {
        return Err(format!("File is too large (MB limit): {}", MAX_FILE >> 20));
    }
    Ok(match crate::clean::clean(&name, data) {
        // Stickers are recognised by name; it only says which one.
        Some((_, d)) if name.starts_with("sticker_") => (name, FileRef::cut(&d)),
        Some((n, d)) => (n, FileRef::cut(&d)),
        None => (name, FileRef::cut(data)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start of a 64 x 64 picture; nobody here looks further.
    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 64, 0, 64, 1, 1, 0x11, 0];

    /// In-memory relay: prekeys, device lists and routing by device id.
    #[derive(Default)]
    struct Relay {
        prekeys: HashMap<String, (SignedKey, SignedKey, Vec<SignedKey>)>,
        pq: HashMap<String, (SignedKey, Vec<SignedKey>)>,
        /// Devices whose app is from before post-quantum sessions.
        old: HashSet<String>,
        lists: HashMap<String, String>,
        blobs: HashMap<String, Vec<u8>>,
        /// Everything ever sent: (to, envelope).
        wire: Vec<(String, String)>,
    }

    fn file(c: &Core, chat: &str, i: usize) -> Vec<u8> {
        let MsgBody::File { file, .. } = &c.chats[chat].msgs[i].body else { panic!("not a file") };
        file.open(&c.files[&file.id]).unwrap()
    }

    impl Relay {
        fn pump(&mut self, cores: &mut [&mut Core]) {
            for _ in 0..12 {
                let mut deliveries = vec![];
                for i in 0..cores.len() {
                    let c = &mut *cores[i];
                    let me = c.device.clone();
                    for o in std::mem::take(&mut c.out) {
                        let Out::Msg(m) = o else { continue };
                        match serde_json::from_str::<C2S>(&m).unwrap() {
                            C2S::PublishKeys { identity, seal, otks, .. } => {
                                let e = self.prekeys.entry(me.clone()).or_insert((identity, seal.clone(), vec![]));
                                e.1 = seal;
                                e.2.extend(otks);
                            }
                            C2S::PublishPq { last, one } => {
                                let e = self.pq.entry(me.clone()).or_insert((last.clone(), vec![]));
                                e.0 = last;
                                e.1.extend(one);
                            }
                            C2S::PublishDevices { list } => {
                                let l = serde_json::from_str::<SignedList>(&list).unwrap().verify().unwrap();
                                self.lists.insert(l.account, list);
                            }
                            _ => {}
                        }
                    }
                    for id in std::mem::take(&mut c.want_keys) {
                        let pq = self.pq.get_mut(&id).filter(|_| !self.old.contains(&me)).map(|(last, one)| one.pop().unwrap_or(last.clone()));
                        let keys = self.prekeys.get_mut(&id).map(|(i, s, o)| PreKeys { identity: i.clone(), seal: s.clone(), otk: o.pop().unwrap(), pq });
                        c.on_keys(id, keys);
                    }
                    for a in std::mem::take(&mut c.want_devices) {
                        let list = self.lists.get(&a).cloned();
                        c.on_devices(a, list);
                    }
                    c.flush_receipts();
                    while let Some(q) = c.next_call_item().or(c.next_item()).cloned() {
                        c.item_done(q.n, Outcome::Ok);
                        match q.item {
                            Item::Send { to, payload, .. } => deliveries.push((to, payload)),
                            Item::Upload { id, .. } => {
                                self.blobs.insert(id.clone(), c.files[&id].clone());
                            }
                            _ => {}
                        }
                    }
                    if let Some(f) = c.next_download(&HashSet::new()).cloned() {
                        c.downloaded(&f.id, self.blobs.get(&f.id).cloned());
                    }
                }
                for (to, payload) in deliveries {
                    self.wire.push((to.clone(), payload.clone()));
                    if let Some(c) = cores.iter_mut().find(|c| c.device == to) {
                        c.on_server(S2C::Deliver { id: 0, payload });
                    }
                }
            }
        }
    }

    fn texts(c: &Core, chat: &str) -> Vec<String> {
        c.chats[chat].msgs.iter().filter_map(|m| if let MsgBody::Text(t) = &m.body { Some(t.clone()) } else { None }).collect()
    }

    fn acct(c: &Core) -> String {
        c.me.clone().unwrap()
    }

    fn online(r: &mut Relay, cores: &mut [&mut Core]) {
        for c in cores.iter_mut() {
            let pq = (!r.old.contains(&c.device)).then_some(0);
            c.on_server(S2C::Ready { otk_count: 0, pq, vapid: None });
        }
        r.pump(cores);
    }

    #[test]
    fn one_to_one_group_and_file() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c) = (Core::new_account(String::new(), "a".into()), Core::new_account(String::new(), "b".into()), Core::new_account(String::new(), "c".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut c]);
        let (aid, bid) = (acct(&a), acct(&b));

        a.add_contact(&bid, "bob").unwrap();
        a.send_text(&bid, "สวัสดี".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert!(a.notice.is_none() && b.notice.is_none(), "{:?} {:?}", a.notice, b.notice);
        assert_eq!(texts(&b, &aid), ["สวัสดี"]);

        b.send_text(&aid, "hi back".into());
        b.send_file(&aid, "x.txt".into(), b"secret file");
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(texts(&a, &bid), ["สวัสดี", "hi back"]);
        assert_eq!(file(&a, &bid, 2), b"secret file");
        assert!(a.chats[&bid].msgs[0].state == State::Delivered && b.chats[&aid].msgs[2].state == State::Delivered);

        let gid = a.create_group("g".into(), vec![bid.clone(), acct(&c)]);
        a.send_text(&gid, "group hello".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(texts(&b, &gid), ["group hello"]);
        assert_eq!(texts(&c, &gid), ["group hello"]);

        c.send_text(&gid, "from c".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(texts(&a, &gid), ["group hello", "from c"]);

        // persistence roundtrip keeps the ratchets usable
        let mut a2 = Core::load(&a.to_disk()).unwrap();
        a2.send_text(&bid, "after reload".into());
        r.pump(&mut [&mut a2, &mut b, &mut c]);
        assert_eq!(texts(&b, &aid).last().unwrap(), "after reload");
    }

    #[test]
    fn olm_with_old_apps_and_post_quantum_once_they_are_updated() {
        let mut r = Relay::default();
        let (mut a, mut b) = (Core::new_account(String::new(), "a".into()), Core::new_account(String::new(), "b".into()));
        let (aid, bid) = (acct(&a), acct(&b));
        r.old.insert(b.device.clone());
        online(&mut r, &mut [&mut a, &mut b]);
        a.add_contact(&bid, "bob").unwrap();
        a.send_text(&bid, "one".into());
        r.pump(&mut [&mut a, &mut b]);
        b.send_text(&aid, "two".into());
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!((texts(&a, &bid), texts(&b, &aid)), (vec!["one".into(), "two".into()], vec!["one".into(), "two".into()]));
        assert!(!a.v2.pq.met(&b.device) && !b.v2.pq.met(&a.device), "Olm so far");

        r.old.clear();
        b = Core::load(&b.to_disk()).unwrap();
        online(&mut r, &mut [&mut a, &mut b]);
        a.send_text(&bid, "three".into());
        r.pump(&mut [&mut a, &mut b]);
        assert!(!a.v2.pq.met(&b.device), "asked once a day, not for every message");
        a.asked.clear();
        a.send_text(&bid, "four".into());
        r.pump(&mut [&mut a, &mut b]);
        a.send_text(&bid, "five".into());
        r.pump(&mut [&mut a, &mut b]);
        assert!(a.v2.pq.met(&b.device) && b.v2.pq.met(&a.device));
        (a, b) = (Core::load(&a.to_disk()).unwrap(), Core::load(&b.to_disk()).unwrap());
        b.send_text(&aid, "six".into());
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!(texts(&a, &bid), ["one", "two", "three", "four", "five", "six"]);
        assert_eq!(texts(&b, &aid), texts(&a, &bid));
        assert!(a.notice.is_none() && b.notice.is_none(), "{:?} {:?}", a.notice, b.notice);

        // The relay can't talk us back into Olm by hiding the new keys.
        a.v2.pq.expire(&b.device);
        r.old.insert(a.device.clone());
        a.send_text(&bid, "seven".into());
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!(texts(&b, &aid).len(), 6);
        r.old.clear();
        a.retry();
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!(texts(&b, &aid).last().unwrap(), "seven");
    }

    #[test]
    fn stories_reach_the_people_i_picked_for_a_day() {
        let mut r = Relay::default();
        let [mut a, mut b, mut c, mut d] = ["a", "b", "c", "d"].map(|n| Core::new_account(String::new(), n.into()));
        online(&mut r, &mut [&mut a, &mut b, &mut c, &mut d]);
        let (aid, bid, cid) = (acct(&a), acct(&b), acct(&c));
        assert!(a.story_text("nobody there", 0).is_err());
        for id in [&bid, &cid, &acct(&d)] {
            a.add_contact(id, "x").unwrap();
        }
        b.add_contact(&aid, "x").unwrap();
        c.add_contact(&aid, "x").unwrap();
        a.hide_stories_from(vec![cid.clone()]);
        a.story_text(" hello ", 4).unwrap();
        assert_eq!(paper(&a.v2.stories[0].id), 4);
        let (f, ct) = FileRef::make(b"picture");
        a.files.insert(f.id.clone(), ct);
        a.story_file("x.jpg".into(), vec![f]).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        let s = b.stories();
        assert_eq!((s.len(), s[0].1.len(), &s[0].0), (1, 2, &aid));
        assert!(matches!(&s[0].1[0].body, MsgBody::Text(t) if t == "hello"));
        let MsgBody::File { file, .. } = &s[0].1[1].body else { panic!() };
        assert_eq!(file.open(&b.files[&file.id]).unwrap(), b"picture");
        assert!(b.file_ids().contains(&file.id) && a.v2.stories.iter().all(|m| m.state == State::Sent));
        assert!(c.stories().is_empty() && d.stories().is_empty(), "left out, and someone who hasn't added me");
        assert!(b.incoming.is_empty() && b.chats[&aid].msgs.is_empty());

        let (one, two) = (a.v2.stories[0].id.clone(), a.v2.stories[1].id.clone());
        b.see_story(&one, "");
        b.see_story(&one, "❤");
        b.see_story(&one, "");
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(a.v2.stories[0].reactions[&bid], "❤");
        assert!(b.stories()[0].1[0].state == State::Read && b.stories()[0].1[1].state != State::Read);
        // Nobody else can take it back or claim to be it.
        b.deliver(&[aid.clone()], control(Body::StoryGone { id: two.clone() }));
        b.deliver(&[aid.clone()], control(Body::StoryGone { id: one.clone() }));
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!(a.v2.stories.len(), 2);
        a.delete_story(&one);
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!((a.v2.stories.len(), b.v2.stories.len()), (1, 1));
        let mut b = Core::load(&b.to_disk()).unwrap();
        b.v2.stories[0].expires = Some(now());
        assert!(b.sweep() && b.stories().is_empty() && b.file_ids().is_empty());
    }

    #[test]
    fn a_call_rings_is_answered_on_one_device_and_ends() {
        let mut r = Relay::default();
        let [mut a, mut b] = ["a", "b"].map(|n| Core::new_account(String::new(), n.into()));
        let mut b2 = Core::new_unlinked(String::new(), "b2".into());
        online(&mut r, &mut [&mut a, &mut b, &mut b2]);
        b.link_device(&b2.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "b").unwrap();
        a.start_call(&bid, true).unwrap();
        a.call_sdp("offer".into());
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        // Not from strangers.
        assert!(b.call.is_none() && a.call.as_ref().unwrap().step == Step::Calling(false));
        a.end_call();
        b.add_contact(&aid, "a").unwrap();
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        let last = |c: &Core, chat: &str| c.chats[chat].msgs.last().map(|m| (m.body.clone(), m.mine));
        let said = |c: &Core, chat: &str, want: &str, mine: bool| matches!(last(c, chat), Some((MsgBody::System(t), m)) if t == want && m == mine);
        assert!(said(&a, &bid, "Cancelled call", true));
        b2.add_contact(&aid, "a").unwrap();

        a.start_call(&bid, false).unwrap();
        assert!(a.start_call(&bid, false).is_err());
        a.call_sdp("offer".into());
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert_eq!(a.call.as_ref().unwrap().step, Step::Calling(true));
        assert!([&b, &b2].iter().all(|x| x.call.as_ref().is_some_and(|c| c.step == Step::Ringing && c.theirs.as_deref() == Some("offer") && c.key == a.call.as_ref().unwrap().key)));
        b2.take_call();
        b2.call_sdp("answer".into());
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert!(b.call.is_none() && a.call.as_ref().is_some_and(|c| c.step == Step::Connecting && c.theirs.as_deref() == Some("answer")));
        a.call_live();
        b2.call_live();
        for (on, screen) in [(true, false), (true, true), (false, false)] {
            b2.call_camera(on, screen);
            r.pump(&mut [&mut a, &mut b, &mut b2]);
            let c = a.call.as_ref().unwrap();
            assert_eq!((c.their_camera, c.their_screen), (on, screen));
        }
        // From an app that knows no screens.
        assert!(matches!(serde_json::from_str(r#"{"Camera":{"on":true}}"#), Ok(call::Part::Camera { on: true, screen: false })));
        a.end_call();
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert!(a.call.is_none() && b2.call.is_none());
        assert!(said(&a, &bid, "Call: 0:00", true) && said(&b2, &aid, "Call: 0:00", true));

        // A connection that breaks is made again by who called, with a new key, whoever notices first.
        a.start_call(&bid, false).unwrap();
        a.call_sdp("offer".into());
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        b2.take_call();
        b2.call_sdp("answer".into());
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        a.call_live();
        b2.call_live();
        let at = |x: &Core| x.call.as_ref().map(|c| (c.round, c.lost.is_some(), c.key.clone())).unwrap();
        let first = at(&a).2;
        assert!(b2.call_lost());
        a.call_failed();
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert!(at(&a).0 == 1 && at(&a).1 && at(&b2).1, "both noticed: one new connection, not two");
        a.call_sdp("offer 1".into());
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert!(at(&a) == at(&b2) && at(&a).2 != first && b2.call.as_mut().unwrap().theirs.take().unwrap() == "offer 1");
        b2.call_sdp("answer 1".into());
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert_eq!(a.call.as_ref().unwrap().theirs.as_deref(), Some("answer 1"));
        a.call_live();
        b2.call_live();
        assert!(!at(&a).1 && !at(&b2).1 && matches!(a.call.as_ref().unwrap().step, Step::Live(_)));
        // Only the one who was called notices.
        b2.call_failed();
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert!(at(&a).0 == 2 && at(&a).1);
        // Not forever.
        a.call_ages(70);
        a.sweep();
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert!(a.call.is_none() && b2.call.is_none());

        // An older app doesn't know how: there it is over, as before.
        a.start_call(&bid, false).unwrap();
        a.call_sdp("offer".into());
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        b2.take_call();
        let id = a.call.as_ref().unwrap().id.clone();
        a.on_call(&bid, now(), id, serde_json::from_str(r#"{"Answer":{"sdp":"answer"}}"#).unwrap());
        a.call_live();
        assert!(!a.call_lost() && a.call.is_some());
        a.call_failed();
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert!(a.call.is_none() && b2.call.is_none());

        // Nobody picks up; and one that waited too long on the relay only says that it was missed.
        a.start_call(&bid, false).unwrap();
        a.call_sdp("offer".into());
        a.call_ages(50);
        a.sweep();
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert!(said(&a, &bid, "No answer", true) && said(&b, &aid, "Missed call", false));
        // Both at once: one call is left, and it is the same.
        a.start_call(&bid, false).unwrap();
        b.start_call(&aid, false).unwrap();
        a.call_sdp("x".into());
        b.call_sdp("y".into());
        r.pump(&mut [&mut a, &mut b]);
        let (x, y) = (a.call.as_ref().unwrap(), b.call.as_ref().unwrap());
        assert!(x.id == y.id && x.out != y.out);
    }

    #[test]
    fn a_device_that_signs_out_leaves_the_account() {
        let mut r = Relay::default();
        let [mut a, mut b] = ["a", "b"].map(person);
        let mut a2 = Core::new_unlinked(String::new(), "a2".into());
        online(&mut r, &mut [&mut a, &mut b, &mut a2]);
        a.link_device(&a2.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert!(a.devices().len() == 2 && a2.devices().len() == 2);
        // Only my own device can say so, and only for itself.
        b.add_contact(&acct(&a), "a").unwrap();
        b.deliver(&[acct(&a)], control(Body::Bye));
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert_eq!(a.devices().len(), 2);
        a2.bye();
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert!(a2.all_sent() && a.devices().len() == 1 && a.devices()[0].this);
        // The main one can't be taken off its own list.
        a.bye();
        r.pump(&mut [&mut a, &mut b]);
        assert!(!a.revoked && a.devices().len() == 1);
    }

    /// What the apps do: every offer and answer that is wanted. Then everyone hears everyone.
    fn meet(r: &mut Relay, all: &mut [&mut Core]) {
        for _ in 0..4 {
            r.pump(all);
            for x in all.iter_mut() {
                let todo: Vec<(String, bool)> = x.room.iter().flat_map(|r| r.links.values()).filter(|l| if l.out { l.step == room::LinkStep::Offering } else { l.theirs.is_some() }).map(|l| (l.id.clone(), l.out)).collect();
                for (l, out) in todo {
                    x.room.as_mut().unwrap().links.values_mut().filter(|k| k.id == l && !out).for_each(|k| assert_eq!(k.theirs.take().unwrap(), "offer"));
                    x.room_sdp(&l, if out { "offer" } else { "answer" }.into());
                }
            }
            r.pump(all);
            for x in all.iter_mut() {
                let up: Vec<String> = x.room.iter().flat_map(|r| r.links.values()).filter(|l| l.step == room::LinkStep::Connecting && (!l.out || l.theirs.as_deref() == Some("answer"))).map(|l| l.id.clone()).collect();
                up.iter().for_each(|l| x.room_live(l));
            }
        }
    }

    #[test]
    fn a_group_call_connects_everyone_with_everyone() {
        use room::LinkStep;
        let mut r = Relay::default();
        let [mut a, mut b, mut c, mut d, mut e] = ["a", "b", "c", "d", "e"].map(person);
        online(&mut r, &mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        let ids: Vec<String> = [&a, &b, &c, &d, &e].map(acct).to_vec();
        for (i, id) in ids.iter().enumerate().skip(1) {
            a.add_contact(id, &format!("p{i}")).unwrap();
        }
        let gid = a.create_group("g".into(), ids[1..].to_vec());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        let ringing = |x: &Core| x.room.as_ref().is_some_and(|r| r.ringing);
        a.start_room(&gid, true).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert!(!ringing(&b) && b.room_in(&gid).is_none(), "not in a group that wasn't accepted");
        a.end_room();
        for x in [&mut b, &mut c, &mut d, &mut e] {
            x.accept_chat(&gid);
        }
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);

        let live = |x: &Core| x.room.iter().flat_map(|r| &r.links).filter(|(_, l)| l.step == LinkStep::Live).map(|(a, _)| a.clone()).collect::<Vec<_>>();
        let key = |x: &Core, who: &str| x.room.as_ref().unwrap().links[who].key.clone();

        a.start_room(&gid, true).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert!([&b, &c, &d, &e].iter().all(|x| ringing(x)) && b.start_call(&ids[0], false).is_err());
        // Two answer at the same moment.
        b.take_room(false);
        c.take_room(true);
        meet(&mut r, &mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert_eq!((live(&a).len(), live(&b).len(), live(&c).len()), (2, 2, 2));
        assert!(key(&a, &ids[1]) == key(&b, &ids[0]) && key(&a, &ids[1]) != key(&a, &ids[2]) && key(&b, &ids[2]) == key(&c, &ids[1]));
        assert!(c.room.as_ref().unwrap().links[&ids[0]].their_camera && !c.room.as_ref().unwrap().links[&ids[1]].their_camera);
        b.room_camera(true, false);
        d.end_room();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert!(c.room.as_ref().unwrap().links[&ids[1]].their_camera && d.room.is_none() && d.room_in(&gid).unwrap().who.len() == 3);

        // The fourth comes in later. Whoever shows a screen says so, also to who has to connect again.
        e.end_room();
        d.start_room(&gid, false).unwrap();
        meet(&mut r, &mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert!([&a, &b, &c, &d].iter().all(|x| live(x).len() == 3) && e.room.is_none());
        let shows = |x: &Core, who: &str| { let l = &x.room.as_ref().unwrap().links[who]; (l.their_camera, l.their_screen) };
        a.room_camera(true, true);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert!([&b, &c, &d].iter().all(|x| shows(x, &ids[0]) == (true, true)) && shows(&a, &ids[1]) == (true, false));

        // A connection that breaks is made again, once by one of the two.
        let (l, n) = (a.room.as_ref().unwrap().links[&ids[1]].id.clone(), b.room.as_ref().unwrap().links[&ids[0]].id.clone());
        a.room_failed(&l);
        b.room_failed(&n);
        meet(&mut r, &mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert!(live(&a).len() == 3 && live(&b).len() == 3 && a.room.as_ref().unwrap().links[&ids[1]].id != l);
        assert_eq!(shows(&b, &ids[0]), (true, true));

        // Whoever goes is gone everywhere, and so is who is taken out of the group.
        b.end_room();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert!(live(&a) == [ids[2].clone(), ids[3].clone()] || live(&a) == [ids[3].clone(), ids[2].clone()]);
        assert!(!e.room_in(&gid).unwrap().who.contains_key(&ids[1]));
        a.remove_member(&gid, &ids[2]).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        for x in [&mut a, &mut b, &mut c, &mut d, &mut e] {
            x.sweep();
        }
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert!(c.room.is_none() && live(&a) == [ids[3].clone()] && live(&d) == [ids[0].clone()]);
        d.end_room();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        // Nobody else comes: the microphone doesn't stay on.
        a.room_ages(50);
        a.sweep();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d, &mut e]);
        assert!(a.room.is_none() && [&a, &b, &d, &e].iter().all(|x| x.room_in(&gid).is_none()));
        let last = |x: &Core| x.chats[&gid].msgs.last().map(|m| m.body.clone());
        assert!(matches!(last(&a), Some(MsgBody::System(t)) if t.starts_with("Call: ")));

        // Two begin at the same time: one call is left, and it rings once for the third.
        a.start_room(&gid, false).unwrap();
        b.start_room(&gid, false).unwrap();
        meet(&mut r, &mut [&mut a, &mut b, &mut d]);
        assert!(live(&a) == [ids[1].clone()] && live(&b) == [ids[0].clone()] && ringing(&d));
        assert!(a.room.as_ref().unwrap().id == b.room.as_ref().unwrap().id && d.room.as_ref().unwrap().id == a.room.as_ref().unwrap().id);
        // It goes on for those who come back to it after a restart.
        assert_eq!(Core::load(&d.to_disk()).unwrap().room_in(&gid).unwrap().who.len(), 2);
        a.end_room();
        b.end_room();
        r.pump(&mut [&mut a, &mut b, &mut d]);
        assert!(d.room.is_none() && matches!(last(&d), Some(MsgBody::System(t)) if t == "Missed call"));
    }

    #[test]
    fn eight_can_talk_and_the_ninth_is_told_that_it_is_full() {
        let mut r = Relay::default();
        let mut all: Vec<Core> = (0..=MOST_IN_CALL).map(|i| person(&format!("p{i}"))).collect();
        online(&mut r, &mut all.iter_mut().collect::<Vec<_>>());
        let ids: Vec<String> = all.iter().map(acct).collect();
        for id in &ids[1..] {
            all[0].add_contact(id, "x").unwrap();
        }
        let gid = all[0].create_group("g".into(), ids[1..].to_vec());
        r.pump(&mut all.iter_mut().collect::<Vec<_>>());
        all.iter_mut().skip(1).for_each(|x| x.accept_chat(&gid));
        all[0].start_room(&gid, false).unwrap();
        // Two by two, at the same moment; then the last one alone.
        for i in 1..MOST_IN_CALL {
            all[i].start_room(&gid, false).unwrap();
            if i % 2 == 0 || i == MOST_IN_CALL - 1 {
                meet(&mut r, &mut all.iter_mut().collect::<Vec<_>>());
            }
        }
        let live = |x: &Core| x.room.iter().flat_map(|r| r.links.values()).filter(|l| l.step == room::LinkStep::Live).count();
        assert_eq!(all.iter().map(live).collect::<Vec<_>>(), [7, 7, 7, 7, 7, 7, 7, 7, 0]);
        let mut keys: Vec<String> = all.iter().filter_map(|x| x.room.as_ref()).flat_map(|r| r.links.values().map(|l| l.key.clone())).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), 8 * 7 / 2, "a key for every two");
        // It doesn't ring on, and there is no way in. Not even for an app that doesn't care.
        assert!(all[8].room.is_none() && all[8].start_room(&gid, false).is_err());
        let id = all[0].room.as_ref().unwrap().id.clone();
        all[8].enter(&gid, id, false);
        meet(&mut r, &mut all.iter_mut().collect::<Vec<_>>());
        assert!(all[8].room.is_none() && all[8].notice.as_deref() == Some("The call is full") && live(&all[0]) == 7);
        // A place gets free.
        all[3].end_room();
        r.pump(&mut all.iter_mut().collect::<Vec<_>>());
        all[8].start_room(&gid, false).unwrap();
        meet(&mut r, &mut all.iter_mut().collect::<Vec<_>>());
        assert!(live(&all[8]) == 7 && live(&all[0]) == 7);
    }

    #[test]
    fn everyone_together_gets_what_one_connection_can_send() {
        for screen in [false, true] {
            for n in 0..MOST_IN_CALL {
                let ((bits, side, rate), next) = (portion(n, screen), portion(n + 1, screen));
                assert!(bits as usize * n <= 4_000_000 && bits >= 250_000 && side >= 320 && rate >= 8);
                assert!(next.0 <= bits && next.1 <= side);
            }
        }
    }

    #[test]
    fn archive_folders_and_messages_for_later() {
        let mut r = Relay::default();
        let (mut a, mut b) = (person("a"), person("b"));
        online(&mut r, &mut [&mut a, &mut b]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "b").unwrap();
        b.add_contact(&aid, "a").unwrap();
        a.set_archived(&bid, true);
        a.set_folder(None, " Work ", vec![bid.clone(), "unknown".into()]).unwrap();
        assert!(a.set_folder(None, " ", vec![]).is_err());
        assert_eq!((a.v2.folders[0].name.as_str(), a.v2.folders[0].chats.len()), ("Work", 1));

        assert!(a.send_later(&bid, "too late", now() - 5).is_err());
        a.send_later(&bid, "in time", now() + 60).unwrap();
        a.send_later(&bid, "tomorrow", now() + 86400).unwrap();
        a.send_due();
        assert!(texts(&a, &bid).is_empty());
        let mut a = Core::load(&a.to_disk()).unwrap();
        a.v2.later[0].at = now();
        a.send_due();
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!((texts(&b, &aid), a.v2.later.len()), (vec!["in time".to_string()], 1));
        assert!(a.chats[&bid].archived, "my own message leaves it there");
        a.set_muted(&bid, true);
        b.send_text(&aid, "x".into());
        r.pump(&mut [&mut a, &mut b]);
        assert!(a.chats[&bid].archived);
        a.set_muted(&bid, false);
        b.send_text(&aid, "y".into());
        r.pump(&mut [&mut a, &mut b]);
        assert!(!a.chats[&bid].archived);
        a.delete_chat(&bid);
        assert!(a.v2.later.is_empty() && a.v2.folders[0].chats.is_empty());
        a.delete_folder(0);
        a.delete_folder(0);
    }

    #[test]
    fn message_to_someone_not_online_yet_arrives_later() {
        let mut r = Relay::default();
        let (mut a, mut b) = (Core::new_account(String::new(), "a".into()), Core::new_account(String::new(), "b".into()));
        let (aid, bid) = (acct(&a), acct(&b));
        online(&mut r, &mut [&mut a]);
        a.add_contact(&bid, "bob").unwrap();
        a.send_text(&bid, "are you there".into());
        r.pump(&mut [&mut a]);
        assert!(a.notice.take().is_some());
        online(&mut r, &mut [&mut b]);
        a.retry();
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!(texts(&b, &aid), ["are you there"]);
        assert_eq!(b.chats[&aid].unread, 1);
        assert!(b.incoming.contains(&aid) && a.incoming.is_empty());
    }

    #[test]
    fn link_sync_and_revoke() {
        let mut r = Relay::default();
        let mut a = Core::new_account(String::new(), "desktop".into());
        let mut b = Core::new_account(String::new(), "bob".into());
        let mut a2 = Core::new_unlinked(String::new(), "phone".into());
        online(&mut r, &mut [&mut a, &mut b, &mut a2]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "Bob").unwrap();

        // link the phone
        assert!(a2.link_code().starts_with(LINK_PREFIX));
        a.link_device(&a2.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert_eq!(a2.me.as_deref(), Some(aid.as_str()));
        assert_eq!(a2.chats[&bid].name, "Bob");
        assert_eq!(a.devices().len(), 2);

        // bob reaches both of alice's devices; what the phone sends shows up on the desktop
        b.add_contact(&aid, "Alice").unwrap();
        b.send_text(&aid, "to both".into());
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert!(a.notice.is_none() && b.notice.is_none() && a2.notice.is_none(), "{:?} {:?} {:?}", a.notice, b.notice, a2.notice);
        assert_eq!(texts(&a, &bid), ["to both"]);
        assert_eq!(texts(&a2, &bid), ["to both"]);
        a2.send_text(&bid, "from phone".into());
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert_eq!(texts(&b, &aid), ["to both", "from phone"]);
        assert!(a.chats[&bid].msgs.last().unwrap().mine);
        assert_eq!(texts(&a, &bid), ["to both", "from phone"]);

        // a forged provisioning or a non-primary can't add devices
        assert!(a2.link_device("ghosting-link:x:y").is_err());
        // names reach my own devices, not the public list
        assert_eq!(a2.devices().iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["desktop", "phone"]);
        assert!(!r.lists[&aid].contains("phone"));

        // revoke the phone: it learns, and bob stops encrypting to it
        let phone = a2.device.clone();
        a.revoke_device(&phone).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        b.lists.values_mut().for_each(|k| k.fetched = 0); // bob's cache expires
        b.send_text(&aid, "after revoke".into());
        a2.out.clear();
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert_eq!(texts(&a, &bid).last().unwrap(), "after revoke");
        assert_ne!(texts(&a2, &bid).last().unwrap(), "after revoke");
        assert!(!b.sessions.contains_key(&phone));
    }

    #[test]
    fn linking_brings_profiles_and_keeps_requests_waiting() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c, mut a2) = (person("a"), person("b"), person("c"), Core::new_unlinked(String::new(), "a2".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut c, &mut a2]);
        let (aid, bid, cid) = (acct(&a), acct(&b), acct(&c));
        a.add_contact(&bid, &short_id(&bid)).unwrap();
        for (x, name) in [(&mut b, "Bob"), (&mut c, "Stranger")] {
            x.add_contact(&aid, "a").unwrap();
            x.set_profile(name, Some(JPEG)).unwrap();
            x.send_text(&aid, "hi".into());
        }
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(a.chats[&bid].accepted && !a.chats[&cid].accepted);
        a.link_device(&a2.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(a2.notice.is_none(), "{:?}", a2.notice);
        assert_eq!((a2.title(&bid).as_str(), a2.photo(&bid).as_deref()), ("Bob", Some(&JPEG[..])));
        assert!(!a2.chats[&cid].accepted && a2.photo(&cid).is_some(), "a request I haven't answered still waits");

        // nobody else can say what a contact is called
        let dev = a.device.clone();
        b.post(&dev, control(Body::ContactProfile { id: cid.clone(), profile: Profile::default() }));
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert_eq!(a.title(&cid), "Stranger");
    }

    #[test]
    fn rejects_rollback_and_forged_lists() {
        let mut a = Core::new_account(String::new(), "a".into());
        let aid = acct(&a);
        let v1 = json(&a.lists[&aid].signed);
        a.publish_list(vec![a.device.clone()]);
        let v2 = a.lists[&aid].list.version;
        a.accept_list(&aid, &v1).unwrap();
        assert_eq!(a.lists[&aid].list.version, v2, "rollback ignored");
        let mut forged: SignedList = serde_json::from_str(&v1).unwrap();
        forged.list = forged.list.replace("\"version\":", "\"version\":9");
        assert!(a.accept_list(&aid, &json(&forged)).is_err());
    }

    #[test]
    fn replays_are_ignored_even_when_wrapped_again() {
        let mut r = Relay::default();
        let mut a = Core::new_account(String::new(), "a".into());
        let mut b = Core::new_account(String::new(), "b".into());
        online(&mut r, &mut [&mut a, &mut b]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "bob").unwrap();
        a.send_text(&bid, "once".into());
        let gid = a.create_group("g".into(), vec![bid.clone()]);
        a.send_text(&gid, "group once".into());
        r.pump(&mut [&mut a, &mut b]);
        let dev = b.device.clone();
        for (to, payload) in r.wire.clone().into_iter().filter(|(to, _)| *to == dev) {
            // the same bytes again, as a hostile relay could
            b.on_server(S2C::Deliver { id: 0, payload: payload.clone() });
            assert!(b.notice.is_none());
            // the same letter in a new envelope, as another member could
            let letter = envelope::open(&b.v2.seal_sk, &to, &payload).unwrap();
            let again = envelope::seal(&envelope::public(&b.v2.seal_sk).unwrap(), &to, &letter).unwrap();
            b.on_server(S2C::Deliver { id: 0, payload: again });
            assert!(b.notice.take().is_some());
        }
        assert_eq!(texts(&b, &aid), ["once"]);
        assert_eq!(texts(&b, &gid), ["group once"]);
    }

    fn person(name: &str) -> Core {
        Core::new_account(String::new(), name.into())
    }

    fn quiet(cores: &[&Core]) {
        cores.iter().for_each(|c| assert!(c.notice.is_none(), "{}: {:?}", c.device_name, c.notice));
    }

    #[test]
    fn group_members_come_and_go() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c, mut d) = (person("a"), person("b"), person("c"), person("d"));
        online(&mut r, &mut [&mut a, &mut b, &mut c, &mut d]);
        let (aid, bid, cid, did) = (acct(&a), acct(&b), acct(&c), acct(&d));
        let gid = a.create_group("g".into(), vec![bid.clone(), cid.clone()]);
        a.send_text(&gid, "one".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        c.send_text(&gid, "from c".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);

        // d joins: reads what comes next, not what was said, and can answer everyone
        a.add_members(&gid, vec![did.clone()]).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        b.send_text(&gid, "two".into());
        d.accept_chat(&gid);
        d.send_text(&gid, "from d".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        assert!(texts(&d, &gid).len() == 2 && !texts(&d, &gid).contains(&"one".into()));
        for x in [&a, &b, &c] {
            assert!(["one", "from c", "two", "from d"].iter().all(|t| texts(x, &gid).contains(&t.to_string())));
        }
        quiet(&[&a, &b, &c, &d]);

        // only the admin changes it, whatever a member's own app says
        assert!(b.remove_member(&gid, &cid).is_err() && !b.can_edit(&gid));
        b.change_group(&gid, |g| g.members.retain(|m| *m != cid));
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        assert_eq!(a.chats[&gid].group.as_ref().unwrap().len(), 4);
        assert!(a.notice.take().is_some() && c.notice.take().is_some());
        a.change_group(&gid, |_| {});
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);

        // c is removed: can neither read nor write any more
        a.rename(&gid, "team");
        a.remove_member(&gid, &cid).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        assert!(c.chats[&gid].left && c.chats[&gid].name == "team");
        [&mut a, &mut b, &mut c, &mut d].into_iter().for_each(|x| x.notice = None);
        for (x, t) in [(&mut a, "three"), (&mut b, "four"), (&mut d, "five")] {
            x.send_text(&gid, t.into());
        }
        c.chats.get_mut(&gid).unwrap().left = false; // a modified app tries anyway
        c.send_text(&gid, "still here".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        for x in [&a, &b, &d] {
            assert!(["three", "four", "five"].iter().all(|t| texts(x, &gid).contains(&t.to_string())));
            assert!(!texts(x, &gid).contains(&"still here".into()));
        }
        assert!(!["three", "four", "five"].iter().any(|t| texts(&c, &gid).contains(&t.to_string())));

        // d leaves and deletes it; a late message doesn't bring it back
        [&mut a, &mut b, &mut c, &mut d].into_iter().for_each(|x| x.notice = None);
        a.send_text(&gid, "crossing".into());
        d.delete_chat(&gid);
        r.pump(&mut [&mut a, &mut b, &mut d]);
        assert!(!d.chats.contains_key(&gid) && a.chats[&gid].group.as_ref().unwrap().len() == 2);
        // the admin leaves: b takes over
        a.leave_group(&gid);
        r.pump(&mut [&mut a, &mut b, &mut d]);
        assert!(a.chats[&gid].left && b.can_edit(&gid));
        assert_eq!(b.chats[&gid].group.as_ref().unwrap(), &[bid.clone()]);
        // and can be invited back
        b.add_members(&gid, vec![aid.clone(), did]).unwrap();
        b.send_text(&gid, "again".into());
        r.pump(&mut [&mut a, &mut b, &mut d]);
        for x in [&a, &d] {
            assert!(!x.chats[&gid].left && texts(x, &gid).last().unwrap() == "again");
        }
    }

    #[test]
    fn a_group_cannot_pose_as_someones_chat() {
        let mut b = person("b");
        let (bid, eve) = (acct(&b), acct(&person("eve")));
        let info = |id: &str, admin: &str| GroupInfo { admins: BTreeSet::new(), owner_rev: 0, id: id.into(), name: "x".into(), members: vec![bid.clone(), eve.clone()], admin: admin.into(), rev: 1 };
        assert!(b.apply_group(&eve, "", info(&acct(&person("alice")), &eve)).is_err());
        assert!(b.apply_group(&eve, "", info(&b64([1; 16]), &bid)).is_err());
        assert!(b.chats.is_empty());
        b.apply_group(&eve, "", info(&b64([1; 16]), &eve)).unwrap();
        assert!(!b.chats.values().next().unwrap().accepted, "a stranger's group waits for a yes");
    }

    #[test]
    fn numbers_and_ids_from_the_other_side_are_not_trusted() {
        let mut r = Relay::default();
        let (mut a, mut b) = (person("a"), person("b"));
        online(&mut r, &mut [&mut a, &mut b]);
        let (aid, adev) = (acct(&a), a.device.clone());
        for (id, text) in [("same", "one"), ("same", "two"), ("", "three"), ("", "four")] {
            let inner = Inner { id: id.into(), ts: u64::MAX, ttl: Some(u64::MAX), group: None, to: Some(acct(&b)), reply: None, mentions: vec![], body: Body::Text(text.into()) };
            b.accept(&aid, &adev, inner, None).unwrap();
        }
        let c = &b.chats[&aid];
        let ids: HashSet<_> = c.msgs.iter().map(|m| &m.id).collect();
        assert_eq!((ids.len(), c.msgs.iter().filter(|m| matches!(m.body, MsgBody::Text(_))).count()), (c.msgs.len(), 3));
        assert!(c.msgs.iter().all(|m| m.ts <= now() && m.expires.is_none_or(|e| e <= now() + MAX_TTL)));
    }

    #[test]
    fn a_member_cannot_pass_as_the_author_of_what_others_say() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c) = (person("a"), person("b"), person("c"));
        online(&mut r, &mut [&mut a, &mut b, &mut c]);
        let (aid, bid, cid, adev) = (acct(&a), acct(&b), acct(&c), a.device.clone());
        let gid = b.create_group("g".into(), vec![aid.clone(), cid.clone()]);
        b.send_text(&gid, "hi".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        // Carl's key reaches Alice too. She gives it to Bob as hers, before Carl's own message gets there.
        let key = c.group_session(&gid).unwrap().session_key().to_base64();
        let info = b.group_info(&gid).unwrap();
        b.on_group_key(&aid, &adev, info, key).unwrap();
        c.send_text(&gid, "I said this".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        let m = b.chats[&gid].msgs.last().unwrap();
        assert!(m.sender == cid && matches!(&m.body, MsgBody::Text(t) if t == "I said this"));

        // A key that was replaced opens what is still on its way, and then it is gone.
        let carl = |b: &Core| b.in_groups.values().filter(|g| g.sender == cid).map(|g| g.until > 0).collect::<Vec<_>>();
        assert_eq!(carl(&b), [false]);
        c.out_groups.clear();
        c.send_text(&gid, "with a new key".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(carl(&b).iter().filter(|old| **old).count(), 1);
        b = Core::load(&b.to_disk()).unwrap();
        b.sweep();
        assert_eq!(carl(&b).len(), 2);
        b.in_groups.values_mut().filter(|g| g.until > 0).for_each(|g| g.until = 1);
        b.sweep();
        assert_eq!(carl(&b), [false]);
        c.send_text(&gid, "goes on".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(texts(&b, &gid), ["hi", "I said this", "with a new key", "goes on"]);
        assert!(b.notice.is_none(), "{:?}", b.notice);
        let _ = bid;
    }

    #[test]
    fn the_relay_cannot_link_a_new_device_to_an_account_of_its_own() {
        let mut r = Relay::default();
        let (mut a, mut eve, mut a2) = (person("a"), person("eve"), Core::new_unlinked(String::new(), "my: phone".into()));
        online(&mut r, &mut [&mut a, &mut eve, &mut a2]);
        eve.add_contact(&acct(&a), "a").unwrap();
        // It knows the device's key, but not the rest of the code on its screen.
        eve.link_device(&format!("{LINK_PREFIX}{}:x", a2.device)).unwrap();
        r.pump(&mut [&mut a, &mut eve, &mut a2]);
        assert!(a2.me.is_none() && a2.chats.is_empty() && a2.take_notice().unwrap().starts_with("This device wasn't linked"));
        let a2dev = a2.device.clone();
        a2.accept(&acct(&eve), &eve.device, Inner { id: "x".into(), ts: 0, ttl: None, group: None, to: None, reply: None, mentions: vec![], body: Body::Text("hi".into()) }, None).unwrap();
        assert!(a2.chats.is_empty(), "nobody writes to a device that is nobody's");
        a.link_device(&a2.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut eve, &mut a2]);
        assert_eq!((a2.me.clone(), a.v2.names[&a2dev].as_str()), (Some(acct(&a)), "my: phone"));
    }

    #[test]
    fn nobody_can_fill_this_device_or_replace_its_files() {
        let mut r = Relay::default();
        let (mut a, mut b) = (person("a"), person("b"));
        online(&mut r, &mut [&mut a, &mut b]);
        let (aid, bid, adev) = (acct(&a), acct(&b), a.device.clone());
        a.add_contact(&bid, "b").unwrap();
        b.add_contact(&aid, "a").unwrap();
        r.pump(&mut [&mut a, &mut b]);
        // Group messages without a key, from someone I know and from nobody.
        let junk = |n: usize| json(&Payload { kind: Kind::Group { session: "x".into() }, body: "A".repeat(n) });
        b.on_payload(&adev, &junk(10)).unwrap();
        for _ in 0..20 {
            b.on_payload("nobody", &junk(900 << 10)).unwrap();
        }
        assert!(b.stash.iter().map(|s| s.1.len()).sum::<usize>() <= MAX_WAITING && b.stash[0].0 == adev);
        assert!(b.on_payload("nobody", &junk(MAX_WAITING)).is_err());
        for _ in 0..500 {
            b.keep_early(&aid, &adev, Body::Text("x".repeat(60 << 10)));
        }
        b.keep_early(&aid, &adev, Body::Text("x".repeat(70 << 10)));
        assert!(b.v2.early.iter().map(|s| s.2.len()).sum::<usize>() <= MAX_WAITING);

        let say = |id: &str, body: Body| Inner { id: id.into(), ts: now(), ttl: None, group: None, to: None, reply: Some("r".repeat(100)), mentions: vec![], body };
        assert!(b.accept(&aid, &adev, say("1", Body::Text("x".repeat(100 << 10))), None).is_err());
        assert!(b.accept(&aid, &adev, say(&"1".repeat(100), Body::Text("x".into())), None).is_err());
        b.accept(&aid, &adev, say("1", Body::Text("x".into())), None).unwrap();
        assert!(b.chats[&aid].msgs[0].reply.is_none());

        // A file under the name of one that is here already would take its place.
        b.set_wallpaper(Some(b"mine"));
        let file = |id: &str| Body::File { name: "..\\..\\a/ph\u{202e}gpj.exe".into(), id: id.into(), key: b64([0; 32]), size: 1, more: vec![], once: false, twice: false };
        assert!(b.accept(&aid, &adev, say("2", file(&b.v2.wallpaper.clone().unwrap().id)), None).is_err());
        b.accept(&aid, &adev, say("2", file(&"ab".repeat(32))), None).unwrap();
        assert!(b.accept(&aid, &adev, say("3", file(&"ab".repeat(32))), None).is_err());
        assert!(matches!(&b.chats[&aid].msgs.last().unwrap().body, MsgBody::File { name, .. } if name == ".._.._a_phgpj.exe"));
        for (given, shown) in [("", "file"), ("...", "file"), (&"ก".repeat(500), &"ก".repeat(200)), ("a.pdf", "a.pdf")] {
            assert_eq!(file_name(given), shown);
        }

        // A list with more devices than anybody has would make every message to them cost that much more.
        let key = Ed25519SecretKey::new();
        let account = key.public_key().to_base64();
        let list = |n: usize| {
            let devices = (0..n).map(|_| Device { id: acct(&person("x")), name: String::new() }).collect();
            let list = json(&DeviceList { account: account.clone(), version: 1, devices });
            json(&SignedList { sig: key.sign(list_message(&list).as_bytes()).to_base64(), list })
        };
        assert!(b.accept_list(&account, &list(MAX_DEVICES + 1)).is_err() && !b.lists.contains_key(&account));
        b.accept_list(&account, &list(MAX_DEVICES)).unwrap();
    }

    /// Small repeatable random numbers, so a failure can be run again. `FUZZ` = how many rounds.
    struct Dice(u64);

    impl Dice {
        fn up_to(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n.max(1) as u64) as usize
        }

        fn of<T: Clone>(&mut self, v: &[T]) -> T {
            v[self.up_to(v.len())].clone()
        }
    }

    fn rounds(n: u64) -> u64 {
        std::env::var("FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(n)
    }

    #[test]
    fn broken_envelopes_and_answers_change_nothing() {
        let mut r = Relay::default();
        let (mut a, mut b) = (person("a"), person("b"));
        online(&mut r, &mut [&mut a, &mut b]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "bob").unwrap();
        a.send_text(&bid, "real".into());
        r.pump(&mut [&mut a, &mut b]);
        let wire: Vec<String> = r.wire.iter().filter(|w| w.0 == b.device).map(|w| w.1.clone()).collect();
        let list = r.lists[&aid].clone();
        let mut d = Dice(0x9E37_79B9_7F4A_7C15);
        for _ in 0..rounds(400) {
            let mut bytes = if d.up_to(4) == 0 { list.clone() } else { d.of(&wire) }.into_bytes();
            for _ in 0..=d.up_to(4) {
                let at = d.up_to(bytes.len());
                match d.up_to(3) {
                    0 => bytes[at] = d.up_to(128) as u8,
                    1 => bytes.truncate(at.max(1)),
                    _ => bytes.extend_from_within(at..),
                }
            }
            let Ok(text) = String::from_utf8(bytes) else { continue };
            b.on_server(S2C::Deliver { id: 1, payload: text.clone() });
            b.on_devices(d.of(&[aid.clone(), bid.clone(), text.clone()]), Some(text.clone()));
            let _ = SealedJunk(&text).try_everywhere();
        }
        assert_eq!(texts(&b, &aid), ["real"]);
        a.send_text(&bid, "still works".into());
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!(texts(&b, &aid), ["real", "still works"]);
    }

    /// The other places that take text or bytes from outside.
    struct SealedJunk<'a>(&'a str);

    impl SealedJunk<'_> {
        fn try_everywhere(&self) -> usize {
            let bytes = self.0.as_bytes();
            let magics: [&[u8]; 14] = [
                b"\xFF\xD8\xFF", b"\x89PNG\r\n\x1a\n", b"GIF89a", b"RIFF\x40\0\0\0WEBP", b"RIFF\x40\0\0\0WAVE", b"\0\0\0\x18ftypheic", b"\0\0\0\x18ftypisom",
                b"\x1A\x45\xDF\xA3", b"OggS\0\x02", b"fLaC", b"%PDF-1.7\n", b"PK\x03\x04", b"ID3\x04\0\0", b"",
            ];
            let n = magics.iter().filter(|m| crate::clean::clean("x.bin", &[m, bytes].concat()).is_some()).count();
            let disk = Core::load(bytes).is_ok() || Core::from_backup(bytes, [0; 32], String::new()).is_some();
            assert!(!disk);
            n
        }
    }

    /// A contact who really is one, but sends every kind of nonsense inside properly encrypted messages.
    #[test]
    fn a_hostile_contact_cannot_crash_or_take_over() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c) = (person("a"), person("b"), person("c"));
        online(&mut r, &mut [&mut a, &mut b, &mut c]);
        let (aid, bid, cid, adev) = (acct(&a), acct(&b), acct(&c), a.device.clone());
        b.add_contact(&aid, "al").unwrap();
        b.add_contact(&cid, "carl").unwrap();
        b.send_text(&cid, "private to c".into());
        let gid = b.create_group("mine".into(), vec![aid.clone(), cid.clone()]);
        b.send_text(&gid, "hello group".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        let ids: Vec<String> = b.chats.values().flat_map(|c| c.msgs.iter().map(|m| m.id.clone())).collect();
        let long = "\u{202E}ก\0\n".repeat(20_000);
        let blob = "ab".repeat(32);
        let mut words: Vec<String> = [aid.as_str(), &bid, &cid, &gid, &adev, "", "👍", "/../../x", "a", &long, &blob, "AAAAAAAAAAAAAAAAAAAAAA=="].map(String::from).to_vec();
        words.extend(ids);
        let mut d = Dice(0xD1B5_4A32_D192_ED03);
        for _ in 0..rounds(1500) {
            match d.up_to(20) {
                0 => b.take_room(true),
                1 => b.end_room(),
                2 => drop(b.start_room(&gid, false)),
                _ => {}
            }
            let n = d.of(&[0u64, 1, now(), u64::MAX, i64::MAX as u64]);
            let mut w = || d.of(&words);
            let group = serde_json::json!({ "id": w(), "name": w(), "members": [w(), w(), w()], "admin": w(), "rev": n, "session_key": w() });
            let bodies = [
                serde_json::json!({ "Text": w() }),
                serde_json::json!({ "File": { "name": w(), "id": w(), "key": w(), "size": n } }),
                serde_json::json!({ "GroupKey": group }),
                serde_json::json!({ "Group": group }),
                serde_json::json!({ "Leave": { "group": w() } }),
                serde_json::json!({ "React": { "id": w(), "emoji": w() } }),
                serde_json::json!({ "Delete": { "id": w() } }),
                serde_json::json!({ "Profile": { "name": w(), "photo": w() } }),
                serde_json::json!({ "Provision": { "contacts": [], "groups": [group] } }),
                serde_json::json!({ "Receipt": { "ids": [w(), w()] } }),
                serde_json::json!({ "DeviceNames": { (w()): w() } }),
                serde_json::json!({ "Desk": { "seal": w(), "sign": w(), "door": w() } }),
                serde_json::json!({ "Room": { "group": gid, "id": w(), "part": { "Here": { "seat": w(), "video": true, "camera": true, "live": n == 1 } } } }),
                serde_json::json!({ "Room": { "group": w(), "id": w(), "part": { "Left": { "seat": w(), "others": [w(), w()] } } } }),
                serde_json::json!({ "Room": { "group": gid, "id": w(), "part": { "Offer": { "link": w(), "seat": w(), "to": w(), "sdp": w(), "key": w(), "camera": true } } } }),
                serde_json::json!({ "Room": { "group": gid, "id": w(), "part": { "Answer": { "link": w(), "sdp": w(), "camera": true } } } }),
            ];
            let (id, to, reply, g) = (w(), w(), w(), w());
            let body = d.of(&bodies);
            let inner = serde_json::json!({ "id": id, "ts": n, "ttl": n, "group": g, "to": to, "reply": reply, "body": body });
            let Ok(mut inner) = serde_json::from_value::<Inner>(inner) else { continue };
            // In a group its session says which one; otherwise there is none.
            let group = inner.group.take().filter(|g| d.up_to(3) == 0 && b.chats.get(g).is_some_and(|c| c.group.is_some()));
            let _ = b.accept(&aid, &adev, inner, group);
            b.sweep();
        }
        // What only I or Carl may change is as it was.
        assert_eq!((b.me.as_ref(), b.title(&cid).as_str()), (Some(&bid), "carl"));
        assert!(b.chats[&cid].group.is_none() && matches!(&b.chats[&cid].msgs[0].body, MsgBody::Text(t) if t == "private to c"));
        let g = &b.chats[&gid];
        assert!(g.admin == bid && g.name == "mine" && g.group.as_ref().unwrap().contains(&cid));
        assert!(matches!(&g.msgs.iter().find(|m| m.sender == bid && !matches!(m.body, MsgBody::System(_))).unwrap().body, MsgBody::Text(t) if t == "hello group"));
        // Everything the screens ask for, and a save and load.
        b.search("a");
        for id in b.chats.keys() {
            let c = &b.chats[id];
            let unique: HashSet<_> = c.msgs.iter().map(|m| &m.id).collect();
            assert_eq!(unique.len(), c.msgs.len(), "one id, one message");
            assert!(c.msgs.iter().all(|m| m.ts <= now()));
            (b.title(id), b.photo(id), b.photo_tag(id));
        }
        let mut b = Core::load(&b.to_disk()).unwrap();
        b.send_text(&cid, "fine".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(texts(&c, &bid).last().unwrap(), "fine");
    }

    #[test]
    fn edits_and_read_receipts() {
        let mut r = Relay::default();
        let (mut a, mut b, mut a2) = (person("a"), person("b"), Core::new_unlinked(String::new(), "a2".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut a2]);
        a.link_device(&a2.link_code()).unwrap();
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "b").unwrap();
        a.send_text(&bid, "helo".into());
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        let msg = a.chats[&bid].msgs[0].id.clone();
        b.mark_read(&aid);
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert!(a.chats[&bid].msgs[0].state == State::Sent, "a stranger's opening it says nothing");
        b.accept_chat(&aid);
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert!(a.chats[&bid].msgs[0].state == State::Read, "read before accepting, told after");

        a.edit_message(&bid, &msg, " hello ");
        b.edit_message(&aid, &msg, "not mine");
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        for (x, chat) in [(&a, &bid), (&a2, &bid), (&b, &aid)] {
            assert!(texts(x, chat) == ["hello"] && x.chats[chat].msgs[0].edited);
        }
        // a forged edit of my message, straight from the other side
        b.post(&a.device.clone(), control(Body::Edit { id: msg.clone(), text: "forged".into(), mentions: vec![] }));
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert_eq!(texts(&a, &bid), ["hello"]);
    }

    #[test]
    fn notes_mentions_polls_and_typing() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c, mut a2) = (person("a"), person("b"), person("c"), Core::new_unlinked(String::new(), "a2".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut c, &mut a2]);
        a.link_device(&a2.link_code()).unwrap();
        let (aid, bid, cid) = (acct(&a), acct(&b), acct(&c));

        // to myself: on my devices, nowhere else
        let notes = a.open_notes();
        a.send_text(&notes, "milk".into());
        a.send_file(&notes, "list.txt".into(), b"eggs");
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(texts(&a2, &aid) == ["milk"] && file(&a2, &aid, 1) == b"eggs" && a2.incoming.is_empty() && a2.chats[&aid].unread == 0);
        assert!(a.chats[&aid].msgs.iter().all(|m| m.state == State::Sent) && b.chats.is_empty());

        // everyone reads a mention with the name they know
        a.add_contact(&bid, "Bob").unwrap();
        a.add_contact(&cid, "Bobby Lee").unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        a.set_typing(&bid);
        assert!(a.v2.outbox.is_empty(), "nobody heard from b yet");
        let gid = a.create_group("g".into(), vec![bid.clone(), cid.clone()]);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        b.set_profile("Robert", None).unwrap();
        b.set_muted(&gid, true);
        b.incoming.clear();
        c.incoming.clear();
        a.send_text(&gid, "x@y @Bobไปไหม @Bobby Lee @Bobcat\u{FFFC}".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        let shown = |x: &Core| {
            let m = x.chats[&gid].msgs.last().unwrap();
            let MsgBody::Text(t) = &m.body else { panic!() };
            assert!(!t.contains("Bobby"), "my names for people stay with me");
            let (t, marks) = x.text_of(t, &m.mentions);
            (t.clone(), marks.iter().map(|(r, me)| (t[r.clone()].to_string(), *me)).collect::<Vec<_>>())
        };
        assert_eq!(shown(&a), ("x@y @Bobไปไหม @Bobby Lee @Bobcat".into(), vec![("@Bob".into(), false), ("@Bobby Lee".into(), false)]));
        assert_eq!(shown(&b).1[0], ("@Robert".into(), true));
        assert!(b.chats[&gid].mentioned && b.incoming.contains(&gid), "a mention gets through a muted group");
        b.mark_read(&gid);
        assert!(!b.chats[&gid].mentioned);
        assert_eq!(b.search("robertไป").len(), 1);

        // polls
        assert!(a.send_poll(&gid, "Lunch?", vec!["Rice".into(), " ".into()], false).is_err());
        a.send_poll(&gid, "Lunch?", vec!["Rice".into(), "Noodles".into(), "".into()], false).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut a2]); // c is away
        let id = a.chats[&gid].msgs.last().unwrap().id.clone();
        b.vote(&gid, &id, &[1]);
        c.vote(&gid, &id, &[0]);
        let votes = |x: &Core| x.chats[&gid].msgs.iter().find_map(|m| if let MsgBody::Poll(p) = &m.body { Some(p.clone()) } else { None }).unwrap();
        for bad in [vec![0, 1], vec![9]] {
            b.change(&gid, Body::Vote { id: id.clone(), choices: bad.into_iter().collect() });
        }
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        for x in [&a, &b, &a2] {
            assert_eq!(votes(x).votes[&bid], [1].into());
        }
        // a vote that overtakes its poll is counted when the poll comes
        let poll = Body::Poll { question: "Late".into(), options: vec!["x".into(), "y".into()], multi: true };
        let inner = |id: &str, body| Inner { id: id.into(), ts: now(), ttl: None, group: Some(gid.clone()), to: None, reply: None, mentions: vec![], body };
        let dev = b.device.clone();
        c.accept(&bid, &dev, inner("", Body::Vote { id: "p".into(), choices: [0, 1].into() }), Some(gid.clone())).unwrap();
        c.accept(&aid, &dev, inner("p", poll), Some(gid.clone())).unwrap();
        assert!(votes_of(&c, &gid, "p").votes[&bid].len() == 2 && c.v2.early_votes.iter().all(|v| v.2 != "p"));
        b.close_poll(&gid, &id); // not theirs
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(!votes(&a).closed);
        a.close_poll(&gid, &id);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        b.vote(&gid, &id, &[0]);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!([&a, &b, &a2].iter().all(|x| votes(x).closed && votes(x).votes[&bid] == [1].into()));

        // typing: only to someone who was just here
        b.add_contact(&aid, "").unwrap();
        b.send_text(&aid, "hi".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        a.typed.clear();
        a.set_typing(&bid);
        a.set_typing(&bid);
        assert!(a.v2.outbox.len() == 1 && matches!(a.v2.outbox[0].item, Item::Send { live: true, .. }));
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert_eq!(b.typing(&aid), [aid.clone()]);
        a.send_text(&bid, "done".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(b.typing(&aid).is_empty(), "the message is what they were writing");
        a.set_typing(&bid);
        a.v2.outbox[0].at -= 60;
        a.sweep();
        assert!(a.v2.outbox.is_empty(), "stale typing isn't sent");
        quiet(&[&a, &b, &a2]);
    }

    fn votes_of(x: &Core, chat: &str, id: &str) -> Poll {
        let Some(MsgBody::Poll(p)) = x.chats[chat].msgs.iter().find(|m| m.id == id).map(|m| &m.body) else { panic!("no poll") };
        p.clone()
    }

    #[test]
    fn a_photo_seen_once_and_a_timer_for_new_chats() {
        let mut r = Relay::default();
        let (mut a, mut b, mut b2) = (person("a"), person("b"), Core::new_unlinked(String::new(), "b2".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut b2]);
        b.link_device(&b2.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.v2.default_ttl = Some(3600);
        a.add_contact(&bid, "b").unwrap();
        let (name, pieces) = prepare("x.jpg".into(), JPEG).unwrap();
        let (parts, cts): (Vec<_>, Vec<_>) = pieces.into_iter().unzip();
        a.files.insert(parts[0].id.clone(), cts[0].clone());
        a.send_parts(&bid, name, parts, 1);
        let blob = a.chats[&bid].msgs[0].body.parts()[0].id.clone();
        assert!(a.file_ids().contains(&blob), "until it is uploaded");
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        assert!(!a.file_ids().contains(&blob));
        assert_eq!(b.chats[&aid].ttl, Some(3600));
        b.accept_chat(&aid);
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        let id = b.chats[&aid].msgs.iter().find(|m| m.body.is_once()).unwrap().id.clone();
        assert!(b.search("photo").is_empty() && b2.chats[&aid].msgs.iter().any(|m| m.body.is_once()));
        a.opened(&bid, &id); // the sender can't
        assert!(a.chats[&bid].msgs[0].body.is_once());
        b.opened(&aid, &id);
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        for (x, chat) in [(&a, &bid), (&b, &aid), (&b2, &aid)] {
            assert!(x.chats[chat].msgs.iter().any(|m| m.id == id && matches!(m.body, MsgBody::Opened)));
        }
        assert!(b.file_ids().is_empty() && b2.file_ids().is_empty());

        // Twice: the first look leaves one, on every device and for the sender; the second takes it away.
        let (name, pieces) = prepare("x.jpg".into(), JPEG).unwrap();
        let (parts, cts): (Vec<_>, Vec<_>) = pieces.into_iter().unzip();
        a.files.insert(parts[0].id.clone(), cts[0].clone());
        a.send_parts(&bid, name, parts, 2);
        b2.accept_chat(&aid); // or it wouldn't tell the sender
        r.pump(&mut [&mut a, &mut b, &mut b2]);
        let id = a.chats[&bid].msgs.last().unwrap().id.clone();
        for left in [(2, false), (1, true), (0, false)] {
            for (x, chat) in [(&a, &bid), (&b, &aid), (&b2, &aid)] {
                assert_eq!(x.chats[chat].msgs.iter().find(|m| m.id == id).unwrap().body.looks(), left);
            }
            assert_eq!(b.file_ids().is_empty(), left.0 == 0);
            (if left.0 == 2 { &mut b } else { &mut b2 }).opened(&aid, &id);
            r.pump(&mut [&mut a, &mut b, &mut b2]);
        }
    }

    #[test]
    fn several_admins_and_the_owner_has_the_last_word() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c, mut d) = (person("a"), person("b"), person("c"), person("d"));
        online(&mut r, &mut [&mut a, &mut b, &mut c, &mut d]);
        let (aid, bid, cid, did) = (acct(&a), acct(&b), acct(&c), acct(&d));
        let gid = a.create_group("g".into(), vec![bid.clone(), cid.clone()]);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        assert!(b.add_members(&gid, vec![did.clone()]).is_err() && b.set_admin(&gid, &cid, true).is_err());
        a.set_admin(&gid, &bid, true).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        assert!(b.can_edit(&gid) && !b.is_owner(&gid) && b.set_admin(&gid, &cid, true).is_err() && b.remove_member(&gid, &aid).is_err());
        // an admin lets someone in, who then hears everyone
        b.add_members(&gid, vec![did.clone()]).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        let members = |x: &Core| x.chats[&gid].group.clone().unwrap().len();
        assert_eq!([&a, &b, &c, &d].map(members), [4; 4]);
        for x in [&mut a, &mut b, &mut c] {
            x.send_text(&gid, "hi".into());
        }
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        assert_eq!(texts(&d, &gid).len(), 3);
        // forged: an admin makes themself the owner, or throws the owner out
        for f in [|g: &mut GroupInfo, me: &str| g.admin = me.into(), |g: &mut GroupInfo, _: &str| { let o = g.admin.clone(); g.members.retain(|m| *m != o) }] {
            let mut g = b.group_info(&gid).unwrap();
            f(&mut g, &bid);
            g.rev += 5;
            let to = c.device.clone();
            b.post(&to, control(Body::Group(g)));
        }
        let mut g = b.group_info(&gid).unwrap();
        g.rev = u64::MAX;
        let to = c.device.clone();
        b.post(&to, control(Body::Group(g)));
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        assert!(c.chats[&gid].admin == aid && members(&c) == 4 && c.chats[&gid].rev < u64::MAX);
        // the owner removes b, who at the same moment throws c out: whoever hears b first ends up the same
        c.notice = None;
        a.remove_member(&gid, &bid).unwrap();
        b.change_group(&gid, |g| g.members.retain(|m| *m != cid));
        r.pump(&mut [&mut b, &mut d, &mut c]);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        for x in [&a, &c, &d] {
            let mut m = x.chats[&gid].group.clone().unwrap();
            m.sort();
            let mut want = [aid.clone(), cid.clone(), did.clone()];
            want.sort();
            assert_eq!(m, want);
            assert!(!x.chats[&gid].left);
        }
        assert!(b.chats[&gid].left);
        // the owner leaves: an admin comes before whoever is first
        a.set_admin(&gid, &did, true).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        a.leave_group(&gid);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        assert!(d.is_owner(&gid) && c.chats[&gid].admin == did && c.chats[&gid].admins.is_empty());
        d.rename(&gid, "ours");
        r.pump(&mut [&mut a, &mut b, &mut c, &mut d]);
        assert_eq!(c.chats[&gid].name, "ours");
    }

    #[test]
    fn an_invite_link_lets_people_in_until_it_is_changed() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c, mut a2) = (person("a"), person("b"), person("c"), Core::new_unlinked(String::new(), "a2".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut c, &mut a2]);
        a.link_device(&a2.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        let (bid, cid) = (acct(&b), acct(&c));
        let gid = a.create_group("trip: north".into(), vec![]);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(a.invite(&gid).is_none());
        a.set_invite(&gid, true).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        let link = a.invite(&gid).unwrap();
        assert_eq!((Core::invite_name(&link).as_deref(), a2.invite(&gid).as_ref()), (Some("trip: north"), Some(&link)));
        a.set_profile("Ann", None).unwrap();
        b.set_profile("Ben", None).unwrap();
        assert_eq!(b.join(&link).unwrap(), gid);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        // Both sides know each other's names at once.
        assert_eq!((a.title(&bid), b.title(&acct(&a))), ("Ben".into(), "Ann".into()));
        assert!(a.chats[&gid].msgs.iter().any(|m| matches!(&m.body, MsgBody::System(t) if t == "Joined the group: Ben")));
        assert!(b.chats[&gid].accepted && a.chats[&gid].group.as_ref().unwrap().contains(&bid));
        b.send_text(&gid, "I'm in".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(texts(&a, &gid) == ["I'm in"] && texts(&a2, &gid) == ["I'm in"]);
        // left and back again
        b.leave_group(&gid);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        b.join(&link).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(!b.chats[&gid].left && a.chats[&gid].group.as_ref().unwrap().contains(&bid));
        // removed: not with the link
        a.remove_member(&gid, &bid).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        b.join(&link).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(b.chats[&gid].left);
        // a new link: the old one is dead
        a.set_invite(&gid, true).unwrap();
        c.join(&link).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(!c.chats.contains_key(&gid));
        c.join(&a.invite(&gid).unwrap()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(c.chats.contains_key(&gid) && a.chats[&gid].group.as_ref().unwrap().contains(&cid));
        for bad in ["", "ghosting-join:x", "ghosting-join:a:b:c:d"] {
            assert!(c.join(bad).is_err());
        }
    }

    #[test]
    fn a_message_waits_for_its_file_and_others_dont() {
        let (mut a, other) = (person("a"), |to: &str, msg: Option<&str>| Item::Send { to: to.into(), payload: String::new(), msg: msg.map(Into::into), quiet: false, live: false, call: false });
        a.v2.outbox.clear();
        a.enqueue(Item::Upload { id: "f1".into(), msg: "m".into() });
        a.enqueue(Item::Upload { id: "f2".into(), msg: "m".into() });
        a.enqueue(other("x", Some("m")));
        a.enqueue(other("x", None));
        a.enqueue(other("y", None));
        let mut order = vec![];
        while let Some(q) = a.next_item().cloned() {
            order.push(q.n);
            a.item_done(q.n, Outcome::Ok);
        }
        let first = *order.iter().min().unwrap();
        assert_eq!(order.iter().map(|n| n - first).collect::<Vec<_>>(), [4, 0, 1, 2, 3]);
    }

    #[test]
    fn a_blocked_person_is_not_heard_anywhere() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c, mut a2) = (person("a"), person("b"), person("c"), Core::new_unlinked(String::new(), "a2".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut c, &mut a2]);
        a.link_device(&a2.link_code()).unwrap();
        let (aid, bid, cid) = (acct(&a), acct(&b), acct(&c));
        b.add_contact(&aid, "a").unwrap();
        a.add_contact(&bid, "b").unwrap();
        b.send_text(&aid, "before".into());
        let gid = a.create_group("g".into(), vec![bid.clone(), cid.clone()]);
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        a.set_blocked(&bid, true);
        a.incoming.clear();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(a2.is_blocked(&bid), "my other devices know");

        b.set_profile("New name", None).unwrap();
        b.send_text(&aid, "spam".into());
        b.send_text(&gid, "spam".into());
        b.create_group("trap".into(), vec![aid.clone()]);
        c.send_text(&gid, "from c".into());
        a.send_text(&bid, "can't".into());
        a.set_profile("Alice", None).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        for x in [&a, &a2] {
            assert_eq!(texts(x, &gid), ["from c"]);
            assert!(x.chats.len() == 2 && x.title(&bid) != "New name");
        }
        assert!(texts(&a, &bid) == ["before"] && a.incoming.iter().eq([&gid]));
        assert!(texts(&c, &gid).contains(&"spam".to_string()), "others still see it");
        let sent = |x: &Core| x.chats[&aid].msgs.iter().rev().find(|m| m.mine).unwrap().state;
        assert!(sent(&b) == State::Sent && !b.v2.profiles.contains_key(&aid), "nothing tells them");

        a.set_blocked(&bid, false);
        a.send_text(&bid, "hi again".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert_eq!(b.title(&aid), "a");
        assert_eq!(b.v2.profiles[&aid].name, "Alice");
        b.send_text(&aid, "sorry".into());
        r.pump(&mut [&mut a, &mut b, &mut c, &mut a2]);
        assert!(texts(&a, &bid).ends_with(&["sorry".into()]) && !a2.is_blocked(&bid));
    }

    #[test]
    fn adding_someone_brings_their_name_and_photo() {
        let mut r = Relay::default();
        let (mut a, mut b) = (person("a"), person("b"));
        online(&mut r, &mut [&mut a, &mut b]);
        let bid = acct(&b);
        assert_eq!(b.contact_code(), bid, "no name, nothing to add");
        b.set_profile("Bob: PC", Some(JPEG)).unwrap();
        assert_eq!(a.add_contact(&b.contact_code(), "").unwrap(), bid);
        assert_eq!(a.title(&bid), "Bob: PC");
        assert!(a.self_named(&bid));
        r.pump(&mut [&mut a, &mut b]);
        assert!(b.chats.is_empty() && b.incoming.is_empty(), "asking for it shows nothing on the other side");
        assert_eq!(a.photo(&bid).as_deref(), Some(&JPEG[..]));
        // an old code doesn't replace what they told me since
        a.add_contact(&format!("{CONTACT_PREFIX}{bid}:Old"), "").unwrap();
        assert_eq!(a.title(&bid), "Bob: PC");
        for bad in ["ghosting-contact:", "ghosting-contact:x:y", "ghosting-link:x:y"] {
            assert!(a.add_contact(bad, "").is_err());
        }
        // switched off: only after accepting
        let mut c = person("c");
        online(&mut r, &mut [&mut c]);
        b.v2.hide_profile = true;
        c.set_profile("Carol", Some(JPEG)).unwrap();
        c.add_contact(&bid, "").unwrap();
        c.send_text(&bid, "hello".into());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert!(c.photo(&bid).is_none() && c.title(&bid) == short_id(&bid));
        // a request comes with the face of whoever sent it, if it is small enough to be harmless
        let cid = acct(&c);
        assert!(!b.chats[&cid].accepted && b.title(&cid) == "Carol" && b.photo(&cid).is_some());
        let mut huge = JPEG.to_vec();
        huge[7] = 0xFF;
        for photo in [&huge[..], b"GIF89a"] {
            c.set_profile("Carol", Some(photo)).unwrap();
            r.pump(&mut [&mut a, &mut b, &mut c]);
            assert!(b.photo(&cid).is_none());
        }
        b.accept_chat(&cid);
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert!(c.photo(&bid).is_some());
    }

    #[test]
    fn replies_reactions_and_taking_back() {
        let mut r = Relay::default();
        let (mut a, mut b, mut a2) = (person("a"), person("b"), Core::new_unlinked(String::new(), "a2".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut a2]);
        a.link_device(&a2.link_code()).unwrap();
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, &short_id(&bid)).unwrap();
        a.set_profile(" Alice\u{202E}\n ", Some(JPEG)).unwrap();
        a.send_text(&bid, "lunch?".into());
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        let msg = b.chats[&aid].msgs[0].id.clone();
        assert_eq!(b.title(&aid), "Alice");

        b.send_reply(&aid, "yes".into(), Some(msg.clone()));
        b.react(&aid, &msg, "👍");
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert_eq!(b.photo(&aid).unwrap(), JPEG);
        for x in [&a, &a2] {
            let m = &x.chats[&bid].msgs;
            assert_eq!((m[0].reactions[&bid].as_str(), m[1].reply.as_ref()), ("👍", Some(&msg)));
            assert_eq!(x.profile().name, "Alice");
        }
        b.react(&aid, &msg, "👍"); // again: off
        b.delete_message(&aid, &msg, true); // not theirs to take back
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert!(a.chats[&bid].msgs[0].reactions.is_empty());
        assert!([&a, &b].iter().all(|x| x.chats.values().all(|c| matches!(c.msgs[0].body, MsgBody::Text(_)))));
        a2.delete_message(&bid, &msg, true); // from my other device
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert!([&a, &b, &a2].iter().all(|x| x.chats.values().all(|c| matches!(c.msgs[0].body, MsgBody::Deleted))));
        quiet(&[&a, &b, &a2]);

        assert_eq!(a.search("YES").iter().map(|h| h.text.as_str()).collect::<Vec<_>>(), ["yes"]);
        assert!(a.search("lunch").is_empty() && a.search(" ").is_empty());
        b.set_muted(&aid, true);
        b.incoming.clear();
        a.send_text(&bid, "psst".into());
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert!(b.incoming.is_empty() && b.chats[&aid].unread > 0);
    }

    #[test]
    fn a_backup_brings_the_account_back_and_locks_the_lost_device_out() {
        let mut r = Relay::default();
        let (mut a, mut b, mut a2) = (person("a"), person("b"), Core::new_unlinked(String::new(), "phone".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut a2]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "Bob").unwrap();
        let gid = a.create_group("g".into(), vec![bid.clone()]);
        a.send_text(&bid, "before".into());
        a.send_text(&gid, "group before".into());
        r.pump(&mut [&mut a, &mut b, &mut a2]);
        assert!(a.backup(true).is_err(), "no phrase yet");
        a.set_backup_key(Some([7; 32]));
        let backup = a.backup(true).unwrap();
        assert!(!a.backup(false).unwrap().is_empty() && a2.backup(true).is_err());
        // linked after the backup was made: must survive it
        a.link_device(&a2.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut a2]);

        assert!(Core::from_backup(&backup, [8; 32], "new".into()).is_none());
        let mut n = Core::from_backup(&backup, [7; 32], "new".into()).unwrap();
        assert_eq!(acct(&n), aid);
        n = Core::load(&n.to_disk()).unwrap(); // closed before it ever connected
        online(&mut r, &mut [&mut n]);
        r.pump(&mut [&mut n, &mut b, &mut a2]);
        assert!(n.is_primary() && n.v2.restore.is_none());
        assert_eq!(texts(&n, &bid), ["before"]);
        let ids: Vec<String> = n.devices().into_iter().map(|d| d.id).collect();
        assert_eq!(ids, [n.device.clone(), a2.device.clone()], "the lost main device is out, the phone stays");

        b.lists.values_mut().for_each(|k| k.fetched = 0);
        a.out.clear();
        b.send_text(&aid, "welcome back".into());
        b.send_text(&gid, "group too".into());
        r.pump(&mut [&mut n, &mut b, &mut a2, &mut a]);
        n.send_text(&bid, "thanks".into());
        n.send_text(&gid, "still admin".into());
        r.pump(&mut [&mut n, &mut b, &mut a2, &mut a]);
        assert_eq!(texts(&n, &bid), ["before", "welcome back", "thanks"]);
        assert_eq!(texts(&n, &gid), ["group before", "group too", "still admin"]);
        assert!(texts(&b, &gid).contains(&"still admin".into()) && texts(&a2, &bid).contains(&"welcome back".into()));
        assert!(n.can_edit(&gid) && !texts(&a, &bid).contains(&"welcome back".into()));
        // a relay that hands back the old list changes nothing
        n.accept_list(&aid, &json(&a.lists[&aid].signed)).unwrap();
        assert!(!n.devices().iter().any(|d| d.id == a.device));
    }

    #[test]
    fn another_device_becomes_the_main_one() {
        let mut r = Relay::default();
        let (mut a, mut b, mut n, mut x) = (person("a"), person("b"), Core::new_unlinked(String::new(), "new".into()), Core::new_unlinked(String::new(), "tablet".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut n, &mut x]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "Bob").unwrap();
        a.set_backup_key(Some([7; 32]));
        a.set_auto_backup(Some(AutoBackup { place: "here".into(), messages: true }));
        a.set_folder(None, "Friends", vec![bid.clone()]).unwrap();
        a.send_later(&bid, "later", now() + 9999).unwrap();
        assert!(a.hand_over(&n.device).is_err(), "not linked");
        a.link_device(&x.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut n, &mut x]);
        // in one go, as with a new phone: the new one hasn't answered yet
        let to = a.link_device(&n.link_code()).unwrap();
        a.hand_over(&to).unwrap();
        assert!(a.is_primary() && a.hand_over(&a.device.clone()).is_err());
        a = Core::load(&a.to_disk()).unwrap(); // closed in between
        online(&mut r, &mut [&mut a, &mut b, &mut n, &mut x]);
        assert!(n.is_primary() && !a.is_primary() && !x.is_primary());
        assert!(a.v2.handing.is_none() && !a.can_backup() && a.backup_due().is_none() && a.v2.later.is_empty());
        assert!(n.can_backup() && n.v2.folders.len() == 1 && n.v2.later.len() == 1);
        let ids = |c: &Core| c.devices().into_iter().map(|d| d.id).collect::<Vec<_>>();
        assert_eq!(ids(&n)[0], n.device);
        assert!(ids(&n).len() == 3 && ids(&a) == ids(&n) && ids(&x) == ids(&n));
        // the history of the old one may come after that, but not from just any device
        let inner = || Inner { id: String::new(), ts: now(), ttl: None, group: None, to: None, reply: None, mentions: vec![], body: Body::History { parts: vec![Part::of(&FileRef::make(b"{}").0)] } };
        assert!(n.accept(&aid, &a.device, inner(), None).is_ok());
        assert!(n.accept(&aid, &x.device, inner(), None).is_err());
        // friends reach all of them, and only the new one can send a device away
        b.lists.values_mut().for_each(|k| k.fetched = 0);
        b.add_contact(&aid, "Ann").unwrap();
        b.send_text(&aid, "hi all".into());
        r.pump(&mut [&mut a, &mut b, &mut n, &mut x]);
        assert!([&a, &n, &x].iter().all(|c| texts(c, &bid).contains(&"hi all".into())));
        assert!(a.revoke_device(&x.device).is_err());
        n.revoke_device(&a.device).unwrap();
        r.pump(&mut [&mut n, &mut b, &mut x]);
        assert_eq!(ids(&n), [n.device.clone(), x.device.clone()]);
    }

    #[test]
    fn nobody_can_take_or_empty_the_main_device() {
        let mut r = Relay::default();
        let (mut a, mut b, mut x, mut y) = (person("a"), person("b"), Core::new_unlinked(String::new(), "x".into()), Core::new_unlinked(String::new(), "y".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut x, &mut y]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "Bob").unwrap();
        a.link_device(&x.link_code()).unwrap();
        a.link_device(&y.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut x, &mut y]);
        let list = json(&a.lists[&aid].signed);
        // a device of mine says it took over: it can't show a list that says so
        a.v2.handing = Some(x.device.clone());
        let _ = a.on_main_taken(&aid, &x.device, &list);
        assert!(a.is_primary() && a.on_main_taken(&bid, &b.device, &list).is_err());
        // somebody else's key, or one that comes from a device that isn't the main one
        let h = |c: &Core, key: &Core| keep::Handover::test(key.account_key.as_ref().unwrap().to_base64(), json(&c.lists[&acct(c)].signed));
        assert!(x.on_main(&aid, &a.device, h(&a, &b)).is_err() && x.on_main(&bid, &b.device, h(&b, &b)).is_err());
        assert!(x.on_main(&aid, &y.device, h(&a, &a)).is_err() && !x.is_primary());
        // sent away before it answered: the key stays where it is
        a.hand_over(&x.device).unwrap();
        a.revoke_device(&x.device).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut x, &mut y]);
        assert!(a.is_primary() && a.v2.handing.is_none() && !x.is_primary());
    }

    #[test]
    fn signing_in_keeps_the_devices_and_tells_them() {
        let mut r = Relay::default();
        let (mut a, mut b, mut x) = (person("a"), person("b"), Core::new_unlinked(String::new(), "x".into()));
        online(&mut r, &mut [&mut a, &mut b, &mut x]);
        let (aid, bid) = (acct(&a), acct(&b));
        a.add_contact(&bid, "Bob").unwrap();
        a.send_text(&bid, "one".into());
        a.send_text(&bid, "two".into());
        assert!(a.safe_due().is_none() && a.pack_safe(1 << 20).is_none(), "no words yet");
        a.set_backup_key(Some([7; 32]));
        a.start_safe();
        let (content, name) = a.safe_due().unwrap();
        a.safe_kept(name.clone(), content);
        assert!(a.safe_due().is_none() && a.backup_reminder().is_none());
        a.send_text(&bid, "three".into());
        assert!(a.safe_due().is_none(), "messages don't renew it");
        a.link_device(&x.link_code()).unwrap();
        r.pump(&mut [&mut a, &mut b, &mut x]);
        assert!(a.safe_due().is_some() && x.safe_due().is_none(), "a device does");

        // without messages unless asked for, and then as many as fit
        let open = |d: &[u8]| Core::from_safe(d, [7; 32], "new".into()).unwrap();
        let mut n = open(&a.pack_safe(1 << 20).unwrap());
        assert!(n.chats[&bid].msgs.is_empty() && n.chats[&bid].name == "Bob");
        a.set_safe(true, true);
        assert_eq!(texts(&open(&a.pack_safe(1 << 20).unwrap()), &bid), ["one", "two", "three"]);
        for _ in 0..40 {
            a.send_text(&bid, "x".repeat(12000));
        }
        let some = a.pack_safe(400_000).unwrap();
        assert!(some.len() <= 400_000 && open(&some).chats[&bid].msgs.len() == 30 && a.pack_safe(10).is_none());
        r.pump(&mut [&mut a, &mut b, &mut x]);

        // signed in on a new device: the others stay, and hear of it
        n.on_server(S2C::Ready { otk_count: 0, pq: Some(0), vapid: None });
        r.pump(&mut [&mut n, &mut a, &mut x]);
        let ids = |c: &Core| c.devices().into_iter().map(|d| d.id).collect::<Vec<_>>();
        assert_eq!(ids(&n), [n.device.clone(), a.device.clone(), x.device.clone()]);
        assert!(n.is_primary() && !a.is_primary() && !a.revoked && !a.can_backup() && ids(&a) == ids(&n));
        for c in [&a, &x] {
            assert!(c.chats[&aid].unread == 1 && c.chats[&aid].msgs.len() == 1 && c.incoming.contains(&aid));
        }
        assert!(!n.chats.contains_key(&aid));

        // off: the copy has to go. On again with the same words: that one is wanted
        n.safe_kept(name.clone(), "x".into());
        n.set_safe(false, false);
        assert!(n.unwanted_safe() == Some(name.clone()) && n.safe_due().is_none());
        n.set_safe(true, false);
        assert!(n.unwanted_safe().is_none() && n.safe_due().is_some());
        // new words while the old copy is on its way
        n.set_backup_key(Some([8; 32]));
        assert!(n.unwanted_safe() == Some(name.clone()));
        n.safe_dropped(&name);
        n.safe_kept(name.clone(), "x".into());
        assert!(n.unwanted_safe() == Some(name.clone()) && n.safe_due().unwrap().1 != name);
        n.safe_dropped(&name);
        assert!(n.unwanted_safe().is_none());
        n.v2.safe.as_mut().unwrap().at = 1;
        n.v2.remind = 1;
        assert_eq!(n.backup_reminder(), Some(Remind::Failing));
    }

    #[test]
    fn when_to_remind_of_a_backup() {
        let mut r = Relay::default();
        let (mut a, mut b) = (person("a"), person("b"));
        online(&mut r, &mut [&mut a, &mut b]);
        let bid = acct(&b);
        a.add_contact(&bid, "Bob").unwrap();
        a.sweep();
        assert!(a.v2.remind == 0, "nothing to lose yet");
        a.send_text(&bid, "hi".into());
        a.sweep();
        assert!(a.v2.remind > now() && a.backup_reminder().is_none());
        a.v2.remind = 1;
        assert_eq!(a.backup_reminder(), Some(Remind::Never));
        a.remind_later();
        assert!(a.backup_reminder().is_none());
        a.v2.remind = 1;
        a.backed_up();
        assert!(a.backup_reminder().is_none());
        a.v2.backup_at = now() - 31 * 86400;
        assert_eq!(a.backup_reminder(), Some(Remind::Old));
        // every day by itself, once there are words to open it with
        a.set_auto_backup(Some(AutoBackup { place: "x".into(), messages: true }));
        assert!(a.backup_due().is_none() && a.backup_reminder().is_none());
        a.set_backup_key(Some([1; 32]));
        assert!(a.backup_due().is_some());
        a.backed_up();
        assert!(a.backup_due().is_none());
        a.set_backup_key(Some([1; 32]));
        assert!(a.backup_due().is_none(), "the same words");
        a.set_backup_key(Some([2; 32]));
        assert!(a.backup_due().is_some(), "the old file needs the old words");
        a.v2.remind = 1;
        assert_eq!(a.backup_reminder(), Some(Remind::Failing));
    }

    #[test]
    fn pins_contacts_and_what_downloads_by_itself() {
        let mut r = Relay::default();
        let (mut a, mut b, mut c) = (person("a"), person("b"), person("c"));
        online(&mut r, &mut [&mut a, &mut b, &mut c]);
        let (aid, bid, cid) = (acct(&a), acct(&b), acct(&c));
        a.add_contact(&bid, "Bob").unwrap();
        a.add_contact(&cid, "Cat").unwrap();
        b.add_contact(&aid, "Ann").unwrap();
        let gid = a.create_group("g".into(), vec![bid.clone()]);
        for i in 0..7 {
            a.send_text(&gid, format!("m{i}"));
        }
        r.pump(&mut [&mut a, &mut b, &mut c]);
        let ids: Vec<String> = a.chats[&gid].msgs.iter().filter(|m| matches!(m.body, MsgBody::Text(_))).map(|m| m.id.clone()).collect();
        let pins = |x: &Core| x.pins(&gid).iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        ids.iter().for_each(|i| b.pin(&gid, i, true));
        b.pin(&gid, &ids[6], true); // is already
        b.pin(&gid, "nothing", true);
        let system = b.chats[&gid].msgs.iter().find(|m| matches!(m.body, MsgBody::System(_))).unwrap().id.clone();
        b.pin(&gid, &system, true);
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert!(pins(&a) == ids[2..] && pins(&b) == ids[2..]);
        let said = |x: &Core, t: &str| x.chats[&gid].msgs.iter().filter(|m| matches!(&m.body, MsgBody::System(s) if s == t)).count();
        assert_eq!((said(&a, "Pinned a message: Bob"), said(&b, "You pinned a message")), (7, 7));
        a.pin(&gid, &ids[3], false);
        a.delete_message(&gid, &ids[4], true);
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert!(pins(&b) == [ids[2].clone(), ids[5].clone(), ids[6].clone()] && pins(&a) == pins(&b));
        // somebody who isn't in the group changes nothing
        let inner = Inner { id: String::new(), ts: now(), ttl: None, group: Some(gid.clone()), to: None, reply: None, mentions: vec![], body: Body::Pin { id: ids[2].clone(), on: false } };
        assert!(a.on_change(&cid, inner, Some(gid.clone())).is_err() && pins(&a).len() == 3);

        a.send_contact(&bid, &cid).unwrap();
        assert!(a.send_contact(&bid, &gid).is_err() && a.send_contact(&bid, &aid).is_err());
        r.pump(&mut [&mut a, &mut b, &mut c]);
        let card = texts(&b, &aid).pop().unwrap();
        assert_eq!(contact_in(&card), Some((cid.clone(), "Cat".into())));
        assert!(contact_in("hello").is_none() && contact_in(&format!("{CONTACT_PREFIX}bad:Cat")).is_none() && contact_in(&format!("see {card}")).is_none());
        assert_eq!(b.add_contact(&card, "").unwrap(), cid);
        assert!(b.title(&cid) == "Cat" && !b.chats[&cid].verified);

        b.set_load(Load::Wifi, Load::Never);
        b.set_metered(true);
        let state = |x: &Core| x.chats[&aid].msgs.last().unwrap().body.file_state();
        a.send_file(&bid, "p.jpg".into(), JPEG);
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(state(&b), FileState::Offered);
        b.set_metered(false);
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(state(&b), FileState::Ready);
        a.send_file(&bid, "d.txt".into(), b"text");
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(state(&b), FileState::Offered);
        let id = b.chats[&aid].msgs.last().unwrap().id.clone();
        b.fetch(&aid, &id);
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(state(&b), FileState::Ready);
        a.send_file(&bid, "d.txt".into(), b"text 2");
        r.pump(&mut [&mut a, &mut b, &mut c]);
        b.set_load(Load::Always, Load::Always);
        r.pump(&mut [&mut a, &mut b, &mut c]);
        assert_eq!(state(&b), FileState::Ready);
    }

    #[test]
    fn strangers_cannot_erase_a_device_or_break_its_chats() {
        let mut r = Relay::default();
        let mut a = Core::new_account(String::new(), "a".into());
        let mut b = Core::new_account(String::new(), "b".into());
        let mut eve = Core::new_account(String::new(), "eve".into());
        online(&mut r, &mut [&mut a, &mut b, &mut eve]);
        let (aid, bid, eid) = (acct(&a), acct(&b), acct(&eve));
        a.add_contact(&bid, "bob").unwrap();
        a.add_contact(&eid, "eve").unwrap();
        a.send_text(&bid, "hi".into());
        r.pump(&mut [&mut a, &mut b, &mut eve]);
        for devices in [vec![eve.device.clone(), b.device.clone()], vec![eve.device.clone()]] {
            eve.publish_list(devices);
            let list = json(&eve.lists[&eid].signed);
            a.on_devices(eid.clone(), Some(list.clone()));
            b.on_server(S2C::Revoked { list });
        }
        assert!(!b.revoked);
        b.send_text(&aid, "still here".into());
        r.pump(&mut [&mut a, &mut b, &mut eve]);
        assert_eq!(texts(&a, &bid), ["hi", "still here"]);
    }

    #[test]
    fn version_1_profile_opens() {
        let mut a = Core::new_account(String::new(), "a".into());
        a.add_contact(&acct(&Core::new_account(String::new(), "b".into())), "bob").unwrap();
        let bid = a.chats.keys().next().unwrap().clone();
        let mut v: serde_json::Value = serde_json::from_slice(&a.to_disk()).unwrap();
        v.as_object_mut().unwrap().remove("saved");
        v["pending_dev"] = serde_json::json!({ "dev": [["{}", null], ["{}", "QUJD"]] });
        v["pending_acct"] = serde_json::json!({ "acct": [{ "Olm": { "inner": "{}", "att": null } }, { "Raw": { "payload": "{}" } }] });
        let chat = &mut v["chats"][&bid];
        chat.as_object_mut().unwrap().remove("accepted");
        chat["msgs"] = serde_json::json!([
            { "mine": true, "sender": "x", "ts": 1, "expires": null, "body": { "Text": "old" } },
            { "mine": true, "sender": "x", "ts": 1, "expires": null, "body": { "File": { "name": "a.txt", "data": b64("old file") } } }
        ]);
        let c = Core::load(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(c.chats[&bid].accepted && c.dirty && c.notice.is_some());
        assert_eq!(texts(&c, &bid), ["old"]);
        assert_eq!(file(&c, &bid, 1), b"old file");
        assert_eq!((c.v2.wait_dev["dev"].len(), c.v2.wait_acct["acct"].len()), (1, 2));
        let again = Core::load(&c.to_disk()).unwrap();
        assert!(again.files.is_empty() && again.v2.seal_sk == c.v2.seal_sk);
    }

    /// Profiles written by the previous release (vodozemac 0.9): keys, sessions and group must keep working.
    #[test]
    fn real_version_1_profiles_keep_talking() {
        let mut r = Relay::default();
        let mut a = Core::load(include_bytes!("../tests/v1a.json")).unwrap();
        let mut b = Core::load(include_bytes!("../tests/v1b.json")).unwrap();
        let (aid, bid) = (acct(&a), acct(&b));
        online(&mut r, &mut [&mut a, &mut b]);
        assert!(!r.lists[&aid].contains("\\\"name\\\":\\\"a"), "device name left the public list");
        assert_eq!(a.devices()[0].name, "a");
        assert_eq!(file(&a, &bid, 2), b"secret file");
        a.send_text(&bid, "after the update".into());
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!(texts(&b, &aid).last().unwrap(), "after the update");
        b.send_text(&aid, "works".into());
        let gid = a.chats.iter().find(|(_, c)| c.group.is_some()).unwrap().0.clone();
        b.send_text(&gid, "group too".into());
        r.pump(&mut [&mut a, &mut b]);
        assert_eq!(texts(&a, &bid).last().unwrap(), "works");
        assert_eq!(texts(&a, &gid).last().unwrap(), "group too");
        assert!(a.notice.is_none() && b.notice.as_deref().is_none_or(|n| n.contains("never")), "{:?} {:?}", a.notice, b.notice);
    }

    #[test]
    fn safety_number_symmetric() {
        assert_eq!(safety_number("a", "b"), safety_number("b", "a"));
        assert_eq!(safety_number("a", "b").len(), 12 * 5 + 11);
    }

    #[test]
    fn identity_is_compared_whole() {
        let number = safety_number("a", "b");
        for said in [number.as_str(), &number.replace(' ', "\n"), " b ", "ghosting-contact:b:Bob the Great"] {
            assert!(same_identity("a", "b", said), "{said}");
        }
        for said in ["", "a", "ghosting-contact:", "ghosting-contact:a:b", &number[..65], &safety_number("a", "c")] {
            assert!(!same_identity("a", "b", said), "{said}");
        }
    }
}
