//! Reports of problems from inside the app, and the support desk that answers them. See `proto::desk`.
use super::Client;
use crate::chat::now;
use crate::envelope;
use crate::net::{Outcome, Req};
use proto::desk::{self, Add, Ask, Desk, DeskKey, Get, Head, Note, Thread, What, MAX_NOTE, MAX_PICTURE, MAX_PICTURES};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How often to ask for answers, and the desk for new tickets, while nobody is looking.
/// shortcut: asking instead of being told, fine for a few tickets a day; a phone that is locked hears of none until it is opened.
const EVERY: Duration = Duration::from_secs(300);
const DESK_EVERY: Duration = Duration::from_secs(120);
const MAX_REPORTS: usize = 50;
const MAX_INFO: usize = 4000;

/// A report I made. What I wrote stays here; the relay has it only sealed to the desk.
#[derive(Serialize, Deserialize, Clone)]
pub struct Report {
    pub id: String,
    key: String,
    pub kind: String,
    pub lines: Vec<Line>,
    /// The newest answer I have.
    last: i64,
    pub closed: bool,
    pub unread: bool,
    /// The relay has deleted it.
    gone: bool,
    /// Still to be sent, sealed.
    out: Vec<Add>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Line {
    pub ts: u64,
    pub desk: bool,
    pub text: String,
    /// How many pictures went along.
    pub pictures: u8,
}

impl Report {
    pub fn waiting(&self) -> bool {
        !self.out.is_empty()
    }

    pub fn title(&self) -> &str {
        self.lines.first().map_or("", |l| &l.text)
    }
}

/// A ticket in the desk's list.
#[derive(Clone)]
pub struct Case {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub web: bool,
    pub closed: bool,
    pub answered: bool,
    pub ts: u64,
    n: i64,
}

#[derive(Clone)]
pub struct CaseNote {
    pub ts: u64,
    pub desk: bool,
    pub text: String,
    pub info: String,
    pub picture: Option<Vec<u8>>,
}

/// The ticket the desk is looking at.
#[derive(Clone)]
pub struct OpenCase {
    pub id: String,
    pub notes: Vec<CaseNote>,
    pub loaded: bool,
    to: String,
}

/// Worth telling the user.
#[derive(Clone, PartialEq, Debug)]
pub enum News {
    Answer(String),
    Ticket(String),
}

/// What an answer from the relay belongs to.
pub enum Asked {
    Sent(String),
    Look(String),
    Desk(What),
}

pub struct Tickets {
    jobs: VecDeque<Asked>,
    busy: bool,
    resume: Instant,
    looked: Option<Instant>,
    desk_looked: Option<Instant>,
    pub cases: Vec<Case>,
    pub case: Option<OpenCase>,
    news: Vec<News>,
}

impl Default for Tickets {
    fn default() -> Self {
        Tickets { jobs: VecDeque::new(), busy: false, resume: Instant::now(), looked: None, desk_looked: None, cases: vec![], case: None, news: vec![] }
    }
}

fn json(v: &impl Serialize) -> String {
    serde_json::to_string(v).expect("serialize")
}

fn random_id() -> String {
    crate::store::random::<16>().iter().map(|b| format!("{b:02x}")).collect()
}

fn ts(hour: i64) -> u64 {
    hour as u64 * 3600
}

/// `after` a moment ago, or never yet.
fn due(last: Option<Instant>, every: Duration) -> bool {
    last.is_none_or(|t| t.elapsed() >= every)
}

impl Client {
    // ---------- reporting ----------

    /// A new report, or more about one there is. It is sent as soon as there is a connection.
    pub fn send_report(&mut self, to: Option<&str>, kind: &str, text: &str, info: &str, pictures: &[Vec<u8>]) -> Result<String, String> {
        let d = Desk::ours().ok_or("This version can't send reports")?;
        let text = text.trim();
        if text.is_empty() {
            return Err("Write what happened first".into());
        }
        if text.chars().count() > MAX_NOTE {
            return Err("the message is too long".into());
        }
        if pictures.len() > MAX_PICTURES || pictures.iter().any(|p| p.len() > MAX_PICTURE) {
            return Err("These pictures are too big".into());
        }
        let all = &mut self.core.v2.tickets;
        let at = match to {
            Some(id) => all.iter().position(|r| r.id == id).ok_or("No longer available")?,
            None if all.len() >= MAX_REPORTS => return Err("Delete an old report first".into()),
            None => {
                let (key, public) = envelope::keypair();
                all.insert(0, Report { id: desk::name(&public), key, kind: kind.into(), lines: vec![], last: 0, closed: false, unread: false, gone: false, out: vec![] });
                0
            }
        };
        let r = &mut all[at];
        let key = envelope::public(&r.key).ok_or("damaged")?;
        let first = Note { text: text.into(), kind: r.kind.clone(), info: info.chars().take(MAX_INFO).collect(), key: key.clone(), ..Default::default() };
        let notes = std::iter::once(first).chain(pictures.iter().map(|p| Note { picture: Some(vodozemac::base64_encode(p)), key: key.clone(), ..Default::default() }));
        for n in notes {
            r.out.push(Add { ticket: r.id.clone(), id: random_id(), sealed: d.seal(&r.id, &n)? });
        }
        r.lines.push(Line { ts: now(), desk: false, text: text.into(), pictures: pictures.len() as u8 });
        (r.closed, r.gone) = (false, false);
        let id = r.id.clone();
        self.core.dirty = true;
        self.tickets.resume = Instant::now();
        Ok(id)
    }

    /// Somebody looks at their reports: ask for answers now.
    pub fn look_reports(&mut self) {
        if due(self.tickets.looked, Duration::from_secs(10)) {
            self.tickets.looked = None;
        }
    }

    pub fn read_report(&mut self, id: &str) {
        if let Some(r) = self.core.v2.tickets.iter_mut().find(|r| r.id == id && r.unread) {
            r.unread = false;
            self.core.dirty = true;
        }
    }

    /// Only here: the desk keeps its side until it expires.
    pub fn forget_report(&mut self, id: &str) {
        self.core.v2.tickets.retain(|r| r.id != id);
        self.core.dirty = true;
    }

    pub fn take_news(&mut self) -> Vec<News> {
        std::mem::take(&mut self.tickets.news)
    }

    // ---------- the desk ----------

    /// Makes this account the desk, once. Gives the public half, which has to be built into the apps and the relay.
    pub fn found_desk(&mut self) -> Option<String> {
        if self.core.v2.desk.is_none() {
            self.core.v2.desk = Some(DeskKey::new());
            self.core.share_desk();
            self.core.dirty = true;
        }
        self.core.v2.desk.as_ref()?.public().map(|p| json(&p))
    }

    pub fn look_desk(&mut self) {
        if due(self.tickets.desk_looked, Duration::from_secs(30)) {
            self.tickets.desk_looked = None;
        }
    }

    pub fn open_case(&mut self, id: Option<&str>) {
        self.tickets.case = id.map(|id| OpenCase { id: id.into(), notes: vec![], loaded: false, to: String::new() });
        if let Some(id) = id {
            self.ask_desk(What::Get { ticket: id.into() });
        }
    }

    pub fn answer_case(&mut self, text: &str) -> Result<(), String> {
        let text = text.trim();
        let c = self.tickets.case.as_ref().filter(|c| c.loaded).ok_or("No longer available")?;
        if text.is_empty() || text.chars().count() > MAX_NOTE {
            return Err("the message is too long".into());
        }
        let (mine, theirs) = self.core.v2.desk.as_ref().and_then(|d| d.answer(&c.id, &c.to, text)).ok_or("damaged")?;
        self.ask_desk(What::Answer { ticket: c.id.clone(), id: random_id(), mine, theirs });
        Ok(())
    }

    pub fn close_case(&mut self, id: &str, closed: bool) {
        self.ask_desk(What::Close { ticket: id.into(), closed });
    }

    pub fn delete_case(&mut self, id: &str) {
        self.ask_desk(What::Delete { ticket: id.into() });
    }

    fn ask_desk(&mut self, what: What) {
        self.tickets.jobs.push_back(Asked::Desk(what));
        self.tickets.resume = Instant::now();
    }

    // ---------- to and from the relay ----------

    /// One thing at a time, after the state is on disk.
    pub(super) fn tend_tickets(&mut self) {
        let t = &mut self.tickets;
        if !self.online || t.busy || Instant::now() < t.resume {
            return;
        }
        let all = &self.core.v2.tickets;
        if due(t.looked, EVERY) {
            t.looked = Some(Instant::now());
            t.jobs.extend(all.iter().filter(|r| !r.gone && !r.closed && !r.waiting()).map(|r| Asked::Look(r.id.clone())));
        }
        if self.core.v2.desk.is_some() && due(t.desk_looked, DESK_EVERY) {
            t.desk_looked = Some(Instant::now());
            t.jobs.push_back(Asked::Desk(What::List));
        }
        let (asked, path, body) = if let Some(r) = all.iter().find(|r| r.waiting()) {
            (Asked::Sent(r.id.clone()), "ticket/add", json(&r.out[0]))
        } else {
            match t.jobs.pop_front() {
                Some(Asked::Look(id)) => {
                    let after = all.iter().find(|r| r.id == id).map_or(0, |r| r.last);
                    (Asked::Look(id.clone()), "ticket/get", json(&Get { ticket: id, after }))
                }
                Some(Asked::Desk(what)) => {
                    let Some(k) = &self.core.v2.desk else { return };
                    (Asked::Desk(what.clone()), "desk", json(&Ask { door: k.door().into(), what }))
                }
                _ => return,
            }
        };
        t.busy = self.net.http.send(Req::Post { asked, path, body }).is_ok();
    }

    /// `got`: the body, or why there is none.
    pub(super) fn ticket_answer(&mut self, asked: Asked, got: Result<String, Outcome>) {
        self.tickets.busy = false;
        let wait = match got {
            Err(Outcome::Offline) => 15,
            Err(Outcome::Later) if matches!(asked, Asked::Sent(_)) => 300,
            _ => 0,
        };
        self.tickets.resume = Instant::now() + Duration::from_secs(wait);
        match asked {
            Asked::Sent(id) => {
                let Some(r) = self.core.v2.tickets.iter_mut().find(|r| r.id == id && r.waiting()) else { return };
                match got {
                    Ok(_) => drop(r.out.remove(0)),
                    Err(Outcome::Never) => {
                        r.out.clear();
                        self.core.notice = Some("The report couldn't be sent".into());
                    }
                    Err(_) => return,
                }
                self.core.dirty = true;
            }
            Asked::Look(id) => {
                let Some(r) = self.core.v2.tickets.iter_mut().find(|r| r.id == id) else { return };
                match got.map(|b| serde_json::from_str::<Thread>(&b)) {
                    Ok(Ok(t)) => {
                        let before = r.lines.len();
                        for k in &t.notes {
                            r.last = r.last.max(k.n);
                            if let Some(n) = Desk::ours().and_then(|d| d.open(&r.key, &k.sealed)) {
                                r.lines.push(Line { ts: ts(k.hour), desk: true, text: n.text, pictures: 0 });
                            }
                        }
                        if r.lines.len() > before {
                            r.unread = true;
                            self.tickets.news.push(News::Answer(id));
                        }
                        self.core.dirty |= !t.notes.is_empty() || r.closed != t.closed;
                        r.closed = t.closed;
                    }
                    Err(Outcome::Later) => {
                        (r.gone, r.closed) = (true, true);
                        self.core.dirty = true;
                    }
                    _ => {}
                }
            }
            Asked::Desk(what) => self.desk_answer(what, got),
        }
    }

    fn desk_answer(&mut self, what: What, got: Result<String, Outcome>) {
        let Some(k) = self.core.v2.desk.clone() else { return };
        let body = match got {
            Ok(b) => b,
            // Nobody asked for the list just now.
            Err(_) if matches!(what, What::List) => return,
            Err(e) => {
                self.core.notice = Some(if e == Outcome::Later { "No longer available" } else { "That didn't work. Try again." }.into());
                return;
            }
        };
        match what {
            What::List => {
                let Ok(heads) = serde_json::from_str::<Vec<Head>>(&body) else { return };
                let mut junk = vec![];
                self.tickets.cases = heads.into_iter().filter_map(|h| {
                    let Some(n) = k.open(&h.ticket, &h.first) else {
                        junk.push(h.ticket);
                        return None;
                    };
                    Some(Case { id: h.ticket, kind: n.kind, text: n.text, web: h.web, closed: h.closed, answered: h.answered, ts: ts(h.hour), n: h.n })
                }).collect();
                // Nobody can read these, and enough of them would push the real ones out of the list.
                junk.iter().for_each(|t| self.delete_case(t));
                let seen = self.core.v2.desk_seen;
                let new: Vec<_> = self.tickets.cases.iter().filter(|c| c.n > seen && !c.answered).map(|c| News::Ticket(c.text.clone())).collect();
                self.tickets.news.extend(new);
                let newest = self.tickets.cases.iter().map(|c| c.n).max().unwrap_or(0);
                if newest > seen {
                    self.core.v2.desk_seen = newest;
                    self.core.dirty = true;
                }
            }
            What::Get { ticket } => {
                let (Ok(t), Some(c)) = (serde_json::from_str::<Thread>(&body), self.tickets.case.as_mut().filter(|c| c.id == ticket)) else { return };
                let notes: Vec<_> = t.notes.iter().filter_map(|n| Some((n, k.open(&ticket, &n.sealed)?))).collect();
                c.to = notes.iter().map(|(_, n)| &n.key).find(|k| !k.is_empty()).cloned().unwrap_or_default();
                c.notes = notes.into_iter().map(|(k, n)| CaseNote {
                    ts: ts(k.hour),
                    desk: n.sig.is_some(),
                    text: n.text,
                    info: n.info,
                    picture: n.picture.and_then(|p| vodozemac::base64_decode(p).ok()),
                }).collect();
                c.loaded = true;
            }
            What::Answer { ticket, .. } => {
                self.ask_desk(What::Get { ticket });
                self.tickets.desk_looked = None;
            }
            What::Close { .. } => self.tickets.desk_looked = None,
            What::Delete { ticket } => {
                self.tickets.cases.retain(|c| c.id != ticket);
                if self.tickets.case.as_ref().is_some_and(|c| c.id == ticket) {
                    self.tickets.case = None;
                }
            }
        }
    }
}
