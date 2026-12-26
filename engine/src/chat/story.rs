//! Stories: a photo, a video or a line of text that everyone I chat with can see for a day. Each one goes out like a
//! message, encrypted for every device of theirs, so the relay can't tell it from one.
use super::*;

const DAY: u64 = 86400;
/// A contact can't fill this device with more than this at a time.
const MAX_EACH: usize = 50;
pub const MAX_STORY_TEXT: usize = 700;
/// What a line of text can be written on. Android has the same list.
pub const PAPERS: [u32; 6] = [0x33383F, 0x3D5AFE, 0x7B49C8, 0xC04468, 0x2C8570, 0xC97320];
/// Stands for a chat id where the app asks for a file of a story.
pub const STORIES: &str = "stories";

/// Which of them: the first letter of a story's id says it, so everyone sees the one its author chose.
pub fn paper(id: &str) -> usize {
    id.bytes().next().unwrap_or(0) as usize % PAPERS.len()
}

impl Core {
    /// Who gets my next story: everyone I have a chat of our own with, less those I left out.
    pub fn audience(&self) -> Vec<String> {
        self.can_see_stories().into_iter().filter(|id| !self.v2.story_hide.contains(id)).collect()
    }

    pub fn can_see_stories(&self) -> Vec<String> {
        self.chats.iter().filter(|(id, c)| c.group.is_none() && c.accepted && !self.is_notes(id) && !self.is_blocked(id)).map(|(id, _)| id.clone()).collect()
    }

    /// Kept for the next one too.
    pub fn hide_stories_from(&mut self, hidden: Vec<String>) {
        self.v2.story_hide = hidden.into_iter().collect();
        self.dirty = true;
    }

    pub fn story_text(&mut self, text: &str, on: usize) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_STORY_TEXT {
            return Err("Write 1 to 700 characters".into());
        }
        self.tell(MsgBody::Text(text.into()), on)
    }

    /// `parts`: as in `send_parts`.
    pub fn story_file(&mut self, name: String, parts: Vec<FileRef>) -> Result<(), String> {
        self.tidy = true;
        if !is_visual(&name) {
            return Err("Only a photo or a video can be a story".into());
        }
        let mut parts = parts.into_iter();
        let file = parts.next().ok_or("File not found")?;
        self.tell(MsgBody::File { name, file, more: parts.collect(), once: false, looks: 0, data: String::new() }, 0)
    }

    fn tell(&mut self, local: MsgBody, on: usize) -> Result<(), String> {
        let me = self.me.clone().ok_or("Not ready yet")?;
        let mut to = self.audience();
        if to.is_empty() {
            return Err("Nobody can see your stories yet".into());
        }
        let body = Box::new(wire(&local).ok_or("Not possible as a story")?);
        let id = std::iter::repeat_with(|| b64(random::<16>())).find(|id| paper(id) == on % PAPERS.len()).expect("endless");
        let ts = now();
        self.upload(&id, local.parts().iter().map(|p| p.id.clone()).collect());
        self.v2.stories.push(Msg { state: State::Sending, mine: true, ..story(id.clone(), me.clone(), ts, local) });
        self.share_profile(to.clone());
        to.push(me);
        let inner = Inner { id: id.clone(), ts, ttl: None, group: None, to: None, reply: None, mentions: vec![], body: Body::Story { body } };
        self.deliver(&to, Job { body: json(&inner), raw: false, msg: Some(id), quiet: true, live: false, call: false });
        self.dirty = true;
        Ok(())
    }

    pub(super) fn on_story(&mut self, from: &str, id: String, ts: u64, body: Body) -> Result<(), String> {
        let mine = Some(from) == self.me.as_deref();
        let known = mine || self.chats.get(from).is_some_and(|c| c.group.is_none() && c.accepted);
        let ts = ts.min(now());
        let theirs = self.v2.stories.iter().filter(|m| m.sender == from);
        if !known || id.is_empty() || ts + DAY <= now() || theirs.clone().count() >= MAX_EACH || theirs.clone().any(|m| m.id == id) {
            return Ok(());
        }
        let body = match body {
            Body::Text(t) if t.chars().count() <= MAX_STORY_TEXT => MsgBody::Text(t),
            Body::File { .. } => match self.hold(file_body(body)?) {
                b if !b.is_once() && matches!(&b, MsgBody::File { name, .. } if is_visual(name)) => b,
                _ => return Err("bad story".into()),
            },
            _ => return Err("bad story".into()),
        };
        if !self.is_new_file(&body) {
            return Err("bad story".into());
        }
        self.v2.stories.push(Msg { mine, ..story(id, from.into(), ts, body) });
        self.dirty = true;
        Ok(())
    }

    /// I looked at it (`emoji`: and liked it). Its author is told, and my other devices.
    pub fn see_story(&mut self, id: &str, emoji: &str) {
        let me = self.me().to_string();
        let Some(m) = self.v2.stories.iter_mut().find(|m| m.id == id && !m.mine) else { return };
        if m.state == State::Read && m.reactions.get(&me).is_some_and(|e| e == emoji || emoji.is_empty()) {
            return;
        }
        m.state = State::Read;
        m.reactions.insert(me.clone(), emoji.into());
        let to = [m.sender.clone(), me];
        self.deliver(&to, control(Body::StorySeen { id: id.into(), emoji: emoji.into() }));
        self.dirty = true;
    }

    pub(super) fn on_story_seen(&mut self, from: &str, id: &str, emoji: String) {
        let me = Some(from) == self.me.as_deref();
        if let Some(m) = self.v2.stories.iter_mut().find(|m| m.id == id && m.mine != me) {
            if me {
                m.state = State::Read;
            }
            // Seeing it again doesn't take a heart back.
            let old = m.reactions.entry(from.into()).or_default();
            if !emoji.is_empty() {
                *old = emoji.chars().take(16).collect();
            }
            self.dirty = true;
        }
    }

    /// Take one of mine back, everywhere.
    pub fn delete_story(&mut self, id: &str) {
        if !self.v2.stories.iter().any(|m| m.id == id && m.mine) {
            return;
        }
        let me = self.me().to_string();
        self.on_story_gone(&me, id);
        // Also to anyone left out since.
        let mut to = self.can_see_stories();
        to.push(me);
        self.deliver(&to, control(Body::StoryGone { id: id.into() }));
    }

    pub(super) fn on_story_gone(&mut self, from: &str, id: &str) {
        self.v2.stories.retain(|m| m.id != id || m.sender != from);
        self.tidy = true;
        self.dirty = true;
    }

    /// The stories there are, by person: mine first, then who has something new, the latest first.
    pub fn stories(&self) -> Vec<(String, Vec<&Msg>)> {
        let mut by: BTreeMap<&str, Vec<&Msg>> = BTreeMap::new();
        for m in self.v2.stories.iter().filter(|m| m.mine || !self.is_blocked(&m.sender)) {
            by.entry(&m.sender).or_default().push(m);
        }
        let mut v: Vec<_> = by.into_iter().map(|(who, v)| (who.to_string(), v)).collect();
        v.iter_mut().for_each(|(_, v)| v.sort_by_key(|m| m.ts));
        v.sort_by_key(|(_, v)| std::cmp::Reverse((v[0].mine, v.iter().any(|m| m.state != State::Read), v.last().map(|m| m.ts))));
        v
    }
}

fn story(id: String, sender: String, ts: u64, body: MsgBody) -> Msg {
    Msg { id, state: State::Sent, mine: false, sender, ts, expires: Some(ts + DAY), body, reply: None, reactions: BTreeMap::new(), edited: false, mentions: vec![] }
}
