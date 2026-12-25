
// ---- only in the copy that draws the pictures for the website ----
impl Core {
    /// (sender or None for me, minutes ago, body) as a finished message; returns its id.
    pub fn demo_msg(&mut self, chat: &str, sender: Option<&str>, ago: u64, body: MsgBody) -> usize {
        let me = self.me.clone().unwrap();
        let c = self.chats.get_mut(chat).unwrap();
        let id = format!("{:064x}", random::<8>().iter().fold(0u128, |a, b| a << 8 | *b as u128));
        c.msgs.push(Msg { id, state: State::Read, mine: sender.is_none(), sender: sender.unwrap_or(&me).into(), ts: now() - ago * 60, expires: None, body, reply: None, reactions: Default::default(), edited: false, mentions: vec![] });
        self.dirty = true;
        c.msgs.len() - 1
    }
    pub fn demo_file(&mut self, name: &str, data: &[u8], looks: u8) -> MsgBody {
        let (file, ct) = FileRef::make(data);
        self.files.insert(file.id.clone(), ct);
        MsgBody::File { name: name.into(), file, more: vec![], once: looks > 0, looks: if looks > 1 { looks } else { 0 }, data: String::new() }
    }
    pub fn demo_story(&mut self, who: &str, ago: u64, body: MsgBody) {
        self.v2.stories.push(Msg { id: format!("0{}", random::<8>().iter().map(|b| b.to_string()).collect::<String>()), state: State::Sent, mine: false, sender: who.into(), ts: now() - ago * 60, expires: Some(now() + 80000), body, reply: None, reactions: Default::default(), edited: false, mentions: vec![] });
    }
    pub fn demo_face(&mut self, id: &str, name: &str, jpg: &[u8]) {
        self.v2.profiles.insert(id.into(), Profile::demo(name, jpg));
    }
}
