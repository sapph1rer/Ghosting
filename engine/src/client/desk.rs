//! Reports of problems from inside the app, and the support desk that answers them. See `proto::desk`, and `team` for who
//! is at the desk.
use super::team::{Live, Order};
use super::Client;
use crate::chat::now;
use crate::envelope;
use crate::net::{Outcome, Req};
use proto::desk::{self, Add, After, Ask, Dash, Desk, Get, Inbox, Knock, Note, Pass, Signed, Thread, What, MAX_NOTE, MAX_PICTURE, MAX_PICTURES};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often to ask for answers, and the desk for new tickets, in case the `Ear` missed something.
/// shortcut: a phone that is locked hears of none until it is opened, change that when somebody has to answer around the clock.
const EVERY: Duration = Duration::from_secs(300);
const DESK_EVERY: Duration = Duration::from_secs(120);
/// While somebody sits at the dashboard.
const DESK_LIVE: Duration = Duration::from_secs(10);
const MAX_REPORTS: usize = 50;
const MAX_INFO: usize = 4000;

/// A report I made. What I wrote stays here; the relay has it only sealed to the desk.
#[derive(Serialize, Deserialize, Clone)]
pub struct Report {
    pub id: String,
    key: String,
    /// Where it was sealed to: an answer has to come from there, or from who took over.
    desk: Desk,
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
    pub(super) to: String,
    /// The newest note.
    n: i64,
}

/// Worth telling the user.
#[derive(Clone, PartialEq, Debug)]
pub enum News {
    Answer(String),
    Ticket(String),
    /// Somebody with the right password waits at the dashboard.
    Login,
    /// Something asked for there waits for a yes.
    Order,
}

/// A connection that hears when there is something new about my reports or at the desk. It carries no identity, like the
/// questions that follow, and closes when dropped.
pub(super) struct Ear {
    names: Vec<String>,
    heard: Arc<AtomicBool>,
    line: tokio::sync::mpsc::UnboundedSender<()>,
}

/// What an answer from the relay belongs to.
pub enum Asked {
    Sent(String),
    Look(String),
    Desk(What),
    Board,
    /// My own, with this number.
    Publish(u64),
    Dash(Knock),
}

pub struct Tickets {
    pub(super) jobs: VecDeque<Asked>,
    busy: bool,
    pub(super) resume: Instant,
    looked: Option<Instant>,
    pub(super) desk_looked: Option<Instant>,
    pub(super) board_looked: Option<Instant>,
    /// The number of the board that the relay has from me.
    pub(super) published: u64,
    /// My other devices were sent the owner's key since the app was started.
    pub(super) shared: bool,
    pub cases: Vec<Case>,
    pub case: Option<OpenCase>,
    pub(super) news: Vec<News>,
    /// Announcements already shown since the app was started.
    pub(super) shown: Vec<String>,
    // The owner's side of the dashboard.
    pub(super) dash_looked: Option<Instant>,
    /// Until when somebody watches the page with the logins.
    pub(super) watched: Option<Instant>,
    /// (session, the browser's key)
    pub logins: Vec<(String, String)>,
    /// Asked for in the browser, waiting for a yes here.
    pub orders: Vec<Order>,
    pub(super) live: Option<Live>,
}

impl Tickets {
    /// Look at the inbox now, whenever that was last done.
    pub fn desk_again(&mut self) {
        self.desk_looked = None;
    }
}

impl Default for Tickets {
    fn default() -> Self {
        Tickets { jobs: VecDeque::new(), busy: false, resume: Instant::now(), looked: None, desk_looked: None, board_looked: None, published: 0, shared: false, cases: vec![], case: None, news: vec![], shown: vec![], dash_looked: None, watched: None, logins: vec![], orders: vec![], live: None }
    }
}

pub(super) fn json(v: &impl Serialize) -> String {
    serde_json::to_string(v).expect("serialize")
}

pub(super) fn random_id() -> String {
    crate::store::random::<16>().iter().map(|b| format!("{b:02x}")).collect()
}

fn ts(hour: i64) -> u64 {
    hour as u64 * 3600
}

/// `after` a moment ago, or never yet.
pub(super) fn due(last: Option<Instant>, every: Duration) -> bool {
    last.is_none_or(|t| t.elapsed() >= every)
}

impl Client {
    // ---------- reporting ----------

    /// A new report, or more about one there is. It is sent as soon as there is a connection.
    pub fn send_report(&mut self, to: Option<&str>, kind: &str, text: &str, info: &str, pictures: &[Vec<u8>]) -> Result<String, String> {
        let Some(d) = self.core.v2.board.desks.first().cloned() else {
            self.tickets.board_looked = None;
            return Err("No connection to the support desk yet. Try again in a moment.".into());
        };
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
                all.insert(0, Report { id: desk::name(&public), key, desk: d.clone(), kind: kind.into(), lines: vec![], last: 0, closed: false, unread: false, gone: false, out: vec![] });
                0
            }
        };
        let r = &mut all[at];
        let key = envelope::public(&r.key).ok_or("damaged")?;
        let first = Note { text: text.into(), kind: r.kind.clone(), info: info.chars().take(MAX_INFO).collect(), key: key.clone(), ..Default::default() };
        let notes = std::iter::once(first).chain(pictures.iter().map(|p| Note { picture: Some(vodozemac::base64_encode(p)), key: key.clone(), ..Default::default() }));
        for n in notes {
            r.out.push(Add { ticket: r.id.clone(), id: random_id(), sealed: d.seal(&r.id, &n)?, more: false });
        }
        r.lines.push(Line { ts: now(), desk: false, text: text.into(), pictures: pictures.len() as u8 });
        (r.closed, r.gone, r.desk) = (false, false, d);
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

    /// What lets this account answer reports, as long as the board says so.
    fn pass(&self) -> Option<&Pass> {
        self.core.v2.pass.as_ref().map(|(_, p)| p).filter(|p| self.core.v2.board.takes(p))
    }

    pub fn is_desk(&self) -> bool {
        self.pass().is_some()
    }

    pub fn look_desk(&mut self) {
        if due(self.tickets.desk_looked, Duration::from_secs(30)) {
            self.tickets.desk_looked = None;
        }
    }

    pub fn open_case(&mut self, id: Option<&str>) {
        self.tickets.case = id.map(|id| OpenCase { id: id.into(), notes: vec![], loaded: false, to: String::new(), n: 0 });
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
        let (mine, theirs) = self.pass().and_then(|p| p.answer(&c.id, &c.to, text)).ok_or("damaged")?;
        self.ask_desk(What::Answer { ticket: c.id.clone(), id: random_id(), mine, theirs });
        Ok(())
    }

    pub fn close_case(&mut self, id: &str, closed: bool) {
        self.ask_desk(What::Close { ticket: id.into(), closed });
    }

    pub fn delete_case(&mut self, id: &str) {
        self.ask_desk(What::Delete { ticket: id.into() });
    }

    pub(super) fn ask_desk(&mut self, what: What) {
        self.ask(Asked::Desk(what));
    }

    pub(super) fn ask(&mut self, what: Asked) {
        self.tickets.jobs.push_back(what);
        self.tickets.resume = Instant::now();
    }

    // ---------- to and from the relay ----------

    /// Listens for whatever there is to hear about now.
    fn listen(&mut self) {
        let all = &self.core.v2.tickets;
        // The relay doesn't know a report that is still to be sent.
        if all.iter().any(Report::waiting) {
            return;
        }
        let owner = self.core.v2.owned.as_ref().map(|o| o.key.door());
        let doors = owner.into_iter().chain(self.pass().map(Pass::door)).map(String::from);
        let names: Vec<String> = doors.chain(all.iter().filter(|r| !r.gone && !r.closed).map(|r| r.id.clone())).collect();
        if self.ear.as_ref().map_or(&[][..], |e| &e.names) == names {
            return;
        }
        self.ear = None;
        if names.is_empty() {
            return;
        }
        let heard = Arc::new(AtomicBool::new(false));
        let (h, notify) = (heard.clone(), self.notify.clone());
        let wake = Arc::new(move || {
            h.store(true, Ordering::Relaxed);
            notify();
        });
        self.ear = crate::net::watch(&self.core.server, self.core.v2.proxy.as_deref(), json(&names), wake).map(|line| Ear { names, heard, line });
    }

    /// Is it still alive? If it is waiting to connect again: now.
    pub(super) fn poke_ear(&self) {
        if let Some(e) = &self.ear {
            let _ = e.line.send(());
        }
    }

    /// One thing at a time, after the state is on disk.
    pub(super) fn tend_tickets(&mut self) {
        if !self.online || self.tickets.busy || Instant::now() < self.tickets.resume {
            return;
        }
        self.listen();
        if self.ear.as_ref().is_some_and(|e| e.heard.swap(false, Ordering::Relaxed)) {
            let t = &mut self.tickets;
            (t.looked, t.desk_looked, t.dash_looked) = (None, None, None);
        }
        self.tend_team();
        let is_desk = self.is_desk();
        let t = &mut self.tickets;
        if std::mem::take(&mut self.core.want_board) {
            t.board_looked = None;
        }
        if due(t.board_looked, EVERY) {
            t.board_looked = Some(Instant::now());
            t.jobs.push_front(Asked::Board);
        }
        let all = &self.core.v2.tickets;
        if due(t.looked, EVERY) {
            t.looked = Some(Instant::now());
            t.jobs.extend(all.iter().filter(|r| !r.gone && !r.closed && !r.waiting()).map(|r| Asked::Look(r.id.clone())));
        }
        if is_desk && due(t.desk_looked, if t.live.is_some() { DESK_LIVE } else { DESK_EVERY }) {
            t.desk_looked = Some(Instant::now());
            t.jobs.push_back(Asked::Desk(What::List));
        }
        let (asked, path, body) = if let Some(r) = all.iter().find(|r| r.waiting()) {
            (Asked::Sent(r.id.clone()), "ticket/add", json(&Add { more: r.out.len() > 1, ..r.out[0].clone() }))
        } else {
            match t.jobs.pop_front() {
                Some(Asked::Look(id)) => {
                    let after = all.iter().find(|r| r.id == id).map_or(0, |r| r.last);
                    (Asked::Look(id.clone()), "ticket/get", json(&Get { ticket: id, after }))
                }
                Some(Asked::Desk(what)) => {
                    let Some((_, p)) = &self.core.v2.pass else { return };
                    (Asked::Desk(what.clone()), "desk", json(&Ask { door: p.door().into(), what }))
                }
                Some(Asked::Board) => (Asked::Board, "board", json(&After { seq: self.core.v2.board.seq })),
                Some(Asked::Publish(_)) => {
                    let b = &self.core.v2.board;
                    let Some(s) = self.core.v2.owned.as_ref().and_then(|o| o.key.say(b)) else { return };
                    (Asked::Publish(b.seq), "board/put", json(&s))
                }
                Some(Asked::Dash(what)) => {
                    let Some(o) = &self.core.v2.owned else { return };
                    (Asked::Dash(what.clone()), "dash", json(&Dash { door: o.key.door().into(), what }))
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
                let newer = &self.core.v2.board.desks;
                let Some(r) = self.core.v2.tickets.iter_mut().find(|r| r.id == id) else { return };
                match got.map(|b| serde_json::from_str::<Thread>(&b)) {
                    Ok(Ok(t)) => {
                        let before = r.lines.len();
                        for k in &t.notes {
                            r.last = r.last.max(k.n);
                            let desks = std::iter::once(&r.desk).chain(newer.iter().take_while(|d| **d != r.desk));
                            if let Some(n) = desk::answer_from(desks, &r.key, &k.sealed) {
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
            Asked::Desk(what) => {
                self.desk_answer(what, got);
                self.dash_stale();
            }
            Asked::Board => {
                if let Some(s) = got.ok().and_then(|b| serde_json::from_str::<Signed>(&b).ok()) {
                    self.take_board(&s);
                }
            }
            Asked::Publish(seq) => match got {
                Ok(_) => self.tickets.published = seq,
                // The relay has one just as new or newer: maybe from another device of mine.
                Err(Outcome::Never) => {
                    self.tickets.published = seq;
                    self.tickets.board_looked = None;
                }
                Err(_) => self.tickets.resume = Instant::now() + Duration::from_secs(15),
            },
            Asked::Dash(what) => self.dash_answer(what, got),
        }
    }

    fn desk_answer(&mut self, what: What, got: Result<String, Outcome>) {
        let Some(k) = self.pass().cloned() else { return };
        let body = match got {
            Ok(b) => b,
            // Nobody asked for the list just now.
            Err(e) if matches!(what, What::List) => {
                // The door is shut: the board I have is out of date.
                self.core.want_board |= e == Outcome::Never;
                return;
            }
            Err(e) => {
                self.tell(if e == Outcome::Later { "No longer available" } else { "That didn't work. Try again." });
                return;
            }
        };
        match what {
            What::List => {
                let Ok(Inbox { seq, heads }) = serde_json::from_str::<Inbox>(&body) else { return };
                let mut junk = vec![];
                self.tickets.cases = heads.into_iter().filter_map(|h| {
                    let Some(n) = k.open(&h.ticket, &h.first) else {
                        junk.push(h.ticket);
                        return None;
                    };
                    Some(Case { id: h.ticket, kind: n.kind, text: n.text, web: h.web, closed: h.closed, answered: h.answered, ts: ts(h.hour), n: h.n })
                }).collect();
                // Nobody can read these, and enough of them would push the real ones out of the list. Only when I have all
                // keys there are, or a report sealed to one that is on its way to me would be lost.
                let sure = seq == self.core.v2.board.seq && k.has_all(&self.core.v2.board);
                junk.iter().filter(|_| sure).for_each(|t| self.delete_case(t));
                // More was written in the one that is open.
                let open = self.tickets.case.as_ref().filter(|c| c.loaded && self.tickets.cases.iter().any(|h| h.id == c.id && h.n > c.n));
                if let Some(ticket) = open.map(|c| c.id.clone()) {
                    self.ask_desk(What::Get { ticket });
                }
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
                c.n = t.notes.iter().map(|k| k.n).max().unwrap_or(0);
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
