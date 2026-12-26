//! Calls in a group, for a few people. Everyone in it has a call of their own with each of the others, just like a call
//! between two: with its own key, and through the same server, which can't open any of it. So nobody who left has a key
//! that still works, and there is no key for all that would have to be changed.
use super::*;

/// Me included. Everyone sends to everyone else, so each one more costs all of them. Apps before 0.9 are full at four.
pub const MOST: usize = 8;

/// What goes to each of `others` people: bits per second, the longest side of the picture, and pictures per second.
/// Together about as much as a home connection can send, however many they are.
pub fn portion(others: usize, screen: bool) -> (u32, u32, u32) {
    let n = others.max(1) as u32;
    match (screen, n) {
        (true, 1) => (2_000_000, 1920, 15), // our server lets no more through
        (true, 2..=3) => (4_000_000 / n, 1600, 15),
        (true, _) => (4_000_000 / n, 1280, 8),
        (false, 1..=3) => (600_000, 640, 24),
        (false, 4..=5) => (1_800_000 / n, 480, 20),
        (false, _) => (1_800_000 / n, 320, 15),
    }
}

/// Ringing; and waiting for somebody while alone in the call.
const RING: u64 = 45;
const CONNECT: u64 = 30;
/// Older than this it doesn't ring any more.
const STALE: u64 = 60;
/// Someone whose app ended without a word would seem to be in the call forever.
const FORGOTTEN: u64 = 3 * 3600;
const MAX_SDP: usize = 24 << 10;
/// Two people can lose each other in a bad network and find each other again.
const TRIES: u8 = 3;

#[derive(Serialize, Deserialize, Clone)]
pub(super) enum Part {
    /// I'm in the call. `seat`: a new random one each time somebody comes in. `live`: I am connected to someone.
    Here { seat: String, video: bool, camera: bool, live: bool },
    Full,
    /// For `to`, a seat. `key`: 32 random bytes (base64) for the two of us.
    Offer { link: String, seat: String, to: String, sdp: String, key: String, camera: bool, #[serde(default)] screen: bool },
    Answer { link: String, sdp: String, camera: bool, #[serde(default)] screen: bool },
    Camera { seat: String, on: bool, #[serde(default)] screen: bool },
    /// `others`: who is still in it.
    Left { seat: String, others: Vec<String> },
    /// To my own devices: I refused it here.
    Taken,
}

/// The call that is going on in a group, as far as this device knows.
#[derive(Serialize, Deserialize, Clone)]
pub struct Going {
    pub id: String,
    pub video: bool,
    /// Account and seat.
    pub who: BTreeMap<String, String>,
    /// When someone last came in.
    at: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LinkStep {
    /// I make an offer: the app has to begin.
    Offering,
    /// They have it.
    Calling,
    Connecting,
    Live,
}

/// Between one of the others and me.
#[derive(Clone)]
pub struct Link {
    pub id: String,
    seat: String,
    /// I made the offer.
    pub out: bool,
    pub key: String,
    pub step: LinkStep,
    pub their_camera: bool,
    /// What it shows is a screen.
    pub their_screen: bool,
    /// What the other side said, for the app to hand to WebRTC once.
    pub theirs: Option<String>,
    since: u64,
    tries: u8,
}

/// The call that I am in, or that rings.
#[derive(Clone)]
pub struct Room {
    pub id: String,
    pub chat: String,
    /// Who made it ring.
    pub from: String,
    pub video: bool,
    pub ringing: bool,
    pub links: BTreeMap<String, Link>,
    /// Since when I hear someone.
    pub live: Option<u64>,
    seat: String,
    /// What the others see from me: whether anything, and whether a screen.
    camera: (bool, bool),
    since: u64,
}

fn new_link(out: bool, id: String, seat: String, key: String, (camera, screen): (bool, bool), tries: u8) -> Link {
    Link { id, seat, out, key, step: if out { LinkStep::Offering } else { LinkStep::Connecting }, their_camera: camera, their_screen: camera && screen, theirs: None, since: now(), tries }
}

fn offer_to(seat: String, camera: (bool, bool), tries: u8) -> Link {
    new_link(true, b64(random::<16>()), seat, b64(random::<32>()), camera, tries)
}

impl Core {
    /// There is a call, or it rings.
    pub fn busy(&self) -> bool {
        self.call.is_some() || self.room.is_some()
    }

    /// Who is in the call of this group right now; None: there is none.
    pub fn room_in(&self, chat: &str) -> Option<&Going> {
        self.chats.get(chat)?.room.as_ref().filter(|k| !k.who.is_empty() && k.at + FORGOTTEN > now())
    }

    fn in_group(&self, chat: &str, who: &str) -> bool {
        self.chats.get(chat).is_some_and(|c| c.accepted && !c.left && c.group.as_ref().is_some_and(|g| g.iter().any(|m| m == who)))
    }

    /// Begins a call, or goes into the one that is there.
    pub fn start_room(&mut self, chat: &str, video: bool) -> Result<(), String> {
        if self.call.is_some() || self.room.as_ref().is_some_and(|r| !r.ringing || r.chat != chat) {
            return Err("You are already in a call".into());
        }
        if self.v2.proxy.is_some() {
            return Err("Calls don't work over Tor or a proxy".into());
        }
        let me = self.me().to_string();
        if !self.in_group(chat, &me) || self.members(chat).next().is_none() {
            return Err("You can't call here".into());
        }
        let known = self.room_in(chat).cloned();
        if known.as_ref().is_some_and(|k| k.who.keys().filter(|a| **a != me).count() >= MOST) {
            return Err("The call is full".into());
        }
        let id = known.map_or_else(|| b64(random::<16>()), |k| k.id);
        self.enter(chat, id, video);
        Ok(())
    }

    /// Yes to one that rings.
    pub fn take_room(&mut self, video: bool) {
        if let Some(r) = self.room.clone().filter(|r| r.ringing) {
            self.enter(&r.chat, r.id, video);
        }
    }

    pub(super) fn enter(&mut self, chat: &str, id: String, camera: bool) {
        let (me, seat) = (self.me().to_string(), b64(random::<16>()));
        self.know(chat, &id, camera, &me, &seat, now());
        self.room = Some(Room { id, chat: chat.into(), from: me, video: camera, ringing: false, links: BTreeMap::new(), live: None, seat, camera: (camera, false), since: now() });
        self.here(None);
    }

    fn here(&mut self, only: Option<&str>) {
        let Some(r) = &self.room else { return };
        let part = Part::Here { seat: r.seat.clone(), video: r.video, camera: r.camera.0, live: r.links.values().any(|l| l.step == LinkStep::Live) };
        // Only the first one makes sleeping phones ring.
        let first = self.room_in(&r.chat).is_some_and(|k| k.who.len() == 1);
        match only {
            Some(a) => self.tell_room(&[a.to_string()], true, part),
            None => self.tell_group(!first, part),
        }
    }

    /// Everyone in the group, my own other devices too: they show who is in the call.
    fn tell_group(&mut self, quiet: bool, part: Part) {
        let Some(r) = &self.room else { return };
        let all: Vec<String> = self.chats.get(&r.chat).and_then(|c| c.group.clone()).unwrap_or_default().into_iter().filter(|a| !self.is_blocked(a)).collect();
        self.tell_room(&all, quiet, part);
    }

    fn tell_room(&mut self, to: &[String], quiet: bool, part: Part) {
        let Some(r) = &self.room else { return };
        let job = Job { call: true, quiet, ..control(Body::Room { group: r.chat.clone(), id: r.id.clone(), part }) };
        self.deliver(to, job);
    }

    /// Somebody is in a call. True if that is news.
    fn know(&mut self, chat: &str, id: &str, video: bool, who: &str, seat: &str, at: u64) -> bool {
        let same = self.room_in(chat).map(|k| k.id == id);
        // Two began one at the same time: everybody settles on the same of the two.
        let recent = self.room_in(chat).is_some_and(|k| k.at + STALE > now());
        let other = recent && self.room_in(chat).is_some_and(|k| k.id.as_str() < id);
        let Some(c) = self.chats.get_mut(chat) else { return false };
        if same == Some(false) && other {
            return false;
        }
        if same != Some(true) {
            c.room = Some(Going { id: id.into(), video, who: BTreeMap::new(), at });
        }
        let k = c.room.as_mut().expect("just set");
        k.at = k.at.max(at);
        k.who.insert(who.into(), seat.into());
        self.dirty = true;
        same.is_none() || same == Some(false) && !recent
    }

    fn forget(&mut self, chat: &str, id: &str, who: &str, seat: &str) {
        let Some(c) = self.chats.get_mut(chat) else { return };
        if let Some(k) = c.room.as_mut().filter(|k| k.id == id && k.who.get(who).is_some_and(|s| s == seat)) {
            k.who.remove(who);
            if k.who.is_empty() {
                c.room = None;
            }
            self.dirty = true;
        }
    }

    pub(super) fn on_room(&mut self, from: &str, ts: u64, group: String, id: String, part: Part) {
        let me = self.me().to_string();
        let mine = from == me;
        if id.len() > MAX_ID || !self.in_group(&group, from) || !self.in_group(&group, &me) {
            return;
        }
        let old = now().saturating_sub(ts) > STALE;
        match part {
            Part::Here { seat, video, camera, live } => {
                if seat.len() > MAX_ID || now().saturating_sub(ts) > FORGOTTEN {
                    return;
                }
                let inside = self.room.as_ref().is_some_and(|r| !r.ringing && r.chat == group);
                if inside && self.room.as_ref().is_some_and(|r| r.id != id) {
                    return self.other_room(from, &id, live, mine || old);
                }
                let news = self.know(&group, &id, video, from, &seat, ts.min(now()));
                if inside {
                    return if mine { self.moved(&seat) } else if !old { self.came(from, seat, camera) };
                }
                if mine {
                    if self.room.as_ref().is_some_and(|r| r.id == id) {
                        self.room = None; // taken on another device
                    }
                } else if let Some(r) = self.room.as_mut().filter(|r| r.ringing && r.chat == group) {
                    if let Some(k) = self.chats.get(&group).and_then(|c| c.room.as_ref()) {
                        r.id = k.id.clone();
                        if k.who.len() >= MOST {
                            self.close_room("Missed call"); // no place left for me
                        }
                    }
                } else if news && !self.chats[&group].muted {
                    if old || self.v2.proxy.is_some() || self.call.is_some() || self.room.is_some() {
                        return self.log_call(&group, from, "Missed call");
                    }
                    self.room = Some(Room { id, chat: group, from: from.into(), video, ringing: true, links: BTreeMap::new(), live: None, seat: String::new(), camera: (false, false), since: now() });
                }
            }
            Part::Left { seat, others } => {
                self.forget(&group, &id, from, &seat);
                let inside = self.room.as_ref().is_some_and(|r| !r.ringing && r.id == id);
                if inside {
                    if let Some(r) = &mut self.room {
                        if r.links.get(from).is_some_and(|l| l.seat == seat) {
                            r.links.remove(from);
                        }
                    }
                    return;
                }
                // Whoever was in it knows better who still is.
                if let Some(c) = self.chats.get_mut(&group) {
                    if let Some(k) = c.room.as_mut().filter(|k| k.id == id) {
                        k.who.retain(|a, _| others.contains(a));
                        if k.who.is_empty() {
                            c.room = None;
                        }
                    }
                }
                if self.room_in(&group).is_none() && self.room.as_ref().is_some_and(|r| r.id == id) {
                    self.close_room("Missed call");
                }
            }
            Part::Taken if mine => {
                if self.room.as_ref().is_some_and(|r| r.ringing && r.id == id) {
                    self.room = None;
                }
            }
            _ if mine || old => {}
            part => self.on_link(from, &id, part),
        }
    }

    /// Between two who are both in the call.
    fn on_link(&mut self, from: &str, id: &str, part: Part) {
        let Some(r) = self.room.as_mut().filter(|r| !r.ringing && r.id == id) else { return };
        match part {
            Part::Offer { link: n, seat, to, sdp, key, camera, screen } => {
                let sound = n.len() <= MAX_ID && seat.len() <= MAX_ID && sdp.len() <= MAX_SDP && b64d(&key).is_ok_and(|k| k.len() == 32);
                if !sound || to != r.seat {
                    return;
                }
                let had = r.links.get(from);
                // We offered at the same moment: the same one of the two counts at both ends.
                if had.is_some_and(|l| l.seat == seat && l.out && matches!(l.step, LinkStep::Offering | LinkStep::Calling) && r.seat < seat) {
                    return;
                }
                if had.is_none() && r.links.len() + 1 >= MOST {
                    return self.tell_room(&[from.to_string()], true, Part::Full);
                }
                let tries = had.filter(|l| l.seat == seat).map_or(0, |l| l.tries);
                r.links.insert(from.into(), Link { theirs: Some(sdp), ..new_link(false, n, seat.clone(), key, (camera, screen), tries) });
                let (chat, video) = (r.chat.clone(), r.video);
                self.know(&chat, id, video, from, &seat, now());
            }
            Part::Answer { link: n, sdp, camera, screen } if sdp.len() <= MAX_SDP => {
                if let Some(l) = r.links.get_mut(from).filter(|l| l.out && l.id == n && l.step == LinkStep::Calling) {
                    (l.step, l.since, l.theirs, l.their_camera, l.their_screen) = (LinkStep::Connecting, now(), Some(sdp), camera, camera && screen);
                }
            }
            Part::Camera { seat, on, screen } => {
                if let Some(l) = r.links.get_mut(from).filter(|l| l.seat == seat) {
                    (l.their_camera, l.their_screen) = (on, on && screen);
                }
            }
            // Too many came at once. Not once I'm talking to someone.
            Part::Full if r.live.is_none() => {
                self.notice = Some("The call is full".into());
                self.end_room();
            }
            _ => {}
        }
    }

    /// Someone came in while I'm here: whoever was first makes the offer.
    fn came(&mut self, who: &str, seat: String, camera: bool) {
        let Some(r) = &mut self.room else { return };
        if r.links.get(who).is_some_and(|l| l.seat == seat) {
            return;
        }
        r.links.remove(who);
        if r.links.len() + 1 >= MOST {
            return self.tell_room(&[who.to_string()], true, Part::Full);
        }
        r.links.insert(who.into(), offer_to(seat, (camera, false), 0));
    }

    /// I went into this call on another device: it goes on there.
    fn moved(&mut self, seat: &str) {
        if self.room.as_ref().is_some_and(|r| r.seat != seat) {
            self.room = None;
        }
    }

    /// Two began a call in this group at the same time. Whoever isn't talking yet goes over to the other; of two such,
    /// everyone picks the same.
    fn other_room(&mut self, from: &str, id: &str, live: bool, late: bool) {
        let Some(r) = &self.room else { return };
        if late {
            return;
        }
        let talking = r.links.values().any(|l| l.step == LinkStep::Live);
        if !talking && (live || id < r.id.as_str()) {
            let (chat, camera, seat, was, me) = (r.chat.clone(), r.camera.0, r.seat.clone(), r.id.clone(), self.me().to_string());
            if id > was.as_str() {
                // The others would stay with the old one.
                self.tell_group(true, Part::Left { seat: seat.clone(), others: vec![] });
            }
            self.forget(&chat, &was, &me, &seat);
            if let Some(c) = self.chats.get_mut(&chat) {
                c.room = None;
            }
            self.enter(&chat, id.into(), camera);
        } else if !live {
            self.here(Some(from));
        }
    }

    // ---------- from the app ----------

    fn link_mut(&mut self, link: &str) -> Option<(&String, &mut Link)> {
        self.room.as_mut()?.links.iter_mut().find(|(_, l)| l.id == link)
    }

    /// WebRTC has my half ready.
    pub fn room_sdp(&mut self, link: &str, sdp: String) {
        let Some(r) = &self.room else { return };
        let (seat, (camera, screen)) = (r.seat.clone(), r.camera);
        let Some((who, l)) = self.link_mut(link) else { return };
        let (who, n) = (who.clone(), l.id.clone());
        let part = if l.out {
            (l.step, l.since) = (LinkStep::Calling, now());
            Part::Offer { link: n, seat, to: l.seat.clone(), sdp, key: l.key.clone(), camera, screen }
        } else {
            Part::Answer { link: n, sdp, camera, screen }
        };
        self.tell_room(&[who], true, part);
    }

    pub fn room_live(&mut self, link: &str) {
        let Some((_, l)) = self.link_mut(link) else { return };
        if l.step == LinkStep::Connecting {
            (l.step, l.tries) = (LinkStep::Live, 0);
            if let Some(r) = &mut self.room {
                r.live.get_or_insert_with(now);
            }
        }
    }

    /// No connection, or not any more. One of the two tries again.
    pub fn room_failed(&mut self, link: &str) {
        let Some(who) = self.link_mut(link).map(|(w, _)| w.clone()) else { return };
        let Some(r) = &mut self.room else { return };
        let Some(l) = r.links.remove(&who) else { return };
        if l.tries + 1 < TRIES {
            if r.seat < l.seat {
                r.links.insert(who, offer_to(l.seat, (l.their_camera, l.their_screen), l.tries + 1));
            } else {
                // Theirs to make; `sweep` gives up on it.
                r.links.insert(who, Link { step: LinkStep::Connecting, ..new_link(false, b64(random::<16>()), l.seat, l.key, (l.their_camera, l.their_screen), l.tries + 1) });
            }
            return;
        }
        let (chat, id) = (r.chat.clone(), r.id.clone());
        self.forget(&chat, &id, &who, &l.seat);
    }

    /// `screen`: what they see from me now is a screen.
    pub fn room_camera(&mut self, on: bool, screen: bool) {
        let Some(r) = &mut self.room else { return };
        r.camera = (on, on && screen);
        let (seat, to) = (r.seat.clone(), r.links.keys().cloned().collect::<Vec<_>>());
        self.tell_room(&to, true, Part::Camera { seat, on, screen });
    }

    /// Go, or refuse to come.
    pub fn end_room(&mut self) {
        let Some(r) = &self.room else { return };
        let me = self.me().to_string();
        if r.ringing {
            self.tell_room(&[me], true, Part::Taken);
            return self.close_room("Call declined");
        }
        let (chat, id, seat) = (r.chat.clone(), r.id.clone(), r.seat.clone());
        self.forget(&chat, &id, &me, &seat);
        let others = self.room_in(&chat).map(|k| k.who.keys().cloned().collect()).unwrap_or_default();
        self.tell_group(true, Part::Left { seat, others });
        self.close_room("Cancelled call");
    }

    /// `why`: what to call it when nobody ever spoke.
    fn close_room(&mut self, why: &str) {
        let Some(r) = self.room.take() else { return };
        let text = r.live.map_or(why.to_string(), |t| format!("Call: {}", call::length(now().saturating_sub(t))));
        self.log_call(&r.chat, &r.from, &text);
    }

    pub(super) fn sweep_room(&mut self) {
        // Whoever was taken out of the group is out of the call too.
        for c in self.chats.values_mut() {
            let Chat { room: Some(k), group: Some(g), .. } = c else { continue };
            k.who.retain(|a, _| g.contains(a));
            if k.who.is_empty() {
                c.room = None;
            }
        }
        let Some(r) = &self.room else { return };
        let (chat, long) = (r.chat.clone(), now().saturating_sub(r.since));
        if r.ringing {
            if long > RING + 5 || !self.in_group(&chat, self.me()) {
                self.close_room("Missed call");
            }
            return;
        }
        if !self.in_group(&chat, self.me()) {
            return self.end_room();
        }
        let gone: Vec<String> = r.links.keys().filter(|a| !self.in_group(&chat, a) || self.is_blocked(a)).cloned().collect();
        let stuck: Vec<String> = r.links.values().filter(|l| l.step != LinkStep::Live && now().saturating_sub(l.since) > CONNECT).map(|l| l.id.clone()).collect();
        for l in stuck {
            self.room_failed(&l);
        }
        let Some(r) = &mut self.room else { return };
        for a in &gone {
            r.links.remove(a);
        }
        // Alone, with the microphone on: not for long.
        if !r.links.is_empty() {
            r.since = now();
        } else if long > RING {
            self.end_room();
        }
    }

    #[cfg(test)]
    pub(super) fn room_ages(&mut self, secs: u64) {
        let r = self.room.as_mut().unwrap();
        r.since -= secs;
        r.links.values_mut().for_each(|l| l.since -= secs);
    }
}
