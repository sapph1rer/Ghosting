//! Calls between two people: who rings, who answers, when it is over. The offer and the answer (SDP) travel like
//! messages, encrypted for each device, so nobody on the way learns of a call or can put themselves in the middle of
//! it. Sound and picture are the app's business; it gets a random key for them that came the same way.
use super::*;

/// After this long nobody is going to pick up.
const RING: u64 = 45;
/// Both agreed, but no connection.
const CONNECT: u64 = 30;
/// So long a broken connection is made anew, again and again.
const AGAIN: u64 = 60;
/// An offer that waited longer on the relay only says that someone tried. Clocks may differ a little.
const STALE: u64 = 60;
/// With all its addresses and codecs an SDP is about 6 KB.
const MAX_SDP: usize = 24 << 10;

#[derive(Serialize, Deserialize, Clone)]
pub(super) enum Part {
    /// `key`: 32 random bytes (base64) for sound and picture.
    /// `again`: my app can make a broken connection anew. The same in the answer; older ones don't say it.
    Offer { sdp: String, key: String, video: bool, #[serde(default)] again: bool },
    /// It rings here.
    Ringing,
    Answer { sdp: String, #[serde(default)] again: bool },
    Busy,
    /// Also: no, thank you.
    End,
    /// Taken, but no connection from here.
    Failed,
    /// To my own devices: I took it, or refused it, here.
    Taken,
    /// `screen`: it shows a screen, not a face. Older apps don't know that and show it like a camera.
    Camera { on: bool, #[serde(default)] screen: bool },
    /// The connection broke. Whoever called makes the next one: number `n`, with a key of its own.
    Again { n: u32, sdp: String, key: String },
    /// The answer to it.
    Back { n: u32, sdp: String },
    /// From who was called: number `n` broke here.
    Lost { n: u32 },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    /// Someone calls me.
    Ringing,
    /// I call; `true`: it rings there.
    Calling(bool),
    Connecting,
    /// Both sides hear each other, since this time.
    Live(u64),
}

#[derive(Clone)]
pub struct Call {
    pub id: String,
    /// Who with.
    pub peer: String,
    /// I called.
    pub out: bool,
    /// It began as a video call.
    pub video: bool,
    pub step: Step,
    pub key: String,
    pub their_camera: bool,
    /// What it shows is a screen.
    pub their_screen: bool,
    /// What the other side said, for the app to hand to WebRTC once.
    pub theirs: Option<String>,
    /// Since when a call that was live is without a connection.
    pub lost: Option<u64>,
    /// Which connection this is, from 0. With a new number the app lets go of the old one.
    pub round: u32,
    /// Theirs can do that too.
    again: bool,
    since: u64,
}

pub fn call_key(key: &str) -> Vec<u8> {
    b64d(key).unwrap_or_default()
}

/// As in "3:12".
pub(super) fn length(secs: u64) -> String {
    match secs / 3600 {
        0 => format!("{}:{:02}", secs / 60, secs % 60),
        h => format!("{h}:{:02}:{:02}", secs / 60 % 60, secs % 60),
    }
}

impl Core {
    pub fn start_call(&mut self, peer: &str, video: bool) -> Result<(), String> {
        if self.call.is_some() || self.room.is_some() {
            return Err("You are already in a call".into());
        }
        if self.v2.proxy.is_some() {
            return Err("Calls don't work over Tor or a proxy".into());
        }
        if self.is_notes(peer) || self.is_blocked(peer) || !self.chats.get(peer).is_some_and(|c| c.group.is_none() && c.accepted) {
            return Err("You can't call here".into());
        }
        self.call = Some(Call {
            id: b64(random::<16>()),
            peer: peer.into(),
            out: true,
            video,
            step: Step::Calling(false),
            key: b64(random::<32>()),
            their_camera: false,
            their_screen: false,
            theirs: None,
            lost: None,
            round: 0,
            again: false,
            since: now(),
        });
        Ok(())
    }

    /// Yes. The app then makes the answer from `theirs`.
    pub fn take_call(&mut self) {
        let Some(c) = self.call.as_mut().filter(|c| c.step == Step::Ringing) else { return };
        (c.step, c.since) = (Step::Connecting, now());
        self.tell_mine(Part::Taken);
    }

    /// WebRTC has my half ready.
    pub fn call_sdp(&mut self, sdp: String) {
        let Some(c) = &self.call else { return };
        let part = match (c.out, c.round) {
            (true, 0) => Part::Offer { sdp, key: c.key.clone(), video: c.video, again: true },
            (false, 0) => Part::Answer { sdp, again: true },
            (true, n) => Part::Again { n, sdp, key: c.key.clone() },
            (false, n) => Part::Back { n, sdp },
        };
        self.tell_peer(part);
    }

    pub fn call_live(&mut self) {
        if let Some(c) = self.call.as_mut().filter(|c| c.step == Step::Connecting) {
            c.step = Step::Live(now());
        }
        if let Some(c) = &mut self.call {
            c.lost = None;
        }
    }

    /// `screen`: what they see from me now is a screen.
    pub fn call_camera(&mut self, on: bool, screen: bool) {
        self.tell_peer(Part::Camera { on, screen });
    }

    /// Hang up, or refuse.
    pub fn end_call(&mut self) {
        let Some(c) = &self.call else { return };
        let refused = c.step == Step::Ringing;
        self.tell_peer(Part::End);
        if refused {
            self.tell_mine(Part::Taken);
        }
        self.close_call(if refused { "Call declined" } else { "Cancelled call" });
    }

    /// `why`: what to call it when nobody ever spoke.
    fn close_call(&mut self, why: &str) {
        let Some(c) = self.call.take() else { return };
        let text = match c.step {
            Step::Live(t) => format!("Call: {}", length(now().saturating_sub(t))),
            _ => why.to_string(),
        };
        let from = if c.out { self.me().to_string() } else { c.peer.clone() };
        self.log_call(&c.peer, &from, &text);
    }

    pub(super) fn log_call(&mut self, chat: &str, from: &str, text: &str) {
        let missed = text == "Missed call";
        let expires = self.chats.get(chat).and_then(|c| c.ttl).map(|t| now() + t);
        // Only a missed one is news.
        self.push(chat, Msg { id: b64(random::<16>()), state: State::Sent, mine: !missed, sender: from.into(), ts: now(), expires, body: MsgBody::System(text.into()), reply: None, reactions: BTreeMap::new(), edited: false, mentions: vec![] });
    }

    fn tell_peer(&mut self, part: Part) {
        let Some(c) = &self.call else { return };
        let (peer, id) = (c.peer.clone(), c.id.clone());
        self.say(&peer, id, part);
    }

    fn tell_mine(&mut self, part: Part) {
        let Some(c) = &self.call else { return };
        let (me, id) = (self.me().to_string(), c.id.clone());
        self.say(&me, id, part);
    }

    fn say(&mut self, to: &str, id: String, part: Part) {
        let job = Job { call: true, ..control(Body::Call { id, part }) };
        self.deliver(&[to.to_string()], job);
    }

    pub(super) fn on_call(&mut self, from: &str, ts: u64, id: String, part: Part) {
        let mine = Some(from) == self.me.as_deref();
        if let Part::Offer { sdp, key, video, again } = part {
            // Someone I haven't accepted doesn't get to ring, nor to learn that I'm here.
            if mine || sdp.len() > MAX_SDP || b64d(&key).map_or(0, |k| k.len()) != 32 || !self.chats.get(from).is_some_and(|c| c.group.is_none() && c.accepted) {
                return;
            }
            if now().saturating_sub(ts) > STALE || self.v2.proxy.is_some() {
                return self.log_call(from, from, "Missed call");
            }
            if self.room.is_some() {
                self.say(from, id, Part::Busy);
                return self.log_call(from, from, "Missed call");
            }
            match &self.call {
                // We called each other at the same moment: the same one of the two goes on at both ends.
                Some(c) if c.peer == from && matches!(c.step, Step::Calling(_)) => {
                    if c.id < id {
                        return;
                    }
                }
                Some(_) => {
                    self.say(from, id, Part::Busy);
                    return self.log_call(from, from, "Missed call");
                }
                None => {}
            }
            self.call = Some(Call { id: id.clone(), peer: from.into(), out: false, video, step: Step::Ringing, key, their_camera: video, their_screen: false, theirs: Some(sdp), lost: None, round: 0, again, since: now() });
            return self.say(from, id, Part::Ringing);
        }
        let me = self.me().to_string();
        let Some(c) = self.call.as_mut().filter(|c| c.id == id && (c.peer == from || from == me)) else { return };
        match part {
            Part::Taken if mine && c.step == Step::Ringing => self.call = None,
            _ if mine => {}
            Part::Ringing if matches!(c.step, Step::Calling(_)) => c.step = Step::Calling(true),
            Part::Answer { sdp, again } if c.out && matches!(c.step, Step::Calling(_)) && sdp.len() <= MAX_SDP => {
                (c.step, c.since, c.theirs, c.again) = (Step::Connecting, now(), Some(sdp), again);
            }
            // Only newer ones: what comes twice or late changes nothing.
            Part::Again { n, sdp, key } if !c.out && n > c.round && matches!(c.step, Step::Live(_)) && sdp.len() <= MAX_SDP && b64d(&key).map_or(0, |k| k.len()) == 32 => {
                (c.round, c.key, c.theirs) = (n, key, Some(sdp));
                c.lost.get_or_insert_with(now);
            }
            Part::Back { n, sdp } if c.out && n == c.round && c.lost.is_some() && sdp.len() <= MAX_SDP => c.theirs = Some(sdp),
            Part::Lost { n } if c.out && n == c.round => {
                self.renew();
            }
            Part::Busy if matches!(c.step, Step::Calling(_)) => self.close_call("Busy"),
            Part::Camera { on, screen } => (c.their_camera, c.their_screen) = (on, on && screen),
            Part::Failed => self.close_call("The call didn't connect"),
            Part::End => {
                let why = match c.step {
                    Step::Ringing => "Missed call",
                    Step::Calling(_) => "Call declined",
                    _ => "The call didn't connect",
                };
                self.close_call(why);
            }
            _ => {}
        }
    }

    /// Nobody waits forever.
    pub(super) fn sweep_call(&mut self) {
        let Some(c) = &self.call else { return };
        if c.lost.is_some_and(|t| now().saturating_sub(t) > AGAIN) {
            self.tell_peer(Part::Failed);
            return self.close_call("The call didn't connect");
        }
        let long = now().saturating_sub(c.since);
        match c.step {
            Step::Ringing if long > RING + 5 => self.close_call("Missed call"),
            Step::Calling(_) if long > RING => {
                self.tell_peer(Part::End);
                self.close_call("No answer");
            }
            Step::Connecting if long > CONNECT => {
                self.tell_peer(Part::Failed);
                self.close_call("The call didn't connect");
            }
            _ => {}
        }
    }

    /// A call that was live goes on over a new connection. False: it can't.
    fn renew(&mut self) -> bool {
        let Some(c) = self.call.as_mut().filter(|c| c.again && matches!(c.step, Step::Live(_))) else { return false };
        c.lost.get_or_insert_with(now);
        if c.out {
            (c.round, c.key, c.theirs) = (c.round.saturating_add(1), b64(random::<32>()), None);
        } else {
            let n = c.round;
            self.tell_peer(Part::Lost { n });
        }
        true
    }

    /// Nothing has come through for some seconds. It may still come back by itself, so only where a new one is sure.
    /// True: the app lets go of this connection.
    pub fn call_lost(&mut self) -> bool {
        self.renew()
    }

    /// WebRTC gave up. The app lets go of this connection.
    pub fn call_failed(&mut self) {
        if self.renew() {
            return;
        }
        self.tell_peer(Part::Failed);
        self.close_call("The call didn't connect");
    }

    #[cfg(test)]
    pub(super) fn call_ages(&mut self, secs: u64) {
        let c = self.call.as_mut().unwrap();
        c.since -= secs;
        c.lost = c.lost.map(|t| t - secs);
    }
}
