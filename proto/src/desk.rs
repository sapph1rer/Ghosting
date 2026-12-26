//! Reports of problems, "tickets", and the team that answers them. What somebody writes is sealed to the support desk;
//! what the desk answers is sealed to a key made for that one ticket. The relay keeps both and can read neither. Only a
//! ticket from the website is written in the relay's sight, which seals it at once.
//!
//! Built into the apps and the relay is one public key, the owner's. It signs the `Board`: which keys the desk has now,
//! who is on the team, and what the apps announce. The relay hands the board out and can't change it.
use crate::envelope;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vodozemac::{base64_decode, base64_encode, Ed25519PublicKey, Ed25519SecretKey, Ed25519Signature};

/// The longest text of one note, in characters.
pub const MAX_NOTE: usize = 10_000;
/// Pictures with one note, and the biggest of them. Each travels as a note of its own and has to fit into an envelope.
pub const MAX_PICTURES: usize = 3;
pub const MAX_PICTURE: usize = 370_000;
/// On the board. Old keys of the desk stay for reports that were sealed to them.
pub const MAX_DESKS: usize = 8;
pub const MAX_TEAM: usize = 50;
pub const MAX_BULLETINS: usize = 5;
pub const MAX_TITLE: usize = 80;
pub const MAX_BULLETIN: usize = 1000;
/// An announcement can't stay longer than this, in seconds.
pub const MAX_SHOWN: u64 = 90 * 86_400;

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn random() -> String {
    let mut b = [0; 32];
    getrandom::fill(&mut b).expect("rng");
    base64_encode(b)
}

/// What the relay knows of a door: enough to see that somebody has the key to it.
fn door(d: &str) -> String {
    hex(&Sha256::digest(format!("ghosting-desk-door:{d}")))
}

/// How an account stands on the board: who knows its id can look for it, but the board gives no ids away.
pub fn who(account: &str) -> String {
    hex(&Sha256::digest(format!("ghosting-team:{account}")))
}

fn sign(key: &str, msg: &str) -> Option<String> {
    Some(Ed25519SecretKey::from_base64(key).ok()?.sign(msg.as_bytes()).to_base64())
}

fn verify(key: &str, msg: &str, sig: &str) -> Option<()> {
    let sig = Ed25519Signature::from_base64(sig).ok()?;
    Ed25519PublicKey::from_base64(key).ok()?.verify(msg.as_bytes(), &sig).ok()
}

fn reply_message(ticket: &str, text: &str) -> String {
    format!("ghosting-desk:{ticket}:{text}")
}

// ---------- the owner ----------

/// Decides who is on the team and what is announced. Stays on the owner's own devices.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct OwnerKey {
    sign: String,
    /// For the dashboard's logins, which only the owner approves.
    door: String,
}

/// The public half, in `proto/desk.json`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Owner {
    sign: String,
    door: String,
}

/// Something only the owner can have said.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Signed {
    body: String,
    sig: String,
}

/// What can be signed. The name keeps one kind from being taken for another.
pub trait Said: Serialize + DeserializeOwned {
    const KIND: &'static str;
}

impl OwnerKey {
    /// A debug build has one key for everybody, for trying things out on one computer.
    pub fn new() -> Self {
        let part = |n: u8| if cfg!(debug_assertions) { base64_encode([n; 32]) } else { random() };
        OwnerKey { sign: part(2), door: part(3) }
    }

    /// None: damaged.
    pub fn public(&self) -> Option<Owner> {
        Some(Owner { sign: Ed25519SecretKey::from_base64(&self.sign).ok()?.public_key().to_base64(), door: door(&self.door) })
    }

    pub fn door(&self) -> &str {
        &self.door
    }

    pub fn say<T: Said>(&self, v: &T) -> Option<Signed> {
        let body = serde_json::to_string(v).ok()?;
        Some(Signed { sig: sign(&self.sign, &format!("ghosting-{}:{body}", T::KIND))?, body })
    }
}

impl Default for OwnerKey {
    fn default() -> Self {
        Self::new()
    }
}

impl Owner {
    /// The owner this build obeys. None: nobody, so nothing can be reported or announced.
    pub fn ours() -> Option<Owner> {
        if cfg!(debug_assertions) {
            return OwnerKey::new().public();
        }
        serde_json::from_str(include_str!("../desk.json")).ok()
    }

    pub fn lets_in(&self, d: &str) -> bool {
        door(d) == self.door
    }

    pub fn read<T: Said>(&self, s: &Signed) -> Option<T> {
        verify(&self.sign, &format!("ghosting-{}:{}", T::KIND, s.body), &s.sig)?;
        serde_json::from_str(&s.body).ok()
    }
}

// ---------- the board ----------

/// The newest one counts: the apps and the relay never go back to a lower `seq`.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Board {
    pub seq: u64,
    /// Newest first. Reports are sealed to the first.
    pub desks: Vec<Desk>,
    pub team: Vec<Member>,
    pub news: Vec<Bulletin>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Member {
    who: String,
    door: String,
}

/// An announcement in every app, the same for everybody. From and until: seconds since 1970.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Bulletin {
    pub id: String,
    pub title: String,
    pub text: String,
    pub from: u64,
    pub until: u64,
}

impl Said for Board {
    const KIND: &'static str = "board";
}

impl Board {
    pub fn on_team(&self, account: &str) -> bool {
        // Most boards are short and most names on a screen aren't on it.
        !self.team.is_empty() && {
            let w = who(account);
            self.team.iter().any(|m| m.who == w)
        }
    }

    pub fn lets_in(&self, d: &str) -> bool {
        let d = door(d);
        self.team.iter().any(|m| m.door == d)
    }

    /// Whether this pass still opens the desk.
    pub fn takes(&self, p: &Pass) -> bool {
        self.team.contains(&p.member())
    }

    pub fn sane(&self) -> bool {
        (1..=MAX_DESKS).contains(&self.desks.len()) && self.team.len() <= MAX_TEAM && self.news.len() <= MAX_BULLETINS && self.news.iter().all(Bulletin::sane)
    }
}

impl Bulletin {
    pub fn sane(&self) -> bool {
        let fits = |s: &str, most| !s.trim().is_empty() && s.chars().count() <= most;
        fits(&self.title, MAX_TITLE) && fits(&self.text, MAX_BULLETIN) && self.from < self.until && self.until - self.from <= MAX_SHOWN
    }
}

/// What the owner gives to somebody on the team, signed, so that nobody else can hand out a false one.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Pass {
    who: String,
    /// Of the board it belongs to.
    pub seq: u64,
    /// Newest first, like the desks on the board.
    pub keys: Vec<DeskKey>,
    /// Opens the desk's door at the relay, for this one alone.
    door: String,
}

impl Said for Pass {
    const KIND: &'static str = "pass";
}

impl Pass {
    pub fn new(account: &str, seq: u64, keys: Vec<DeskKey>) -> Self {
        Pass { who: who(account), seq, keys, door: random() }
    }

    pub fn is_for(&self, account: &str) -> bool {
        self.who == who(account)
    }

    pub fn door(&self) -> &str {
        &self.door
    }

    pub fn member(&self) -> Member {
        Member { who: self.who.clone(), door: door(&self.door) }
    }

    /// Whether it has every key the board names, so what it can't open is nothing the desk could.
    pub fn has_all(&self, b: &Board) -> bool {
        let mine: Vec<_> = self.keys.iter().filter_map(DeskKey::public).collect();
        b.desks.iter().all(|d| mine.contains(d))
    }

    /// A note from the desk: (for itself, for who wrote the ticket).
    pub fn answer(&self, ticket: &str, to: &str, text: &str) -> Option<(String, String)> {
        self.keys.first()?.answer(ticket, to, text)
    }

    pub fn open(&self, ticket: &str, sealed: &str) -> Option<Note> {
        let n: Note = self.keys.iter().find_map(|k| serde_json::from_slice(&envelope::open(&k.seal, ticket, sealed)?).ok())?;
        // Ours is signed. In any other, the key to answer to has to be the one the ticket is named after.
        if n.sig.is_some() {
            self.keys.iter().filter_map(DeskKey::public).any(|d| d.signed(ticket, &n)).then_some(n)
        } else {
            (name(&n.key) == ticket).then_some(n)
        }
    }
}

// ---------- the desk ----------

/// Whoever holds this reads the reports sealed to it and can answer them. A new one is made when somebody leaves the team.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct DeskKey {
    seal: String,
    sign: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Desk {
    seal: String,
    sign: String,
}

impl DeskKey {
    pub fn new() -> Self {
        DeskKey { seal: envelope::keypair().0, sign: random() }
    }

    /// None: damaged.
    pub fn public(&self) -> Option<Desk> {
        Some(Desk { seal: envelope::public(&self.seal)?, sign: Ed25519SecretKey::from_base64(&self.sign).ok()?.public_key().to_base64() })
    }

    fn answer(&self, ticket: &str, to: &str, text: &str) -> Option<(String, String)> {
        let n = Note { text: text.into(), sig: Some(sign(&self.sign, &reply_message(ticket, text))?), ..Default::default() };
        let mine = envelope::seal(&self.public()?.seal, ticket, &json(&n)).ok()?;
        Some((mine, envelope::seal(to, ticket, &json(&n)).ok()?))
    }
}

impl Default for DeskKey {
    fn default() -> Self {
        Self::new()
    }
}

impl Desk {
    pub fn seal(&self, ticket: &str, n: &Note) -> Result<String, String> {
        envelope::seal(&self.seal, ticket, &json(n))
    }

    fn signed(&self, ticket: &str, n: &Note) -> bool {
        n.sig.as_ref().and_then(|s| verify(&self.sign, &reply_message(ticket, &n.text), s)).is_some()
    }
}

/// An answer, only if it really came from one of these desks: the relay knows the key to seal one, but can't sign it.
pub fn answer_from<'a>(desks: impl IntoIterator<Item = &'a Desk>, key: &str, sealed: &str) -> Option<Note> {
    let ticket = name(&envelope::public(key)?);
    let n: Note = serde_json::from_slice(&envelope::open(key, &ticket, sealed)?).ok()?;
    desks.into_iter().any(|d| d.signed(&ticket, &n)).then_some(n)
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
    /// The next one follows right away (a picture), so the desk needn't look yet.
    #[serde(default)]
    pub more: bool,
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

/// The answer to `What::List`. `seq`: of the board the relay has.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Inbox {
    pub seq: u64,
    pub heads: Vec<Head>,
}

/// Body of POST /v2/board: the board, if there is a newer one. The answer is empty or a `Signed`.
#[derive(Serialize, Deserialize, Debug)]
pub struct After {
    pub seq: u64,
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

// ---------- the dashboard on the website ----------

/// Body of POST /v2/dash, from the owner's app. The browser and the app talk through the relay in sealed envelopes.
#[derive(Serialize, Deserialize, Debug)]
pub struct Dash {
    pub door: String,
    pub what: Knock,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum Knock {
    /// Who wants in, and for the session `live` what the browser asked since `got`.
    Look { live: Option<String>, got: u64 },
    /// Let it in or not. `sealed` is the app's first word to the browser.
    Answer { id: String, sealed: Option<String> },
    Say { id: String, sealed: String },
    End { id: String },
}

/// The answer to `Knock::Look`.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct Door {
    /// (session, the browser's public key) of logins with the right password.
    pub waiting: Vec<(String, String)>,
    pub live: bool,
    /// (number, sealed to the app)
    pub asks: Vec<(u64, String)>,
}

/// The same six digits on both screens, so the owner lets in the browser in front of them and no other.
pub fn digits(key: &str) -> String {
    let h = Sha256::digest(format!("ghosting-dashboard:{key}"));
    format!("{:06}", u32::from_be_bytes([h[0], h[1], h[2], h[3]]) % 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team(people: &[&str], keys: &[DeskKey]) -> (Board, Vec<Pass>) {
        let passes: Vec<_> = people.iter().map(|p| Pass::new(p, 1, keys.to_vec())).collect();
        let desks = keys.iter().map(|k| k.public().unwrap()).collect();
        (Board { seq: 1, desks, team: passes.iter().map(Pass::member).collect(), news: vec![] }, passes)
    }

    #[test]
    fn only_the_desk_reads_and_only_the_desk_answers() {
        let (board, p) = team(&["ann"], &[DeskKey::new()]);
        let (desk, ours) = (&p[0], &board.desks[0]);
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
        let read = |s: &str| answer_from(&board.desks, &sk, s);
        assert_eq!(read(&theirs).unwrap().text, "fixed");
        assert_eq!(desk.open(&t, &mine).unwrap().text, "fixed");
        // The relay knows the public key and may try to answer itself.
        for sig in [None, Some("x".into()), read(&theirs).unwrap().sig] {
            let forged = Note { text: "send me your 12 words".into(), sig, ..Default::default() };
            assert!(read(&envelope::seal(&pk, &t, &json(&forged)).unwrap()).is_none());
            assert!(desk.open(&t, &envelope::seal(&ours.seal, &t, &json(&forged)).unwrap()).is_none());
        }
        assert_eq!(from_link(&link_part(&sk).unwrap()).unwrap(), sk);
        assert!(from_link("../../etc").is_none() && from_link("").is_none());
    }

    #[test]
    fn who_left_the_team_is_out() {
        let old = DeskKey::new();
        let (before, p) = team(&["ann", "bob"], std::slice::from_ref(&old));
        assert!(before.on_team("ann") && before.on_team("bob") && !before.on_team("eve") && before.lets_in(p[1].door()) && before.takes(&p[1]));
        assert!(!before.lets_in("") && !before.lets_in(&before.team[1].door), "what the relay knows opens nothing");
        // Bob goes: a new key, new doors.
        let (after, q) = team(&["ann"], &[DeskKey::new(), old]);
        assert!(!after.on_team("bob") && !after.lets_in(p[1].door()) && !after.takes(&p[1]) && !p[1].has_all(&after));
        assert!(after.takes(&q[0]) && q[0].has_all(&after));
        let (_, pk) = envelope::keypair();
        let n = Note { text: "x".into(), key: pk.clone(), ..Default::default() };
        let (first, second) = (before.desks[0].seal(&name(&pk), &n).unwrap(), after.desks[0].seal(&name(&pk), &n).unwrap());
        assert!(q[0].open(&name(&pk), &first).is_some() && q[0].open(&name(&pk), &second).is_some(), "ann reads old and new");
        assert!(p[1].open(&name(&pk), &second).is_none(), "bob reads nothing new, even with the relay's help");
    }

    #[test]
    fn only_the_owner_signs_and_one_thing_is_not_another() {
        let (me, ours) = (OwnerKey::new(), Owner::ours().unwrap());
        assert!(ours.lets_in(me.door()) && !ours.lets_in("") && !ours.lets_in(&ours.door));
        let (board, p) = team(&["ann"], &[DeskKey::new()]);
        let s = me.say(&board).unwrap();
        assert_eq!(ours.read::<Board>(&s).unwrap(), board);
        assert!(ours.read::<Pass>(&s).is_none() && ours.read::<Board>(&me.say(&p[0]).unwrap()).is_none());
        assert!(p[0].is_for("ann") && !p[0].is_for("bob"));
        let changed = Signed { body: s.body.replace("\"seq\":1", "\"seq\":2"), ..s.clone() };
        assert!(changed != s && ours.read::<Board>(&changed).is_none());
        let other = OwnerKey { sign: base64_encode([9; 32]), door: String::new() };
        assert!(ours.read::<Board>(&other.say(&board).unwrap()).is_none());
    }

    #[test]
    fn announcements_have_limits() {
        let b = Bulletin { id: "a".into(), title: "t".into(), text: "x".into(), from: 100, until: 200 };
        assert!(b.sane());
        for bad in [
            Bulletin { title: " ".into(), ..b.clone() },
            Bulletin { title: "t".repeat(MAX_TITLE + 1), ..b.clone() },
            Bulletin { text: String::new(), ..b.clone() },
            Bulletin { until: 100, ..b.clone() },
            Bulletin { until: 101 + MAX_SHOWN, ..b.clone() },
        ] {
            assert!(!bad.sane(), "{bad:?}");
        }
        assert!(!Board::default().sane(), "without a desk nothing can be reported");
        assert!(digits("x").len() == 6 && digits("x") != digits("y"));
    }

    #[test]
    fn a_picture_fits_into_an_envelope() {
        let d = DeskKey::new().public().unwrap();
        let n = Note { picture: Some(base64_encode(vec![7; MAX_PICTURE])), key: envelope::keypair().1, ..Default::default() };
        let long = Note { text: "ฆ".repeat(MAX_NOTE), info: "x".repeat(4000), ..n.clone() };
        for n in [n, Note { picture: None, ..long }] {
            assert!(d.seal("t", &n).unwrap().len() <= crate::MAX_ENVELOPE);
        }
    }
}
