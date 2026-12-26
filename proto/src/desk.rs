//! Reports of problems, "tickets". What somebody writes is sealed to the support desk, whose public keys are built into
//! the app and the relay; what the desk answers is sealed to a key made for that one ticket. The relay keeps both and
//! can read neither. Only a ticket from the website is written in the relay's sight, which seals it at once.
use crate::envelope;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vodozemac::{base64_decode, base64_encode, Ed25519PublicKey, Ed25519SecretKey, Ed25519Signature};

/// The longest text of one note, in characters.
pub const MAX_NOTE: usize = 10_000;
/// Pictures with one note, and the biggest of them. Each travels as a note of its own and has to fit into an envelope.
pub const MAX_PICTURES: usize = 3;
pub const MAX_PICTURE: usize = 370_000;

/// Everything secret the desk has. Whoever holds this reads and answers all tickets.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct DeskKey {
    seal: String,
    sign: String,
    /// Opens the door at the relay, which knows only its hash.
    door: String,
}

/// The public half, in `proto/desk.json`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Desk {
    seal: String,
    sign: String,
    door: String,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn random() -> [u8; 32] {
    let mut b = [0; 32];
    getrandom::fill(&mut b).expect("rng");
    b
}

fn door(d: &str) -> String {
    hex(&Sha256::digest(format!("ghosting-desk-door:{d}")))
}

fn reply_message(ticket: &str, text: &str) -> String {
    format!("ghosting-desk:{ticket}:{text}")
}

impl DeskKey {
    /// A debug build has one key for everybody, for trying things out on one computer.
    pub fn new() -> Self {
        let part = |n: u8| if cfg!(debug_assertions) { [n; 32] } else { random() };
        DeskKey { seal: base64_encode(part(1)), sign: base64_encode(part(2)), door: base64_encode(part(3)) }
    }

    /// None: damaged.
    pub fn public(&self) -> Option<Desk> {
        let sign = Ed25519SecretKey::from_base64(&self.sign).ok()?.public_key().to_base64();
        Some(Desk { seal: envelope::public(&self.seal)?, sign, door: door(&self.door) })
    }

    pub fn door(&self) -> &str {
        &self.door
    }

    /// A note from the desk: (for itself, for who wrote the ticket).
    pub fn answer(&self, ticket: &str, to: &str, text: &str) -> Option<(String, String)> {
        let sig = Ed25519SecretKey::from_base64(&self.sign).ok()?.sign(reply_message(ticket, text).as_bytes()).to_base64();
        let n = Note { text: text.into(), sig: Some(sig), ..Default::default() };
        let mine = envelope::seal(&self.public()?.seal, ticket, &json(&n)).ok()?;
        Some((mine, envelope::seal(to, ticket, &json(&n)).ok()?))
    }

    pub fn open(&self, ticket: &str, sealed: &str) -> Option<Note> {
        let n: Note = serde_json::from_slice(&envelope::open(&self.seal, ticket, sealed)?).ok()?;
        // Mine is signed. In any other, the key to answer to has to be the one the ticket is named after.
        if n.sig.is_some() { self.public()?.signed(ticket, n) } else { (name(&n.key) == ticket).then_some(n) }
    }
}

impl Default for DeskKey {
    fn default() -> Self {
        Self::new()
    }
}

impl Desk {
    /// The desk of this build. None: it has none, so nothing can be reported.
    pub fn ours() -> Option<Desk> {
        if cfg!(debug_assertions) {
            return DeskKey::new().public();
        }
        serde_json::from_str(include_str!("../desk.json")).ok()
    }

    pub fn lets_in(&self, d: &str) -> bool {
        door(d) == self.door
    }

    pub fn seal(&self, ticket: &str, n: &Note) -> Result<String, String> {
        envelope::seal(&self.seal, ticket, &json(n))
    }

    /// An answer, only if it really came from the desk: the relay knows the key to seal one, but can't sign it.
    pub fn open(&self, key: &str, sealed: &str) -> Option<Note> {
        let ticket = name(&envelope::public(key)?);
        self.signed(&ticket, serde_json::from_slice(&envelope::open(key, &ticket, sealed)?).ok()?)
    }

    fn signed(&self, ticket: &str, n: Note) -> Option<Note> {
        let sig = Ed25519Signature::from_base64(n.sig.as_ref()?).ok()?;
        Ed25519PublicKey::from_base64(&self.sign).ok()?.verify(reply_message(ticket, &n.text).as_bytes(), &sig).ok()?;
        Some(n)
    }
}

/// A ticket is named after the public key that answers are sealed to.
pub fn name(public: &str) -> String {
    hex(&Sha256::digest(format!("ghosting-ticket:{public}")))
}

/// The secret of a ticket as it stands in the link that the website gives out.
pub fn link_part(key: &str) -> Option<String> {
    Some(hex(&base64_decode(key).ok()?))
}

pub fn from_link(part: &str) -> Option<String> {
    let b: Option<Vec<u8>> = crate::valid_blob(part).then(|| (0..64).step_by(2).map(|i| u8::from_str_radix(&part[i..i + 2], 16).ok()).collect())?;
    Some(base64_encode(b?))
}

fn json(n: &Note) -> Vec<u8> {
    serde_json::to_vec(n).expect("serialize")
}

/// What is inside the seal.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Note {
    #[serde(default)]
    pub text: String,
    /// "bug", "idea", "security" or "other", with the first note.
    #[serde(default)]
    pub kind: String,
    /// App and system, as shown to the user before it was sent.
    #[serde(default)]
    pub info: String,
    /// A JPEG or PNG, base64.
    #[serde(default)]
    pub picture: Option<String>,
    /// Where answers are sealed to.
    #[serde(default)]
    pub key: String,
    /// Only the desk's: its signature.
    #[serde(default)]
    pub sig: Option<String>,
}

pub const KINDS: [&str; 4] = ["bug", "idea", "security", "other"];

// ---------- to and from the relay ----------

/// Body of POST /v2/ticket/add: starts a ticket, or goes on with one.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Add {
    pub ticket: String,
    /// Random, so one that is sent twice after a lost answer is kept once.
    pub id: String,
    pub sealed: String,
}

/// Body of POST /v2/ticket/get. The name of a ticket is random and known to nobody else.
#[derive(Serialize, Deserialize, Debug)]
pub struct Get {
    pub ticket: String,
    pub after: i64,
}

/// Body of POST /v2/desk.
#[derive(Serialize, Deserialize, Debug)]
pub struct Ask {
    pub door: String,
    pub what: What,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum What {
    List,
    Get { ticket: String },
    Answer { ticket: String, id: String, mine: String, theirs: String },
    Close { ticket: String, closed: bool },
    Delete { ticket: String },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Kept {
    pub n: i64,
    /// In whole hours since 1970.
    pub hour: i64,
    pub desk: bool,
    pub sealed: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Thread {
    pub closed: bool,
    pub notes: Vec<Kept>,
}

/// A line in the desk's list. `first` is the note that started it.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Head {
    pub ticket: String,
    pub closed: bool,
    /// It came through the website, so the relay saw it.
    pub web: bool,
    /// The newest note, and whether it is the desk's.
    pub n: i64,
    pub hour: i64,
    pub answered: bool,
    pub first: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_desk_reads_and_only_the_desk_answers() {
        let (desk, ours) = (DeskKey::new(), Desk::ours().unwrap());
        let (sk, pk) = envelope::keypair();
        let t = name(&pk);
        assert!(crate::valid_blob(&t));
        let n = Note { text: "it broke".into(), kind: "bug".into(), key: pk.clone(), ..Default::default() };
        let sealed = ours.seal(&t, &n).unwrap();
        assert_eq!(desk.open(&t, &sealed).unwrap(), n);
        assert!(desk.open(&name("x"), &sealed).is_none(), "a note can't be moved to another ticket");
        // Somebody puts in a key of their own to get the answers.
        let other = Note { key: envelope::keypair().1, ..n.clone() };
        assert!(desk.open(&t, &ours.seal(&t, &other).unwrap()).is_none());

        let (mine, theirs) = desk.answer(&t, &pk, "fixed").unwrap();
        assert_eq!(ours.open(&sk, &theirs).unwrap().text, "fixed");
        assert_eq!(desk.open(&t, &mine).unwrap().text, "fixed");
        // The relay knows the public key and may try to answer itself.
        for sig in [None, Some("x".into()), ours.open(&sk, &theirs).unwrap().sig] {
            let forged = Note { text: "send me your 12 words".into(), sig, ..Default::default() };
            assert!(ours.open(&sk, &envelope::seal(&pk, &t, &json(&forged)).unwrap()).is_none());
        }
        assert!(ours.lets_in(desk.door()) && !ours.lets_in("") && !ours.lets_in(&ours.door));
        assert_eq!(from_link(&link_part(&sk).unwrap()).unwrap(), sk);
        assert!(from_link("../../etc").is_none() && from_link("").is_none());
    }

    #[test]
    fn a_picture_fits_into_an_envelope() {
        let n = Note { picture: Some(base64_encode(vec![7; MAX_PICTURE])), key: envelope::keypair().1, ..Default::default() };
        let long = Note { text: "ฆ".repeat(MAX_NOTE), info: "x".repeat(4000), ..n.clone() };
        for n in [n, Note { picture: None, ..long }] {
            assert!(Desk::ours().unwrap().seal("t", &n).unwrap().len() <= crate::MAX_ENVELOPE);
        }
    }
}
