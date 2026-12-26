//! Who is at the support desk, what is announced to everybody, and the owner's side of the dashboard on the website.
//! The dashboard has no power of its own. The browser asks, through sealed envelopes; this app opens the reports for it,
//! and whatever changes the team or speaks to everybody happens only after a yes here.
use super::desk::{due, json, random_id, Asked, News, OpenCase};
use super::Client;
use crate::chat::{now, short_id, valid_id};
use crate::envelope;
use crate::net::Outcome;
use proto::desk::{self, Board, Bulletin, DeskKey, Door, Knock, Member, Owner, OwnerKey, Pass, Signed, MAX_BULLETINS, MAX_DESKS, MAX_TEAM};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// How often to look for logins: while nobody expects one, and while the dashboard is in use.
const DASH_EVERY: Duration = Duration::from_secs(60);
const DASH_LIVE: Duration = Duration::from_millis(1500);
/// What an envelope between browser and app is for, so one direction can't be played back as the other.
const TO_BROWSER: &str = "dashboard-browser";
const TO_APP: &str = "dashboard-app";
/// Texts in one view, in bytes; they have to fit into an envelope.
const MAX_VIEW: usize = 400_000;
const MAX_ORDERS: usize = 10;

/// What only the owner has. All of my devices know it.
#[derive(Serialize, Deserialize, Clone)]
pub struct Owned {
    pub(super) key: OwnerKey,
    /// Of the board it goes with.
    pub(crate) seq: u64,
    /// The desk's, newest first.
    keys: Vec<DeskKey>,
    /// Accounts, mine first.
    pub team: Vec<String>,
}

/// What the browser asked for and only a yes in the app makes true.
#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    Grant(String),
    Revoke(String),
    Announce(Bulletin),
}

/// The dashboard this device let in.
pub struct Live {
    id: String,
    browser: String,
    /// Mine, for this session alone.
    key: String,
    /// The last thing the browser asked.
    got: u64,
    /// What it sees may have changed since `sent`.
    stale: bool,
    sent: String,
    /// The pictures of this ticket are on their way: how many notes were looked at.
    pictures: (String, usize),
    flash: (u32, String),
}

/// Texts of the browser. What it sends is checked like anything else from outside.
#[derive(Deserialize)]
struct Said {
    /// Goes up with each one, so nothing is done twice.
    n: u64,
    ask: Wish,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Wish {
    Open(String),
    Shut,
    /// The page was loaded anew and has nothing to show.
    Again,
    Answer { ticket: String, text: String },
    Close { ticket: String, closed: bool },
    Delete(String),
    Grant(String),
    Revoke(String),
    Announce { title: String, text: String, from: u64, until: u64 },
    Cancel(String),
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Word<'a> {
    Hello { key: &'a str },
    View(View<'a>),
    Picture { ticket: &'a str, at: usize, data: String },
}

#[derive(Serialize)]
struct View<'a> {
    cases: Vec<CaseView<'a>>,
    case: Option<OpenView<'a>>,
    team: Vec<Person>,
    news: &'a [Bulletin],
    orders: Vec<OrderView<'a>>,
    flash: &'a (u32, String),
}

#[derive(Serialize)]
struct CaseView<'a> {
    id: &'a str,
    kind: &'a str,
    text: String,
    web: bool,
    closed: bool,
    answered: bool,
    ts: u64,
}

#[derive(Serialize)]
struct OpenView<'a> {
    id: &'a str,
    loaded: bool,
    /// How many of the first notes didn't fit.
    cut: usize,
    notes: Vec<NoteView<'a>>,
}

#[derive(Serialize)]
struct NoteView<'a> {
    at: usize,
    ts: u64,
    desk: bool,
    text: &'a str,
    info: &'a str,
    picture: bool,
}

#[derive(Serialize)]
struct Person {
    id: String,
    name: String,
    me: bool,
}

#[derive(Serialize)]
struct OrderView<'a> {
    what: &'static str,
    text: &'a str,
}

impl Client {
    // ---------- the board ----------

    pub(super) fn take_board(&mut self, s: &Signed) {
        let v = &mut self.core.v2;
        let Some(b) = Owner::ours().and_then(|o| o.read::<Board>(s)).filter(|b| b.sane() && b.seq > v.board.seq) else { return };
        v.hushed.retain(|id| b.news.iter().any(|n| n.id == *id));
        // Not on the team any more.
        if v.pass.as_ref().is_some_and(|(_, p)| p.seq <= b.seq && !b.takes(p)) {
            v.pass = None;
            (self.tickets.cases, self.tickets.case) = (vec![], None);
        }
        v.board = b;
        self.core.dirty = true;
        self.dash_stale();
    }

    /// Marked as part of the team, as the owner signed it.
    pub fn on_team(&self, account: &str) -> bool {
        self.core.on_team(account)
    }

    /// What the owner has to tell everybody now, until `seen`.
    pub fn announcement(&self) -> Option<&Bulletin> {
        let t = now();
        self.core.v2.board.news.iter().find(|b| (b.from..b.until).contains(&t) && !self.core.v2.hushed.contains(&b.id) && !self.tickets.shown.contains(&b.id))
    }

    /// `forever`: not after the next start either.
    pub fn seen(&mut self, id: &str, forever: bool) {
        self.tickets.shown.push(id.into());
        if forever {
            self.core.v2.hushed.push(id.into());
            self.core.dirty = true;
        }
    }

    // ---------- the owner ----------

    pub fn is_owner(&self) -> bool {
        self.core.v2.owned.is_some()
    }

    /// Makes this account the owner, once. Gives the public half, which has to be built into the apps and the relay.
    pub fn found_desk(&mut self) -> Option<String> {
        if self.core.v2.owned.is_none() {
            let me = self.core.me.clone()?;
            self.core.v2.owned = Some(Owned { key: OwnerKey::new(), seq: self.core.v2.board.seq, keys: vec![DeskKey::new()], team: vec![me] });
            self.sign_board(|_| {}, true);
        }
        self.core.v2.owned.as_ref()?.key.public().map(|p| json(&p))
    }

    /// Changes the board and signs it. `passes`: everybody on the team gets a new one, and who isn't has none that counts.
    fn sign_board(&mut self, change: impl FnOnce(&mut Board), passes: bool) {
        let Some(mut o) = self.core.v2.owned.clone() else { return };
        let mut b = self.core.v2.board.clone();
        b.seq = b.seq.max(o.seq) + 1;
        b.desks = o.keys.iter().filter_map(DeskKey::public).collect();
        b.news.retain(|n| n.until > now());
        let mut out: Vec<(String, Pass)> = vec![];
        if passes {
            out = o.team.iter().map(|id| (id.clone(), Pass::new(id, b.seq, o.keys.clone()))).collect();
            b.team = out.iter().map(|(_, p)| p.member()).collect::<Vec<Member>>();
        }
        change(&mut b);
        o.seq = b.seq;
        for (id, p) in out {
            let Some(s) = o.key.say(&p) else { continue };
            if self.core.me.as_ref() == Some(&id) { self.core.v2.pass = Some((s, p)) } else { self.core.give_pass(&id, s) }
        }
        (self.core.v2.board, self.core.v2.owned) = (b, Some(o));
        self.core.share_desk();
        self.core.dirty = true;
        self.tickets.resume = Instant::now();
        self.dash_stale();
    }

    /// A yes in the app.
    pub fn confirm(&mut self, order: &Order) {
        self.refuse(order);
        let Some(o) = &mut self.core.v2.owned else { return };
        match order {
            Order::Grant(id) => {
                if !o.team.contains(id) {
                    o.team.push(id.clone());
                    self.sign_board(|_| {}, true);
                }
            }
            Order::Revoke(id) => {
                o.team.retain(|t| t != id);
                // What is written from now on is sealed to a key they never had.
                o.keys.insert(0, DeskKey::new());
                o.keys.truncate(MAX_DESKS);
                self.sign_board(|_| {}, true);
            }
            Order::Announce(n) => {
                let n = n.clone();
                self.sign_board(|b| b.news.push(n), false);
            }
        }
    }

    pub fn refuse(&mut self, order: &Order) {
        self.tickets.orders.retain(|o| o != order);
        self.dash_stale();
    }

    /// For the user: in the browser if that is where they are.
    pub(super) fn tell(&mut self, text: &str) {
        match &mut self.tickets.live {
            Some(l) => {
                l.flash = (l.flash.0.wrapping_add(1), text.into());
                l.stale = true;
            }
            None => self.core.notice = Some(text.into()),
        }
    }

    // ---------- the dashboard ----------

    /// Somebody looks at the page with the logins.
    pub fn look_dash(&mut self) {
        self.tickets.watched = Some(Instant::now());
    }

    /// The dashboard is open in a browser this device let in.
    pub fn dash_live(&self) -> bool {
        self.tickets.live.is_some()
    }

    pub(super) fn dash_stale(&mut self) {
        if let Some(l) = &mut self.tickets.live {
            l.stale = true;
        }
    }

    /// The browser that shows the same six digits is let in.
    pub fn let_in(&mut self, id: &str) {
        let Some((id, browser)) = self.tickets.logins.iter().find(|l| l.0 == id).cloned() else { return };
        let (key, public) = envelope::keypair();
        let Ok(sealed) = envelope::seal(&browser, TO_BROWSER, json(&Word::Hello { key: &public }).as_bytes()) else { return };
        self.tickets.logins.clear();
        self.tickets.orders.clear();
        self.tickets.live = Some(Live { id: id.clone(), browser, key, got: 0, stale: true, sent: String::new(), pictures: (String::new(), 0), flash: (0, String::new()) });
        self.tickets.desk_looked = None;
        self.ask(Asked::Dash(Knock::Answer { id, sealed: Some(sealed) }));
    }

    pub fn keep_out(&mut self, id: &str) {
        self.tickets.logins.retain(|l| l.0 != id);
        self.ask(Asked::Dash(Knock::Answer { id: id.into(), sealed: None }));
    }

    pub fn end_dash(&mut self) {
        self.tickets.orders.clear();
        if let Some(l) = self.tickets.live.take() {
            self.ask(Asked::Dash(Knock::End { id: l.id }));
        }
    }

    pub(super) fn tend_team(&mut self) {
        if !self.is_owner() {
            return;
        }
        // One that ran a version from before all this threw it away the first time.
        if !std::mem::replace(&mut self.tickets.shared, true) {
            self.core.share_desk();
        }
        let t = &mut self.tickets;
        if t.published < self.core.v2.board.seq && !t.jobs.iter().any(|j| matches!(j, Asked::Publish(_))) {
            t.jobs.push_front(Asked::Publish(self.core.v2.board.seq));
        }
        let watched = t.watched.is_some_and(|w| w.elapsed() < Duration::from_secs(5));
        if due(t.dash_looked, if t.live.is_some() || watched { DASH_LIVE } else { DASH_EVERY }) {
            t.dash_looked = Some(Instant::now());
            let live = t.live.as_ref().map(|l| l.id.clone());
            t.jobs.push_back(Asked::Dash(Knock::Look { live, got: t.live.as_ref().map_or(0, |l| l.got) }));
        }
        if t.live.as_ref().is_some_and(|l| l.stale) {
            self.show_dash();
        }
    }

    fn say_dash(&mut self, w: &str) {
        let Some(l) = &self.tickets.live else { return };
        if let Ok(sealed) = envelope::seal(&l.browser, TO_BROWSER, w.as_bytes()) {
            let id = l.id.clone();
            self.ask(Asked::Dash(Knock::Say { id, sealed }));
        }
    }

    /// Sends what the browser should show, if that has changed.
    fn show_dash(&mut self) {
        let Some(l) = &self.tickets.live else { return };
        let t = &self.tickets;
        let head = |s: &str| s.chars().take(200).collect::<String>();
        let cases = t.cases.iter().map(|c| CaseView { id: &c.id, kind: &c.kind, text: head(&c.text), web: c.web, closed: c.closed, answered: c.answered, ts: c.ts }).collect();
        let case = t.case.as_ref().map(|c: &OpenCase| {
            // The newest that fit. shortcut: the browser can't ask for the rest, the inbox in the app shows all.
            let mut left = MAX_VIEW;
            let cut = c.notes.iter().rposition(|n| {
                let size = n.text.len() + n.info.len();
                let full = size > left;
                left = left.saturating_sub(size);
                full
            }).map_or(0, |i| i + 1);
            let notes = c.notes.iter().enumerate().skip(cut).map(|(at, n)| NoteView { at, ts: n.ts, desk: n.desk, text: &n.text, info: &n.info, picture: n.picture.is_some() }).collect();
            OpenView { id: &c.id, loaded: c.loaded, cut, notes }
        });
        let me = self.core.me.as_deref().unwrap_or_default();
        let person = |id: &String| Person { id: id.clone(), name: if id == me { short_id(id) } else { self.core.name_of(id) }, me: id == me };
        let orders = t.orders.iter().map(|o| match o {
            Order::Grant(id) => OrderView { what: "grant", text: id },
            Order::Revoke(id) => OrderView { what: "revoke", text: id },
            Order::Announce(b) => OrderView { what: "announce", text: &b.title },
        }).collect();
        let team = self.core.v2.owned.as_ref().map_or(vec![], |o| o.team.iter().map(person).collect());
        let view = json(&Word::View(View { cases, case, team, news: &self.core.v2.board.news, orders, flash: &l.flash }));
        // Each picture goes once, after the words.
        let mut pictures = vec![];
        let mut done = l.pictures.clone();
        if let Some(c) = t.case.as_ref().filter(|c| c.loaded) {
            if done.0 != c.id {
                done = (c.id.clone(), 0);
            }
            for (at, n) in c.notes.iter().enumerate().skip(done.1) {
                if let Some(p) = &n.picture {
                    pictures.push(json(&Word::Picture { ticket: &c.id, at, data: vodozemac::base64_encode(p) }));
                }
            }
            done.1 = c.notes.len();
        } else {
            done = (String::new(), 0);
        }
        let changed = view != l.sent;
        if let Some(l) = &mut self.tickets.live {
            (l.stale, l.pictures) = (false, done);
        }
        if changed {
            self.say_dash(&view);
            if let Some(l) = &mut self.tickets.live {
                l.sent = view;
            }
        }
        pictures.iter().for_each(|p| self.say_dash(p));
    }

    pub(super) fn dash_answer(&mut self, what: Knock, got: Result<String, Outcome>) {
        let live = |s: &Self, id: &str| s.tickets.live.as_ref().is_some_and(|l| l.id == id);
        match (what, got) {
            (Knock::Look { live: asked, .. }, Ok(body)) => {
                let Ok(d) = serde_json::from_str::<Door>(&body) else { return };
                if d.waiting.iter().any(|w| !self.tickets.logins.contains(w)) {
                    self.tickets.news.push(News::Login);
                }
                self.tickets.logins = d.waiting;
                if !asked.is_some_and(|id| live(self, &id)) {
                    return;
                }
                if !d.live {
                    // Left, or idle for too long.
                    self.tickets.live = None;
                    self.tickets.orders.clear();
                    return;
                }
                for (n, sealed) in d.asks {
                    let Some(l) = self.tickets.live.as_mut().filter(|l| n > l.got) else { continue };
                    l.got = n;
                    let said = envelope::open(&l.key, TO_APP, &sealed).and_then(|b| serde_json::from_slice::<Said>(&b).ok());
                    if let Some(s) = said.filter(|s| s.n == n) {
                        self.wish(s.ask);
                    }
                }
            }
            // It gave up waiting, or the relay was started again.
            (Knock::Answer { id, sealed: Some(_) }, Err(Outcome::Later)) if live(self, &id) => {
                self.tickets.live = None;
                self.core.notice = Some("That login is over. Try again.".into());
            }
            _ => {}
        }
    }

    fn dash_case(&mut self, id: Option<&str>) {
        self.open_case(id);
        if let Some(l) = &mut self.tickets.live {
            (l.stale, l.pictures) = (true, Default::default());
        }
    }

    fn wish(&mut self, w: Wish) {
        let order = match w {
            Wish::Open(id) => return self.dash_case(Some(&id)),
            Wish::Shut => return self.dash_case(None),
            Wish::Again => {
                if let Some(l) = &mut self.tickets.live {
                    l.sent.clear();
                    (l.stale, l.pictures) = (true, Default::default());
                }
                return;
            }
            Wish::Answer { ticket, text } => {
                let r = if self.tickets.case.as_ref().is_some_and(|c| c.id == ticket) { self.answer_case(&text) } else { Err("No longer available".into()) };
                return r.unwrap_or_else(|e| self.tell(&e));
            }
            Wish::Close { ticket, closed } => return self.close_case(&ticket, closed),
            Wish::Delete(id) => return self.delete_case(&id),
            // Only takes something back, so it needs no yes.
            Wish::Cancel(id) => return self.sign_board(|b| b.news.retain(|n| n.id != id), false),
            Wish::Grant(id) => Order::Grant(id.trim().into()),
            Wish::Revoke(id) => Order::Revoke(id),
            Wish::Announce { title, text, from, until } => Order::Announce(Bulletin { id: random_id(), title: title.trim().into(), text: text.trim().into(), from, until }),
        };
        let team = self.core.v2.owned.as_ref().map_or(&[][..], |o| &o.team);
        let wrong = match &order {
            Order::Grant(id) if !valid_id(id) => Some("This isn't a full Ghosting ID"),
            Order::Grant(id) if team.contains(id) => Some("They are on the team already"),
            Order::Grant(_) if team.len() >= MAX_TEAM => Some("The team is full"),
            Order::Revoke(id) if self.core.me.as_ref() == Some(id) || !team.contains(id) => Some("They can't be removed"),
            Order::Announce(b) if !b.sane() || b.until <= now() => Some("Check the text and the times"),
            Order::Announce(_) if self.core.v2.board.news.iter().filter(|n| n.until > now()).count() >= MAX_BULLETINS => Some("There are too many announcements. Cancel one first."),
            _ if self.tickets.orders.len() >= MAX_ORDERS => Some("Answer the ones in the app first"),
            _ => None,
        };
        match wrong {
            Some(w) => self.tell(w),
            None if self.tickets.orders.contains(&order) => {}
            None => {
                self.tickets.orders.push(order);
                self.tickets.news.push(News::Order);
            }
        }
        self.dash_stale();
    }
}

/// The six digits both screens show for a login.
pub fn digits(browser: &str) -> String {
    desk::digits(browser)
}
