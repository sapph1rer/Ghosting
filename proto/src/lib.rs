//! Wire protocol between client and relay. The relay only ever sees these
//! types; message `payload`s are opaque end-to-end ciphertext.
pub mod desk;
pub mod envelope;

use serde::{Deserialize, Serialize};
use vodozemac::{Ed25519PublicKey, Ed25519Signature};

/// A public key (base64) signed by the owner's Ed25519 device key.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SignedKey {
    pub key: String,
    pub sig: String,
}

/// What a sender needs to open an Olm (3DH + Double Ratchet) session.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PreKeys {
    pub identity: SignedKey,
    pub otk: SignedKey,
    /// HPKE (X-Wing) public key: seals the envelope that hides the sender from the relay.
    pub seal: SignedKey,
    /// Everything for a post-quantum session (PQXDH), as the device signed it. None: its app is older than 0.6.
    #[serde(default)]
    pub pq: Option<SignedKey>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    /// Left empty: names are shared only between a person's own devices, encrypted. Kept for old lists.
    #[serde(default)]
    pub name: String,
}

/// The devices of one account. `account` is the account's Ed25519 key = its anonymous ID.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DeviceList {
    pub account: String,
    pub version: u64,
    pub devices: Vec<Device>,
}

/// `list` is DeviceList JSON, `sig` its signature by the account key.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SignedList {
    pub list: String,
    pub sig: String,
}

impl SignedList {
    /// The list, only if the account key really signed it.
    pub fn verify(&self) -> Option<DeviceList> {
        let l: DeviceList = serde_json::from_str(&self.list).ok()?;
        let k = Ed25519PublicKey::from_base64(&l.account).ok()?;
        let s = Ed25519Signature::from_base64(&self.sig).ok()?;
        k.verify(list_message(&self.list).as_bytes(), &s).ok()?;
        Some(l)
    }
}

// Two channels, so the relay can't tell who sends to whom:
// - a WebSocket (`/ws`) where a device proves who it is and only *receives*;
// - anonymous HTTP requests (`/v2/...`) for sending and for looking up keys.

pub const WAKE_PREFIX: &str = "wake:";

/// The name of a phone that waits at `/wake` while locked. The relay stores only this hash of its random token.
pub fn wake_endpoint(token: &str) -> String {
    use sha2::{Digest, Sha256};
    WAKE_PREFIX.to_string() + &Sha256::digest(token).iter().map(|b| format!("{b:02x}")).collect::<String>()
}

/// Over the WebSocket, after proving the device key.
#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "t")]
pub enum C2S {
    /// `id` = base64 Ed25519 device key, `sig` signs `auth_message(nonce)`.
    Hello { id: String, sig: String },
    PublishKeys { identity: SignedKey, seal: SignedKey, fallback: SignedKey, otks: Vec<SignedKey> },
    /// Post-quantum bundles: `last` for when there is none left of `one`. Only after a `Ready` with `pq`.
    PublishPq { last: SignedKey, one: Vec<SignedKey> },
    /// SignedList JSON.
    PublishDevices { list: String },
    Ack { id: i64 },
    /// Where to send an empty wake-up ping: a UnifiedPush / ntfy address, or a `wake_endpoint`. None = nowhere.
    Push { endpoint: Option<String> },
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "t")]
pub enum S2C {
    Challenge { nonce: String },
    /// `pq`: how many post-quantum bundles are left. None = this relay doesn't take them.
    /// `vapid`: the key to register with at Google's push service, if this relay can use that.
    Ready { otk_count: usize, #[serde(default)] pq: Option<usize>, #[serde(default)] vapid: Option<String> },
    /// A sealed envelope. The relay doesn't know who sent it.
    Deliver { id: i64, payload: String },
    /// This device was removed from its account. `list` is the signed proof; without it the relay could wipe anyone.
    Revoked { list: String },
}

/// Body of POST /v2/keys (a device) and /v2/devices (an account). In the body, not the URL: URLs end up in logs.
#[derive(Serialize, Deserialize, Debug)]
pub struct Lookup {
    pub id: String,
}

/// Body of POST /v2/send.
#[derive(Serialize, Deserialize, Debug)]
pub struct Send {
    pub to: String,
    pub payload: String,
    /// A receipt: no reason to wake a sleeping phone.
    #[serde(default)]
    pub quiet: bool,
    /// Worth nothing later (typing): passed on if the device is connected, never stored.
    #[serde(default)]
    pub live: bool,
}

/// Body of POST /v2/blob/reads: how many devices will fetch the attachment before it can be deleted.
#[derive(Serialize, Deserialize, Debug)]
pub struct Reads {
    pub id: String,
    pub n: u32,
}

/// Answer to POST /v2/turn: where the sound and picture of a call go through, and a name and password that work for a
/// few hours and belong to nobody.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Turn {
    pub urls: Vec<String>,
    pub user: String,
    pub pass: String,
}

/// Header naming an attachment on /v2/blob/put, /v2/blob/get and /v2/blob/done.
pub const BLOB_HEADER: &str = "x-blob";
/// Biggest envelope the relay takes. Attachments travel separately.
pub const MAX_ENVELOPE: usize = 1 << 20;
/// Biggest `live` envelope.
pub const MAX_LIVE: usize = 32 << 10;
/// Biggest encrypted attachment (a 15 MB file plus padding).
pub const MAX_BLOB: usize = 17 << 20;

/// Biggest encrypted copy of an account. Its secret name travels in `BLOB_HEADER` too, in the same form.
pub const MAX_SAFE: usize = 8 << 20;

/// Attachment ids are 32 random bytes in lowercase hex.
pub fn valid_blob(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn auth_message(nonce: &str) -> String {
    format!("ghosting-auth:{nonce}")
}

pub fn key_message(key: &str) -> String {
    format!("ghosting-key:{key}")
}

/// Its own prefix, so an envelope key can never pass for a session key.
pub fn seal_message(key: &str) -> String {
    format!("ghosting-seal:{key}")
}

pub fn list_message(list: &str) -> String {
    format!("ghosting-devices:{list}")
}
