//! After unlocking: navigation rail, chat list, conversation, details panel and dialogs.

mod ring;
mod room;
mod share;
mod story;

use crate::editor::Shot;
use crate::i18n::{self, engine_text, tr, trf, who};
use crate::media::{self, Camera, Pictures};
use crate::settings::{HelloState, Out, SettingsForm};
use crate::theme::{self, strong};
use crate::Prefs;
use eframe::egui::{self, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Modifiers, Rect, RichText, Sense, Vec2};
use egui_phosphor::regular as icon;
use crate::sound::{Playing, Recorder, MAX_VOICE};
use crate::video::Video;
use engine::chat::{contact_in, now, safety_number, same_identity, short_id, Chat, Core, FileRef, FileState, Hit, Msg, MsgBody, State};
use engine::client::{self, Client, Packed};
use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// Offered first; any emoji can come from the other side.
const REACTIONS: [&str; 7] = ["👍", "❤️", "😂", "😮", "😢", "🙏", "🔥"];

pub const TTL_CHOICES: [Option<u64>; 6] = [None, Some(30), Some(300), Some(3600), Some(86400), Some(604800)];

#[derive(Default)]
pub enum Dialog {
    #[default]
    None,
    NewChat { name: String, id: String, err: String },
    NewGroup { name: String, picks: BTreeSet<String> },
    DeleteChats(Vec<String>),
    Rename { id: String, name: String },
    /// `extra`: a password on top of the words, typed twice.
    RecoveryMake { pass: String, extra: Option<[String; 2]>, err: String },
    /// `new`: those of an account just made. They count once they are written down.
    RecoveryShown { phrase: String, new: bool },
    Revoke(String),
    /// Whether "I can do without" is ticked.
    SignOut { sure: bool },
    DeleteMsg { chat: String, id: String, mine: bool },
    /// `delete`: it was only a request, so nothing of it stays.
    Block { id: String, delete: bool },
    Blocked,
    /// An address, while Ghosting itself goes through Tor.
    Open(String),
    Forward { chat: String, id: String, picks: BTreeSet<String> },
    AddMembers { group: String, picks: BTreeSet<String> },
    RemoveMember { group: String, id: String },
    Leave(String),
    MyQr,
    /// The invite link of this group.
    InviteQr(String),
    /// `at`: which one to change; None: a new one.
    Folder { at: Option<usize>, name: String, picks: BTreeSet<String> },
    Later { chat: String, text: String, day: i64, hour: u32, minute: u32 },
    Scheduled(String),
    /// What is written, and on which colour.
    NewStory(String, usize),
    StoryPeople { picks: BTreeSet<String>, text: String, on: usize },
    Join { code: String, name: String },
    Poll { question: String, options: Vec<String>, multi: bool },
    /// Who chose what: (option, names).
    Voters { question: String, options: Vec<(String, Vec<String>)> },
    Theme { chat: String, look: theme::Look },
    LinkDevice { history: bool },
    Lock { on: bool, pass: String, err: String },
    /// Whose keys, and what was pasted to compare them with.
    Safety(String, String),
    Backup { messages: bool },
    /// Another device becomes the main one: a linked one (ID, name), or a new one by its code.
    Main { device: Option<(String, String)>, code: String, pass: String, err: String },
    /// People to send as a message into this chat.
    Contact { chat: String, picks: BTreeSet<String> },
    Duress { pass: String, new: String, confirm: String, err: String },
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Emoji,
    Stickers,
    Gif,
}

/// Folders above the chat list.
#[derive(Clone, Copy, PartialEq)]
enum Folder {
    All,
    Unread,
    People,
    Groups,
    /// One of my own.
    Mine(usize),
}

struct Webcam {
    /// None: it was picked from the attach menu.
    camera: Option<Camera>,
    live: Option<egui::TextureHandle>,
    /// Taken or picked.
    shot: Option<Shot>,
    /// How often it can be looked at; 0 = as often as they like.
    looks: u8,
    failed: bool,
    /// Asking whether to throw away what was drawn; true: only back to the camera.
    leaving: Option<bool>,
    /// For my story, not for the open chat.
    story: bool,
}

pub struct Unlocked {
    pub c: Client,
    sel: Option<String>,
    /// Chats ticked for an action on several at once.
    picked: BTreeSet<String>,
    input: String,
    /// Text left unsent in other chats. Only in memory, gone when the app locks.
    drafts: HashMap<String, String>,
    folder: Folder,
    /// Looking at the chats put away.
    archive: bool,
    story: Option<story::Story>,
    ring: Option<ring::Ring>,
    /// The same for a call in a group.
    table: Option<room::Table>,
    /// My screen, shown in the call; and the dialog that asks what of it.
    share: Option<share::Shown>,
    pick: Option<share::Picker>,
    /// First message that was new when this chat was opened.
    first_new: Option<String>,
    search: String,
    pub dialog: Dialog,
    pub settings_open: bool,
    /// How chats without a look of their own look.
    look: theme::Look,
    corner: i32,
    /// My own picture for behind the chats: sharp and blurred, once asked for.
    pub walls: [Option<Option<egui::TextureHandle>>; 2],
    pub form: SettingsForm,
    pub update: crate::update::Updates,
    /// Set to put text on the clipboard; the app does it and clears it later.
    pub copy: Option<String>,
    /// The app lock was just turned on (None) or off (the key to keep for opening without asking).
    pub set_lock: Option<Option<[u8; 32]>>,
    message: Option<(String, Instant)>,
    info_open: bool,
    picker: Option<Tab>,
    webcam: Option<Webcam>,
    pub pictures: Pictures,
    /// Picture shown full size.
    viewing: Option<u64>,
    /// The view-once photo on screen, and how many looks are left.
    once: Option<(egui::TextureHandle, &'static str)>,
    /// Files being encrypted or written elsewhere, so the window never freezes.
    work: (Sender<Done>, Receiver<Done>),
    busy: usize,
    /// When the backup of the day was last tried.
    pub backing_up: Option<Instant>,
    ctx: egui::Context,
    emoji: Vec<char>,
    /// When this chat was opened: messages after that slide in.
    opened: u64,
    /// Newest messages drawn; more join when you scroll to the top.
    shown: usize,
    /// Height of the messages last frame, to stay in place when older ones join above.
    height: f32,
    grew: bool,
    /// The messages last frame: whose, how tall, and whether the newest was in view.
    end: Option<(String, f32, bool)>,
    /// New ones joined below: how far the rest still has to move up, and since when.
    lift: Option<(f32, f64)>,
    to_bottom: bool,
    /// Message being answered.
    reply: Option<String>,
    /// Message of mine being changed; what was typed before waits in `drafts`.
    editing: Option<String>,
    /// Message to scroll to and light up.
    jump: Option<(String, Instant, bool)>,
    /// How far back the bar with the pinned messages is.
    pin: usize,
    sound: Option<Playing>,
    rec: Option<Recorder>,
    /// With a note it is one to look at once.
    video: Option<(Video, Option<egui::TextureHandle>, Option<&'static str>)>,
    /// Messages found for the text in the search box.
    hits: (String, Vec<Hit>, Option<Instant>),
}

/// What a thread brings back.
pub enum Done {
    BackedUp(engine::chat::AutoBackup, Result<(), String>),
    Packed(String, Result<Packed, String>),
    Saved(Result<PathBuf, String>),
}

/// Drawing thousands of bubbles every frame would stutter.
const PAGE: usize = 80;

/// What a click on a message asks for.
enum MsgAction {
    Save { id: String, name: String },
    Fetch(String),
    Once(String),
    Vote(String, Vec<u8>),
    ClosePoll(String),
    Voters(String),
    Join(String),
    Contact(String, String),
    Pin(String, bool),
    View(u64),
    Copy(String),
    Reply(String),
    Edit(String, String),
    Forward(String),
    React(String, &'static str),
    /// Tap on a reaction already there: join it or take mine back.
    ReactSame(String, String),
    Delete { id: String, mine: bool },
    Jump(String),
    Sound(u64, String),
    Seek(f32),
    Video(String),
    /// An address from a message.
    Open(String),
}

/// The picture of a chat. The one with myself has a bookmark, not my face.
fn chat_face(ui: &egui::Ui, pics: &mut Pictures, core: &Core, id: &str, rect: Rect) {
    if core.is_notes(id) {
        ui.painter().circle_filled(rect.center(), rect.width() / 2.0, theme::of(ui).strong);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::BOOKMARK_SIMPLE, FontId::proportional(rect.width() * 0.5), theme::of(ui).on_strong);
    } else {
        face(ui, pics, core, id, rect);
    }
}

fn chat_avatar(ui: &mut egui::Ui, pics: &mut Pictures, core: &Core, id: &str, size: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    chat_face(ui, pics, core, id, rect);
    r
}

/// Photo if there is one, otherwise the first letter.
fn face(ui: &egui::Ui, pics: &mut Pictures, core: &Core, id: &str, rect: Rect) {
    if let Some(tag) = core.photo_tag(id) {
        if let Some(pic) = pics.get(ui.ctx(), hash(("photo", tag)), false, || core.photo(id)) {
            egui::Image::new(pic.frame(ui)).corner_radius(rect.width() / 2.0).paint_at(ui, rect);
            return;
        }
    }
    let group = core.chats.get(id).is_some_and(|c| c.group.is_some());
    // My own title is that of the saved messages.
    let name = if core.is_notes(id) { Some(core.profile().name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| id.into()) } else { core.title(id) };
    theme::face(ui.painter(), rect, &name, group);
}

pub fn avatar(ui: &mut egui::Ui, pics: &mut Pictures, core: &Core, id: &str, size: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    face(ui, pics, core, id, rect);
    r
}

/// The app's logo; the exe has the same one as an .ico.
pub const LOGO: &[u8] = include_bytes!("../../assets/logo/icon.png");

/// The app's ghost, floating.
pub fn ghost(ui: &mut egui::Ui, pics: &mut Pictures, mood: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size * 1.12), Sense::hover());
    let sway = if ui.input(|i| i.focused) {
        ui.ctx().request_repaint();
        (ui.input(|i| i.time) * 1.6).sin() as f32
    } else {
        0.0
    };
    let shade = vec2(size * (0.5 - 0.05 * sway), size * 0.07);
    ui.painter().add(egui::Shape::ellipse_filled(egui::pos2(rect.center().x, rect.bottom() - 6.0), shade / 2.0, theme::alpha(theme::of(ui).text, 22)));
    if let Some(pic) = pics.get(ui.ctx(), hash(("sticker", mood)), false, || Some(if mood == "logo" { LOGO.to_vec() } else { media::sticker_png(mood) })) {
        let at = Rect::from_center_size(rect.center() - vec2(0.0, size * (0.07 + 0.035 * sway)), Vec2::splat(size * 0.88));
        egui::Image::new(pic.frame(ui)).paint_at(ui, at);
    }
}

/// Only one to three emoji and nothing else: shown large. egui has no grapheme splitter, so joined ones are counted by hand.
fn big_emoji(t: &str) -> bool {
    let (mut n, mut joined, mut flag) = (0, false, false);
    for c in t.chars() {
        let regional = ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
        match c {
            '\u{200D}' => joined = n > 0,
            '\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}' if n > 0 => {}
            '\u{1F000}'..='\u{1FAFF}' | '\u{2600}'..='\u{27BF}' | '\u{2B00}'..='\u{2BFF}' => {
                // The second half of a flag, or what a joiner ties to the one before.
                n += usize::from(!joined && !(regional && flag));
                joined = false;
            }
            _ => return false,
        }
        flag = regional && !flag;
    }
    (1..=3).contains(&n)
}

fn clock(d: Duration) -> String {
    format!("{}:{:02}", d.as_secs() / 60, d.as_secs() % 60)
}

/// egui draws emoji without the invisible "in colour" mark that phones add.
fn plain(emoji: &str) -> String {
    emoji.replace('\u{FE0F}', "")
}

/// One line saying what a message is.
pub fn summary(core: &Core, m: &Msg) -> String {
    match &m.body {
        MsgBody::Text(t) if Core::invite_name(t).is_some() => format!("{} {}", icon::USERS_THREE, trf("Invite to %s", &[&Core::invite_name(t).unwrap_or_default()])),
        MsgBody::Text(t) if contact_in(t).is_some() => format!("{} {}", icon::USER, contact_in(t).unwrap_or_default().1),
        MsgBody::Text(t) => core.text_of(t, &m.mentions).0.lines().next().unwrap_or("").to_string(),
        b @ (MsgBody::File { once: true, .. } | MsgBody::Opened | MsgBody::OpenedVideo) => format!("{} {}", icon::NUMBER_CIRCLE_ONE, tr(if b.once_video() { "View-once video" } else { "View-once photo" })),
        MsgBody::Poll(p) => format!("{} {}", icon::CHART_BAR_HORIZONTAL, p.question),
        MsgBody::File { name, .. } if media::is_sticker(name) => format!("{} {}", icon::STICKER, tr("Sticker")),
        MsgBody::File { name, .. } if media::is_picture(name) => format!("{} {}", icon::IMAGE, tr("Picture")),
        MsgBody::File { name, .. } if media::is_voice(name) => format!("{} {}", icon::MICROPHONE, tr("Voice message")),
        MsgBody::File { name, .. } if media::is_video(name) => format!("{} {}", icon::VIDEO_CAMERA, tr("Video")),
        MsgBody::File { name, .. } => format!("{} {name}", icon::PAPERCLIP),
        MsgBody::System(t) => engine_text(t),
        MsgBody::Deleted => format!("{} {}", icon::PROHIBIT, tr("Message deleted")),
    }
}

/// The newest message for a notification, if it is one to show there. People I haven't accepted
/// don't get to put words on the screen, and what is meant to disappear stays inside.
pub fn notice(core: &Core, id: &str) -> Option<String> {
    let c = core.chats.get(id).filter(|c| c.accepted && c.ttl.is_none())?;
    let m = c.msgs.last().filter(|m| !m.mine)?;
    // The icons in front are from our own font, which Windows doesn't have.
    let text: String = summary(core, m).trim_start_matches(|c: char| ('\u{e000}'..='\u{f8ff}').contains(&c) || c == ' ').chars().take(200).collect();
    Some(if c.group.is_some() && !matches!(m.body, MsgBody::System(_)) { format!("{}: {text}", core.name_of(&m.sender)) } else { text })
}

/// What to call a chat, in this language.
pub fn title(core: &Core, id: &str) -> String {
    if core.is_notes(id) { tr("Saved messages").into() } else { core.title(id) }
}

/// Who is writing right now, if anyone.
fn typing(core: &Core, id: &str) -> Option<String> {
    let who = core.typing(id);
    Some(match who.as_slice() {
        [] => return None,
        _ if core.chats.get(id).is_none_or(|c| c.group.is_none()) => tr("typing…").into(),
        [one] => trf("%s is typing…", &[&core.name_of(one)]),
        more => trf("%d are typing…", &[&more.len().to_string()]),
    })
}

pub fn hash(v: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

pub fn local(ts: u64) -> chrono::DateTime<chrono::Local> {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(ts as i64, 0).single().unwrap_or_default()
}

fn days_ago(ts: u64) -> i64 {
    (chrono::Local::now().date_naive() - local(ts).date_naive()).num_days()
}

pub fn day_label(ts: u64) -> String {
    match days_ago(ts) {
        0 => tr("Today").into(),
        1 => tr("Yesterday").into(),
        _ => local(ts).format("%d/%m/%Y").to_string(),
    }
}

/// Chat-list time: clock today, date before.
pub fn list_time(ts: u64) -> String {
    if ts == 0 {
        String::new()
    } else if days_ago(ts) == 0 {
        local(ts).format("%H:%M").to_string()
    } else {
        local(ts).format("%d/%m").to_string()
    }
}

fn downloads_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), |h| PathBuf::from(h).join("Downloads"))
}

fn size_label(bytes: u64) -> String {
    let kb = bytes as f32 / 1024.0;
    if kb < 1024.0 {
        format!("{kb:.1} KB")
    } else {
        format!("{:.1} MB", kb / 1024.0)
    }
}

fn state_icon(s: State) -> &'static str {
    match s {
        State::Sending => icon::CLOCK,
        State::Sent => icon::CHECK,
        State::Delivered | State::Read => icon::CHECKS,
    }
}

impl Unlocked {
    pub fn new(mut c: Client) -> Self {
        // A profile, backup or emergency profile made when the relay could still be chosen moves over by itself.
        let moved = c.set_server(crate::SERVER).err();
        let form = SettingsForm {
            proxy: c.core.v2.proxy.clone().filter(|p| p != engine::tor::TOR).unwrap_or_default(),
            name: c.core.profile().name.clone(),
            ..Default::default()
        };
        Unlocked {
            c,
            sel: None,
            picked: BTreeSet::new(),
            input: String::new(),
            drafts: HashMap::new(),
            folder: Folder::All,
            archive: false,
            story: None,
            ring: None,
            table: None,
            share: None,
            pick: None,
            first_new: None,
            search: String::new(),
            dialog: Dialog::None,
            settings_open: false,
            look: Default::default(),
            corner: theme::CORNER,
            walls: Default::default(),
            form,
            update: Default::default(),
            copy: None,
            set_lock: None,
            message: moved.map(|e| (engine_text(&e), Instant::now())),
            info_open: false,
            picker: None,
            webcam: None,
            pictures: Pictures::default(),
            viewing: None,
            once: None,
            work: channel(),
            busy: 0,
            backing_up: None,
            pin: 0,
            ctx: Default::default(),
            emoji: Vec::new(),
            opened: 0,
            shown: PAGE,
            editing: None,
            height: 0.0,
            grew: false,
            end: None,
            lift: None,
            to_bottom: false,
            reply: None,
            jump: None,
            sound: None,
            rec: None,
            video: None,
            hits: Default::default(),
        }
    }

    pub fn toast(&mut self, s: String) {
        self.message = Some((s, Instant::now()));
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, prefs: &mut Prefs, hello: HelloState) -> Out {
        let mut out = Out { lock: false, set_hello: None };
        if self.c.core.me.is_none() {
            out.lock = self.waiting_for_link(ui, hello.lock_off);
            self.toast_ui(ui.ctx());
            return out;
        }
        (self.look, self.corner) = (prefs.look, prefs.corner);
        self.ctx = ui.ctx().clone();
        self.finish_work();
        self.shortcuts(ui.ctx(), &mut out);
        self.rail(ui, &mut out, hello.lock_off);
        if self.settings_open {
            self.settings_page(ui, prefs, hello, &mut out);
        } else {
            self.chat_list(ui);
            match self.sel.clone().filter(|id| self.c.core.chats.contains_key(id)) {
                Some(id) => {
                    self.info_panel(ui, &id);
                    self.conversation(ui, &id);
                }
                None => self.empty(ui),
            }
        }
        self.dialogs(ui.ctx());
        self.announcement_ui(ui.ctx());
        self.webcam_dialog(ui.ctx());
        self.viewer(ui.ctx());
        self.once_ui(ui.ctx());
        self.video_ui(ui.ctx());
        self.story_ui(ui.ctx());
        self.call_ui(ui.ctx());
        self.room_ui(ui.ctx());
        self.share_ui(ui.ctx());
        theme::farewell(ui.ctx());
        self.toast_ui(ui.ctx());
        if self.sound.as_ref().is_some_and(|s| s.done()) {
            self.sound = None;
        }
        out
    }

    /// Do this elsewhere; `finish_work` takes what comes of it.
    pub fn work(&mut self, f: impl FnOnce() -> Done + Send + 'static) {
        let (tx, ctx) = (self.work.0.clone(), self.ctx.clone());
        self.busy += 1;
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    /// Take what the threads have ready.
    fn finish_work(&mut self) {
        while let Ok(done) = self.work.1.try_recv() {
            self.busy = self.busy.saturating_sub(1);
            match done {
                // Another folder was chosen meanwhile: that one is still due.
                Done::BackedUp(auto, _) if self.c.core.v2.auto_backup.as_ref() != Some(&auto) => {}
                Done::BackedUp(_, Ok(())) => self.c.core.backed_up(),
                Done::BackedUp(_, Err(e)) => self.toast(format!("{}: {e}", tr("The backup couldn't be written"))),
                Done::Packed(chat, r) => {
                    let story = chat == engine::chat::STORIES;
                    if let Err(e) = r.and_then(|p| if story { self.c.story_packed(p) } else { self.c.send_packed(&chat, p) }) {
                        self.toast(engine_text(&e));
                    } else if story {
                        self.toast(tr("Story shared").into());
                    } else if self.sel.as_ref() == Some(&chat) {
                        self.to_bottom = true;
                    }
                }
                Done::Saved(Ok(path)) => self.toast(format!("{}: {}", tr("Saved"), path.display())),
                Done::Saved(Err(e)) => self.toast(tr("Couldn't write the file").to_string() + &if e.is_empty() { e } else { format!(": {e}") }),
            }
        }
    }

    /// My own picture, sharp or blurred.
    pub fn wall(&mut self, ctx: &egui::Context, blur: bool) -> Option<egui::TextureHandle> {
        let c = &self.c;
        self.walls[blur as usize].get_or_insert_with(|| media::show(ctx, "wallpaper", &c.wallpaper()?, blur)).clone()
    }

    fn look_of(&self, id: &str) -> theme::Look {
        self.c.core.chats.get(id).and_then(|c| theme::Look::parse(&c.theme)).unwrap_or(self.look)
    }

    fn open_notes(&mut self) {
        let id = self.c.core.open_notes();
        self.open_chat(id);
    }

    fn join_dialog(&mut self, code: &str) {
        self.dialog = Dialog::Join { code: code.trim().into(), name: Core::invite_name(code.trim()).unwrap_or_default() };
    }

    /// Come to this chat from a notification.
    pub fn visit(&mut self, id: String) {
        if self.c.core.chats.contains_key(&id) {
            self.settings_open = false;
            self.open_chat(id);
        }
    }

    /// The window goes away but the app stays: nothing keeps watching, listening or playing.
    pub fn put_away(&mut self) {
        (self.webcam, self.rec, self.video, self.sound, self.once, self.viewing) = (None, None, None, None, None, None);
        self.story = None;
        // A call goes on, but unseen. A screen that is shown to the others was meant to be, and Windows puts a frame around it.
        self.pick = None;
        self.camera_off();
    }

    /// The chat whose conversation is on screen.
    pub fn is_open(&self, id: &str) -> bool {
        !self.settings_open && self.sel.as_deref() == Some(id)
    }

    fn toggle_pick(&mut self, id: String) {
        if !self.picked.remove(&id) {
            self.picked.insert(id);
        }
    }

    /// Actions for the ticked chats, in place of the title.
    fn selection_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if theme::icon_button(ui, icon::X, tr("Cancel")).clicked() {
                self.picked.clear();
            }
            ui.label(strong(&self.picked.len().to_string(), 18.0));
            if theme::icon_button(ui, icon::LIST_CHECKS, tr("Select all")).clicked() {
                self.picked = self.c.core.chats.keys().cloned().collect();
            }
            if theme::icon_button(ui, icon::CHECKS, tr("Mark as read")).clicked() {
                for id in std::mem::take(&mut self.picked) {
                    self.c.core.mark_read(&id);
                }
            }
            menu_icon(icon::TIMER).ui(ui, |ui| {
                ui.label(RichText::new(tr("Disappearing messages")).small());
                for t in TTL_CHOICES {
                    if ui.button(i18n::ttl(t)).clicked() {
                        for id in std::mem::take(&mut self.picked) {
                            if self.c.core.chats.get(&id).is_some_and(|c| c.ttl != t) {
                                self.c.core.set_ttl(&id, t);
                            }
                        }
                        ui.close();
                    }
                }
            });
            if self.picked.len() == 1 {
                let id = self.picked.first().cloned().unwrap_or_default();
                if theme::icon_button(ui, icon::PENCIL_SIMPLE, tr("Rename")).clicked() {
                    self.rename_dialog(&id);
                }
                if theme::icon_button(ui, icon::INFO, tr("Chat info")).clicked() {
                    self.picked.clear();
                    self.open_chat(id);
                    self.info_open = true;
                }
            }
            let archive = self.picked.iter().any(|id| self.c.core.chats.get(id).is_some_and(|c| !c.archived));
            if theme::icon_button(ui, icon::ARCHIVE, tr(if archive { "Archive" } else { "Unarchive" })).clicked() {
                for id in std::mem::take(&mut self.picked) {
                    self.c.core.set_archived(&id, archive);
                }
            }
            if !self.picked.is_empty() && theme::icon_button(ui, icon::TRASH, tr("Delete")).clicked() {
                self.dialog = Dialog::DeleteChats(self.picked.iter().cloned().collect());
            }
        });
    }

    fn open_link(&mut self, url: String) {
        if !crate::platform::open(url) {
            self.toast(tr("Nothing here can open this link").into());
        }
    }

    fn rename_dialog(&mut self, id: &str) {
        let name = title(&self.c.core, id);
        self.dialog = Dialog::Rename { id: id.to_string(), name };
    }

    fn open_chat(&mut self, id: String) {
        if self.sel.as_deref() != Some(&id) {
            match self.sel.clone() {
                Some(from) => self.stop_editing(&from),
                None => self.editing = None,
            }
            let old = std::mem::take(&mut self.input);
            if let Some(from) = self.sel.take().filter(|_| !old.trim().is_empty()) {
                self.drafts.insert(from, old);
            }
            self.input = self.drafts.remove(&id).unwrap_or_default();
            self.first_new = self.c.core.chats.get(&id).and_then(|c| {
                let new = c.msgs.iter().rev().filter(|m| !m.mine && !matches!(m.body, MsgBody::System(_)));
                new.take(c.unread as usize).last().map(|m| m.id.clone())
            });
            self.picker = None;
            self.opened = now();
            (self.shown, self.height, self.grew) = (PAGE, 0.0, false);
            (self.reply, self.rec, self.jump, self.pin) = (None, None, None, 0);
        }
        self.sel = Some(id);
        self.settings_open = false;
    }

    fn new_chat(&mut self) {
        self.dialog = Dialog::NewChat { name: String::new(), id: String::new(), err: String::new() };
    }

    fn shortcuts(&mut self, ctx: &egui::Context, out: &mut Out) {
        let key = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if key(Modifiers::COMMAND, Key::L) {
            out.lock = true;
        }
        if key(Modifiers::COMMAND, Key::N) {
            self.new_chat();
        }
        if key(Modifiers::COMMAND, Key::Comma) {
            self.settings_open = !self.settings_open;
        }
        if key(Modifiers::COMMAND, Key::K) {
            self.settings_open = false;
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique("search")));
        }
        // Dialogs close themselves on Esc.
        let free = matches!(self.dialog, Dialog::None) && self.webcam.is_none() && self.viewing.is_none() && self.once.is_none() && self.video.is_none() && self.story.is_none();
        if free && self.editing.is_some() && key(Modifiers::NONE, Key::Escape) {
            let id = self.sel.clone().unwrap_or_default();
            self.stop_editing(&id);
            return;
        }
        if free && (self.reply.is_some() || self.rec.is_some()) && key(Modifiers::NONE, Key::Escape) {
            (self.reply, self.rec) = (None, None);
            return;
        }
        if free && !self.picked.is_empty() && key(Modifiers::NONE, Key::Escape) {
            self.picked.clear();
        } else if free && self.archive && self.sel.is_none() && key(Modifiers::NONE, Key::Escape) {
            self.archive = false;
        } else if free && key(Modifiers::NONE, Key::Escape) && self.picker.take().is_none() && !std::mem::take(&mut self.info_open) {
            self.settings_open = false;
        }
    }

    fn rail(&mut self, ui: &mut egui::Ui, out: &mut Out, lock_off: bool) {
        let p = theme::of(ui);
        egui::Panel::left("rail").exact_size(68.0).resizable(false).frame(Frame::new().fill(p.mid).inner_margin(Margin::symmetric(14, 12))).show(ui, |ui| {
            let me = self.c.core.me.clone().unwrap_or_default();
            if avatar(ui, &mut self.pictures, &self.c.core, &me, 40.0).on_hover_text(tr("Profile")).clicked() {
                self.settings_open = true;
                self.form.page = crate::settings::Page::Profile;
            }
            ui.add_space(12.0);
            let marker = ui.painter().add(egui::Shape::Noop);
            let left = ui.max_rect().left() - 14.0;
            let chats = theme::icon_toggle(ui, icon::CHATS_CIRCLE, tr("Chats"), !self.settings_open);
            let mut at = chats.rect.center().y;
            if chats.clicked() {
                self.settings_open = false;
            }
            if theme::icon_button(ui, icon::PENCIL_SIMPLE, &format!("{}  (Ctrl+N)", tr("New chat"))).clicked() {
                self.new_chat();
            }
            if theme::icon_button(ui, icon::USERS_THREE, tr("New group")).clicked() {
                self.dialog = Dialog::NewGroup { name: String::new(), picks: BTreeSet::new() };
            }
            if theme::icon_button(ui, icon::BOOKMARK_SIMPLE, tr("Saved messages")).clicked() {
                self.open_notes();
            }
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                let gear = theme::icon_toggle(ui, icon::GEAR, &format!("{}  (Ctrl+,)", tr("Settings")), self.settings_open);
                if self.settings_open {
                    at = gear.rect.center().y;
                }
                if gear.clicked() {
                    self.settings_open = true;
                }
                out.lock |= !lock_off && theme::icon_button(ui, icon::LOCK_KEY, &format!("{}  (Ctrl+L)", tr("Lock"))).clicked();
                let (rect, r) = ui.allocate_exact_size(Vec2::new(40.0, 16.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 5.0, if self.c.online { theme::GREEN } else { theme::WARN });
                if !self.c.online {
                    r.on_hover_text(tr("Connecting…"));
                }
            });
            let y = theme::glide(ui.ctx(), egui::Id::unique("rail_marker"), at, 0.28);
            let bar = Rect::from_center_size(egui::pos2(left + 2.0, y), vec2(4.0, 26.0));
            ui.painter().set(marker, egui::Shape::rect_filled(bar, CornerRadius { ne: 3, se: 3, ..Default::default() }, p.primary));
        });
    }

    fn chat_list(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let frame = Frame::new().fill(p.low).inner_margin(Margin::symmetric(10, 12));
        egui::Panel::left("chats").default_size(320.0).size_range(260.0..=420.0).show_separator_line(false).frame(frame).show(ui, |ui| {
            self.call_card(ui);
            let (t, from) = (theme::appear(ui.ctx(), egui::Id::unique("chat_list"), 0.24), theme::mark(ui));
            ui.multiply_opacity(t);
            self.picked.retain(|id| self.c.core.chats.contains_key(id));
            let put_away = self.c.core.chats.values().filter(|c| c.archived).count();
            self.archive &= put_away > 0;
            if self.picked.is_empty() && self.archive {
                ui.horizontal(|ui| {
                    if theme::icon_button(ui, icon::ARROW_LEFT, tr("Back")).clicked() {
                        self.archive = false;
                    }
                    ui.label(strong(tr("Archived"), 20.0));
                });
            } else if self.picked.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    let online = self.c.online;
                    theme::enter(ui, egui::Id::unique(("title", online)), 0.25, vec2(0.0, 8.0), |ui| {
                        ui.set_min_height(30.0);
                        if online {
                            ui.label(strong("Ghosting", 22.0));
                        } else {
                            ui.add(egui::Spinner::new().size(16.0).color(p.muted));
                            ui.label(strong(tr("Connecting…"), 19.0));
                        }
                    });
                });
            } else {
                self.selection_bar(ui);
            }
            ui.add_space(8.0);
            self.update.bar(ui, self.c.core.v2.proxy.clone());
            self.backup_bar(ui);
            let hint = format!("{}  {}", icon::MAGNIFYING_GLASS, tr("Search"));
            ui.add(egui::TextEdit::singleline(&mut self.search).id(egui::Id::unique("search")).hint_text(hint).desired_width(f32::INFINITY).margin(Margin::symmetric(14, 9)));
            ui.add_space(6.0);
            let q = self.search.to_lowercase();
            if !self.c.core.chats.is_empty() && !self.archive && q.is_empty() {
                self.folders(ui);
                ui.add_space(6.0);
            }
            let top = q.is_empty() && !self.archive && self.folder == Folder::All;
            let core = &self.c.core;
            let mut order: Vec<(bool, u64, String)> =
                core.chats.iter().filter(|(k, c)| if !q.is_empty() { title(core, k).to_lowercase().contains(&q) } else if self.archive { c.archived } else { self.in_folder(k, c) }).map(|(k, c)| (c.pinned, c.last_ts(), k.clone())).collect();
            if self.hits.0 != q || self.hits.2.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
                self.hits = (q.clone(), core.search(&q), Some(Instant::now()));
            }
            order.sort_by(|a, b| b.cmp(a));
            let core_empty = self.c.core.chats.is_empty();
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if top {
                    self.story_row(ui);
                }
                if top && put_away > 0 {
                    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                    let hot = theme::fade(ui.ctx(), r.id.with("hot"), r.hovered() || r.has_focus(), 0.12);
                    let g = ui.painter();
                    g.rect_filled(rect, 14.0, theme::alpha(p.text, (16.0 * hot) as u8));
                    g.text(rect.left_center() + vec2(34.0, 0.0), Align2::CENTER_CENTER, icon::ARCHIVE, FontId::proportional(20.0), p.muted);
                    g.text(rect.left_center() + vec2(70.0, 0.0), Align2::LEFT_CENTER, tr("Archived"), theme::semibold(14.5), p.text);
                    g.text(rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, put_away, FontId::proportional(12.5), p.muted);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Archived")));
                    self.archive |= r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                }
                if order.is_empty() && self.hits.1.is_empty() && (put_away == 0 || !top) {
                    ui.add_space(30.0);
                    let text = if !q.is_empty() { tr("No results") } else if core_empty { tr("No chats yet") } else { tr("Nothing here") };
                    ui.vertical_centered(|ui| ui.label(RichText::new(text).color(p.muted)));
                }
                for (_, ts, id) in order {
                    let r = self.chat_row(ui, &id, ts);
                    if r.clicked() {
                        if !self.picked.is_empty() || ui.input(|i| i.modifiers.command) {
                            self.toggle_pick(id.clone());
                        } else {
                            self.open_chat(id.clone());
                        }
                    }
                    r.context_menu(|ui| {
                        let item = |ui: &mut egui::Ui, glyph: &str, label: &str| {
                            let clicked = ui.button(format!("{glyph}  {label}")).clicked();
                            if clicked {
                                ui.close();
                            }
                            clicked
                        };
                        let (pinned, muted) = self.c.core.chats.get(&id).map_or((false, false), |c| (c.pinned, c.muted));
                        if item(ui, icon::PUSH_PIN, if pinned { tr("Unpin") } else { tr("Pin") }) {
                            self.c.core.set_pinned(&id, !pinned);
                        }
                        if item(ui, if muted { icon::BELL } else { icon::BELL_SLASH }, if muted { tr("Unmute") } else { tr("Mute") }) {
                            self.c.core.set_muted(&id, !muted);
                        }
                        let archived = self.c.core.chats.get(&id).is_some_and(|c| c.archived);
                        if item(ui, icon::ARCHIVE, tr(if archived { "Unarchive" } else { "Archive" })) {
                            self.c.core.set_archived(&id, !archived);
                        }
                        if item(ui, icon::CHECK_SQUARE, tr("Select")) {
                            self.toggle_pick(id.clone());
                        }
                        if item(ui, icon::PENCIL_SIMPLE, tr("Rename")) {
                            self.rename_dialog(&id);
                        }
                        if item(ui, icon::INFO, tr("Chat info")) {
                            self.open_chat(id.clone());
                            self.info_open = true;
                        }
                        if item(ui, icon::CHECKS, tr("Mark as read")) {
                            self.c.core.mark_read(&id);
                        }
                        if item(ui, icon::TRASH, tr("Delete chat")) {
                            self.dialog = Dialog::DeleteChats(vec![id.clone()]);
                        }
                    });
                }
                if !self.hits.1.is_empty() {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.label(strong(tr("Messages"), 13.0).color(p.primary));
                    });
                    ui.add_space(4.0);
                }
                let mut go = None;
                for h in &self.hits.1 {
                    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
                    if ui.is_rect_visible(rect) {
                        let hot = theme::fade(ui.ctx(), r.id.with("hot"), r.hovered() || r.has_focus(), 0.12);
                        ui.painter().rect_filled(rect, 14.0, theme::alpha(p.text, (16.0 * hot) as u8));
                        let time = ui.painter().text(egui::pos2(rect.right() - 12.0, rect.top() + 17.0), Align2::RIGHT_CENTER, list_time(h.ts), FontId::proportional(12.0), p.muted);
                        let line = |y: f32, t: String, font: FontId, color: Color32, end: f32| {
                            let mut job = egui::text::LayoutJob::simple_singleline(t, font, color);
                            job.wrap = egui::text::TextWrapping::truncate_at_width(end - rect.left() - 12.0);
                            let g = ui.painter().layout_job(job);
                            ui.painter().galley(egui::pos2(rect.left() + 12.0, y - g.size().y / 2.0), g, color);
                        };
                        line(rect.top() + 17.0, title(&self.c.core, &h.chat), theme::semibold(14.0), p.text, time.left() - 8.0);
                        // Start a little before what was found, so it is visible in a long message.
                        let t: String = h.text.split_whitespace().collect::<Vec<_>>().join(" ");
                        let at = t.to_lowercase().find(&q).map_or(0, |b| t.to_lowercase()[..b].chars().count()).saturating_sub(12);
                        let cut: String = t.chars().skip(at).take(80).collect();
                        line(rect.top() + 37.0, if at > 0 { format!("…{cut}") } else { cut }, FontId::proportional(13.0), p.muted, rect.right() - 12.0);
                    }
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &h.text));
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        go = Some((h.chat.clone(), h.msg.clone()));
                    }
                }
                if let Some((chat, msg)) = go {
                    self.open_chat(chat);
                    self.jump_to(msg);
                }
            });
            theme::shift(ui, from, egui::emath::TSTransform::from_translation(vec2(-24.0 * (1.0 - t), 0.0)));
        });
    }

    fn in_folder(&self, id: &str, c: &Chat) -> bool {
        match self.folder {
            // Put into a folder by hand, it stays there.
            Folder::Mine(i) => self.c.core.v2.folders.get(i).is_some_and(|f| f.chats.contains(id)),
            _ if c.archived => false,
            Folder::All => true,
            // The one being read stays until another is opened.
            Folder::Unread => c.unread > 0 || self.sel.as_deref() == Some(id),
            Folder::People => c.group.is_none(),
            Folder::Groups => c.group.is_some(),
        }
    }

    fn folders(&mut self, ui: &mut egui::Ui) {
        let core = &self.c.core;
        let mine = &core.v2.folders;
        if matches!(self.folder, Folder::Mine(i) if i >= mine.len()) {
            self.folder = Folder::All;
        }
        let named = |f: Folder, label: &str| {
            let n = core.chats.iter().filter(|(id, c)| {
                let here = match f {
                    Folder::Mine(i) => mine[i].chats.contains(*id),
                    f => !c.archived && (f == Folder::People) == c.group.is_none(),
                };
                c.unread > 0 && here
            });
            (f, match n.count() {
                0 => label.to_string(),
                n => format!("{label} {n}"),
            })
        };
        let mut options = vec![(Folder::All, tr("All").into()), (Folder::Unread, tr("Unread").into()), named(Folder::People, tr("Personal")), named(Folder::Groups, tr("Groups"))];
        options.extend(mine.iter().enumerate().map(|(i, f)| named(Folder::Mine(i), &f.name)));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.style_mut().always_scroll_the_only_direction = true; // the wheel of a mouse only goes up and down
            let w = ui.available_width() - 40.0;
            egui::ScrollArea::horizontal().id_salt("folders").max_width(w).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| theme::segmented(ui, &mut self.folder, &options));
            // Changes the folder that is open, if it is one of my own.
            let at = if let Folder::Mine(i) = self.folder { Some(i) } else { None };
            if theme::icon_button(ui, if at.is_some() { icon::PENCIL_SIMPLE } else { icon::FOLDER_PLUS }, tr(if at.is_some() { "Edit folder" } else { "New folder" })).clicked() {
                let now = at.and_then(|i| self.c.core.v2.folders.get(i));
                self.dialog = Dialog::Folder { at, name: now.map_or(String::new(), |f| f.name.clone()), picks: now.map(|f| f.chats.iter().cloned().collect()).unwrap_or_default() };
            }
        });
    }

    /// One line of the list, painted by hand: it glides to its new place when the order changes.
    fn chat_row(&mut self, ui: &mut egui::Ui, id: &str, ts: u64) -> egui::Response {
        let p = theme::of(ui);
        let c = &self.c.core.chats[id];
        let (slot, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::click());
        let top = ui.min_rect().top();
        let y = theme::glide(ui.ctx(), resp.id.with(("y", id)), slot.top() - top, 0.34) + top;
        let rect = Rect::from_min_size(egui::pos2(slot.left(), y), slot.size());

        let picked = self.picked.contains(id);
        let open = self.sel.as_deref() == Some(id) && self.picked.is_empty();
        let hot = theme::fade(ui.ctx(), egui::Id::unique(("row_hot", id)), resp.hovered() || resp.has_focus(), 0.12);
        let on = theme::fade(ui.ctx(), egui::Id::unique(("row_on", id)), open || picked, 0.16);
        let g = ui.painter();
        g.rect_filled(rect, 16.0, theme::alpha(p.text, (16.0 * hot * (1.0 - on)) as u8));
        g.rect_filled(rect, 16.0, theme::alpha(p.strong, (if ui.visuals().dark_mode { 70.0 } else { 38.0 } * on) as u8));

        let face = Rect::from_center_size(egui::pos2(rect.left() + 34.0, rect.center().y), Vec2::splat(48.0));
        chat_face(ui, &mut self.pictures, &self.c.core, id, face);
        let tick = theme::bounce(ui.ctx(), egui::Id::unique(("row_tick", id)), picked, 0.28);
        if tick > 0.0 {
            g.circle_filled(face.center(), 24.0 * tick, p.strong);
            theme::glyph(g, face.center(), icon::CHECK, 22.0, tick, p.on_strong);
        }

        let (left, right) = (face.right() + 12.0, rect.right() - 12.0);
        let (line1, line2) = (rect.top() + 23.0, rect.top() + 45.0);
        let unread = c.unread > 0;
        let time = g.text(egui::pos2(right, line1), Align2::RIGHT_CENTER, list_time(ts), FontId::proportional(12.0), if unread { p.primary } else { p.muted });
        let mut end = time.left() - 6.0;
        if let Some(m) = c.msgs.last().filter(|m| m.mine && !matches!(m.body, MsgBody::System(_) | MsgBody::Deleted)) {
            end = g.text(egui::pos2(end, line1), Align2::RIGHT_CENTER, state_icon(m.state), FontId::proportional(14.0), if m.state == State::Read { theme::GREEN } else { p.primary }).left() - 6.0;
        }
        for (_, glyph) in [(c.pinned, icon::PUSH_PIN), (c.muted, icon::BELL_SLASH)].into_iter().filter(|(on, _)| *on) {
            end = g.text(egui::pos2(end, line1), Align2::RIGHT_CENTER, glyph, FontId::proportional(13.0), p.muted).left() - 6.0;
        }
        if c.verified {
            end = g.text(egui::pos2(end, line1), Align2::RIGHT_CENTER, icon::SEAL_CHECK, FontId::proportional(14.0), theme::GREEN).left() - 6.0;
        }
        let tag = self.c.on_team(id).then(|| g.layout_no_wrap("dev".into(), FontId::proportional(11.0), p.on_primary));
        end -= tag.as_ref().map_or(0.0, |t| t.size().x + 16.0);
        let line = |y: f32, text: String, font: FontId, color: Color32, end: f32| {
            let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width((end - left).max(10.0));
            let galley = g.layout_job(job);
            let after = left + galley.size().x;
            g.galley(egui::pos2(left, y - galley.size().y / 2.0), galley, color);
            after
        };
        let name = title(&self.c.core, id);
        let after = line(line1, name.clone(), theme::semibold(15.0), p.text, end);
        if let Some(t) = tag {
            let tag = Rect::from_min_size(egui::pos2(after + 6.0, line1 - 8.0), vec2(t.size().x + 10.0, 16.0));
            g.rect_filled(tag, 6.0, p.primary);
            g.galley(tag.center() - t.size() / 2.0, t, p.on_primary);
        }

        let mut end = right;
        let pop = theme::bounce(ui.ctx(), egui::Id::unique(("badge", id)), unread, 0.32);
        if pop > 0.0 {
            let count = if unread { c.unread.to_string() } else { String::new() };
            let (back, ink) = if c.muted { (theme::QUIET, Color32::WHITE) } else { (p.strong, p.on_strong) };
            let text = g.layout_no_wrap(count, theme::semibold(12.0), ink);
            let w = (text.size().x + 12.0).max(20.0);
            let badge = Rect::from_center_size(egui::pos2(right - w / 2.0, line2), vec2(w, 20.0) * pop);
            g.rect_filled(badge, 10.0, back);
            if unread {
                g.galley(badge.center() - text.size() / 2.0, text, ink);
            }
            end -= w + 8.0;
            if c.mentioned {
                let at = egui::pos2(end - 8.0, line2);
                g.circle_filled(at, 10.0 * pop, p.strong);
                g.text(at, Align2::CENTER_CENTER, icon::AT, FontId::proportional(13.0 * pop), p.on_strong);
                end -= 24.0;
            }
        }
        let font = FontId::proportional(13.5);
        // Who or what in its own colour, then the text.
        let mut job = egui::text::LayoutJob::default();
        let mut say = |t: &str, color: Color32| job.append(t, 0.0, egui::TextFormat::simple(font.clone(), color));
        if !c.accepted {
            say(tr("Wants to chat with you"), p.primary);
        } else if let Some(t) = typing(&self.c.core, id) {
            say(&t, p.primary);
        } else if let Some(draft) = self.drafts.get(id) {
            say(&format!("{}: ", tr("Draft")), p.error);
            say(&draft.replace('\n', " "), p.muted);
        } else if let Some(m) = c.msgs.last() {
            if !m.mine && c.group.is_some() && !matches!(m.body, MsgBody::System(_)) {
                say(&format!("{}: ", who(self.c.core.name_of(&m.sender))), p.text);
            }
            say(&summary(&self.c.core, m), p.muted);
        }
        job.wrap = egui::text::TextWrapping::truncate_at_width((end - left).max(10.0));
        let galley = g.layout_job(job);
        g.galley(egui::pos2(left, line2 - galley.size().y / 2.0), galley, p.muted);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn empty(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            let (look, photo) = (self.look, self.look.photo.then(|| self.wall(ui.ctx(), self.look.blur)).flatten());
            theme::wallpaper(ui.painter(), ui.max_rect().expand(20.0), ui.visuals().dark_mode, &look, photo.as_ref(), 1.0);
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.26);
                ghost(ui, &mut self.pictures, "boo", 150.0);
                ui.add_space(12.0);
                theme::floating_label(ui, tr("Select a chat to start messaging"));
                ui.add_space(10.0);
                if theme::primary_button(ui, &format!("{}  {}", icon::PENCIL_SIMPLE, tr("New chat")), 0.0).clicked() {
                    self.new_chat();
                }
            });
        });
    }

    fn conversation(&mut self, ui: &mut egui::Ui, id: &str) {
        let p = theme::of(ui);
        // It tells the other side, so only when someone is looking.
        if ui.input(|i| i.viewport().focused == Some(true)) {
            self.c.core.mark_read(id);
        }
        let (name, is_group, verified, ttl, members) = {
            let c = &self.c.core.chats[id];
            (title(&self.c.core, id), c.group.is_some(), c.verified, c.ttl, c.group.as_ref().map_or(0, |m| m.len()))
        };

        let callable = {
            let (core, c) = (&self.c.core, &self.c.core.chats[id]);
            c.accepted && !core.is_notes(id) && !core.is_blocked(id) && !c.left && (!is_group || members > 1)
        };
        let look = self.look_of(id);
        let skin = look.skin(ui.visuals().dark_mode);
        let photo = look.photo.then(|| self.wall(ui.ctx(), look.blur)).flatten();
        theme::wallpaper(ui.painter(), ui.available_rect_before_wrap(), ui.visuals().dark_mode, &look, photo.as_ref(), 1.0);
        let writing = typing(&self.c.core, id);
        // Floats like the composer below, with the wallpaper around it.
        egui::Panel::top("chat_head").show_separator_line(false).frame(Frame::new().inner_margin(Margin { left: 16, right: 16, top: 10, bottom: 6 })).show(ui, |ui| {
            Frame::new().fill(p.bubble).corner_radius(26).inner_margin(Margin { left: 6, right: 8, top: 5, bottom: 5 }).shadow(float()).show(ui, |ui| ui.horizontal(|ui| {
                let mut info = chat_avatar(ui, &mut self.pictures, &self.c.core, id, 40.0).clicked();
                let room = ui.available_width() - if callable { 230.0 } else { 150.0 };
                ui.vertical(|ui| {
                    ui.set_width(room);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if !is_group && ttl.is_none() && writing.is_none() {
                        ui.add_space(9.0); // one line: level with the picture
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.set_max_width(room - 24.0);
                        info |= ui.add(egui::Label::new(strong(&name, 16.5)).truncate().sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                        if verified {
                            ui.label(RichText::new(icon::SEAL_CHECK).color(theme::GREEN)).on_hover_text(tr("Verified"));
                        }
                        if self.c.on_team(id) {
                            theme::dev_tag(ui);
                        }
                    });
                    let mut sub = Vec::new();
                    if is_group {
                        sub.push(trf("%d members", &[&members.to_string()]));
                    }
                    if ttl.is_some() {
                        sub.push(format!("{} {}", icon::TIMER, i18n::ttl(ttl)));
                    }
                    if let Some(t) = &writing {
                        ui.label(RichText::new(t).small().color(skin.accent));
                    } else if !sub.is_empty() {
                        ui.label(RichText::new(sub.join(" · ")).small().color(p.muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    info |= theme::icon_toggle(ui, icon::INFO, tr("Chat info"), self.info_open).clicked();
                    if callable {
                        for (glyph, tip, video) in [(icon::VIDEO_CAMERA, "Video call", true), (icon::PHONE, "Voice call", false)] {
                            if theme::icon_button(ui, glyph, tr(tip)).clicked() {
                                if is_group {
                                    self.start_room(id, video);
                                } else {
                                    self.start_call(id, video);
                                }
                            }
                        }
                    }
                    self.ttl_menu(ui, id, ttl);
                    if self.busy > 0 {
                        ui.add(egui::Spinner::new().size(18.0).color(skin.accent)).on_hover_text(tr("Encrypting…"));
                    }
                });
                if info {
                    self.info_open = !self.info_open;
                }
            }));
        });

        self.room_bar(ui, id);
        self.pin_bar(ui, id);
        let accepted = self.c.core.chats[id].accepted;
        let blocked = self.c.core.is_blocked(id);
        let mut open = self.picker.is_some() && accepted && !blocked && !self.c.core.chats[id].left;
        let frame = Frame::new().fill(p.low).inner_margin(Margin::symmetric(16, 10));
        egui::Panel::bottom("picker").exact_size(280.0).resizable(false).frame(frame).show_collapsible(ui, &mut open, |ui| self.picker_panel(ui, id));
        egui::Panel::bottom("composer").show_separator_line(false).frame(Frame::new().inner_margin(Margin { left: 16, right: 16, top: 6, bottom: 14 })).show(ui, |ui| {
            if blocked {
                self.blocked_bar(ui, id, &name);
            } else if self.c.core.chats[id].left {
                theme::floating_label(ui, tr("You are no longer in this group"));
            } else if accepted {
                self.composer(ui, id);
            } else {
                self.request(ui, id, &name);
            }
        });
        // Dropped pictures are cleaned like ones picked from the gallery.
        let dropped: Vec<PathBuf> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.send_paths(id, dropped, true);
        }
        let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());

        egui::CentralPanel::default().frame(Frame::new().inner_margin(Margin::symmetric(20, 0))).show(ui, |ui| {
            if hovering {
                let text = format!("{}  {}", icon::UPLOAD_SIMPLE, tr("Drop files here to send them"));
                ui.centered_and_justified(|ui| ui.label(strong(text, 18.0).color(p.primary)));
                return;
            }
            let mut actions = Vec::new();
            let area = ui.max_rect();
            let t = theme::appear(ui.ctx(), egui::Id::unique(("chat", id)), 0.24);
            ui.multiply_opacity(t);
            let at = theme::mark(ui);
            // What came in at the bottom pushes the rest up softly.
            let time = ui.input(|i| i.time);
            let lift = self.lift.map_or(0.0, |(px, since)| px * (1.0 - egui::emath::easing::cubic_out(((time - since) as f32 / 0.26).min(1.0))));
            if lift > 0.0 {
                ui.ctx().request_repaint();
            } else {
                self.lift = None;
            }
            let total = self.c.core.chats[id].msgs.len();
            // Far enough back to show the message we are going to.
            if let Some((at, _, false)) = self.jump.as_ref() {
                match self.c.core.chats[id].msgs.iter().position(|m| m.id == *at) {
                    Some(i) => self.shown = self.shown.max(total - i + 20),
                    None => self.jump = None,
                }
            }
            let start = total.saturating_sub(self.shown);
            ui.spacing_mut().scroll.fade.strength = 0.0; // its soft edge is drawn in the panel's colour, over the wallpaper
            let mut scroll = egui::ScrollArea::vertical().id_salt(id).auto_shrink(false).stick_to_bottom(true);
            if std::mem::take(&mut self.grew) {
                // Older messages joined above since the last frame: measured below, applied here.
                scroll = scroll.vertical_scroll_offset(self.height);
            }
            // Already there: the list follows by itself.
            let to_bottom = std::mem::take(&mut self.to_bottom) && self.end.as_ref().is_none_or(|e| e.0 != id || !e.2);
            let out = scroll.show(ui, |ui| {
                let from = theme::mark(ui);
                let max_w = (ui.available_width() * 0.7).clamp(220.0, 580.0);
                let core = &self.c.core;
                let chat = &core.chats[id];
                let msgs = &chat.msgs;
                let mut last_day = String::new();
                for (i, m) in msgs.iter().enumerate().skip(start) {
                    let day = day_label(m.ts);
                    if day != last_day {
                        ui.add_space(12.0);
                        theme::floating_label(ui, &day);
                        ui.add_space(6.0);
                        last_day = day;
                    }
                    if let MsgBody::System(t) = &m.body {
                        theme::floating_label(ui, &engine_text(t));
                        continue;
                    }
                    if self.first_new.as_ref() == Some(&m.id) {
                        ui.add_space(8.0);
                        theme::floating_label(ui, tr("New messages"));
                        ui.add_space(4.0);
                    }
                    // consecutive messages from the same person sit closer and share a side, like Signal
                    let same = |o: Option<&Msg>| o.is_some_and(|o| o.sender == m.sender && !matches!(o.body, MsgBody::System(_)) && day_label(o.ts) == last_day);
                    let run = (same(i.checked_sub(1).and_then(|i| msgs.get(i))), same(msgs.get(i + 1)));
                    ui.add_space(if run.0 { 0.0 } else { 8.0 });
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let layout = if m.mine { Layout::top_down(Align::Max) } else { Layout::top_down(Align::Min) };
                    let sender = (is_group && !m.mine && !run.0).then(|| who(core.name_of(&m.sender)));
                    let b = Bubble { id, m, sender, run, max_w, chat, client: &self.c, sound: self.sound.as_ref(), skin, corner: self.corner as f32 };
                    let glow = self.jump.as_mut().filter(|j| j.0 == m.id).map(|j| {
                        if !std::mem::replace(&mut j.2, true) {
                            j.1 = Instant::now();
                            let at = Rect::from_min_size(ui.cursor().min, vec2(10.0, 60.0));
                            ui.scroll_to_rect(at, Some(Align::Center));
                        }
                        (1.0 - j.1.elapsed().as_secs_f32() / 1.8).max(0.0)
                    });
                    let marker = ui.painter().add(egui::Shape::Noop);
                    let top = ui.cursor().top();
                    let gutter = if is_group && !m.mine { 42 } else { 0 };
                    ui.with_layout(layout, |ui| Frame::new().outer_margin(Margin { left: gutter, ..Default::default() }).show(ui, |ui| {
                        if m.ts >= self.opened && !m.id.is_empty() {
                            let id = egui::Id::unique(("msg", &m.id, m.mine));
                            let (from, side, top) = (theme::mark(ui), ui.max_rect().x_range(), ui.cursor().top());
                            theme::enter(ui, id, 0.2, Vec2::ZERO, |ui| b.show(ui, &mut self.pictures, &mut actions));
                            // It grows out of the corner it was sent from.
                            let corner = egui::pos2(if m.mine { side.max } else { side.min }, ui.min_rect().bottom().max(top));
                            theme::shift(ui, from, theme::scaled(corner, 0.8 + 0.2 * theme::pop(ui.ctx(), id, 0.34, 0.0)));
                        } else {
                            b.show(ui, &mut self.pictures, &mut actions);
                        }
                    }));
                    if gutter > 0 && !run.1 {
                        let at = Rect::from_min_size(egui::pos2(ui.max_rect().left(), ui.min_rect().bottom() - 34.0), Vec2::splat(34.0));
                        face(ui, &mut self.pictures, core, &m.sender, at);
                    }
                    if let Some(g) = glow.filter(|g| *g > 0.0) {
                        let row = Rect::from_x_y_ranges(ui.max_rect().x_range(), top - 3.0..=ui.min_rect().bottom() + 3.0);
                        ui.painter().set(marker, egui::Shape::rect_filled(row, 14.0, theme::alpha(p.strong, (70.0 * g) as u8)));
                        ui.ctx().request_repaint();
                    }
                }
                ui.add_space(8.0);
                if to_bottom {
                    ui.scroll_to_cursor(Some(Align::BOTTOM));
                }
                theme::shift(ui, from, egui::emath::TSTransform::from_translation(vec2(0.0, lift)));
            });
            theme::shift(ui, at, egui::emath::TSTransform::from_translation(vec2((1.0 - t) * 28.0, 0.0)));
            let offset = out.state.clamped_offset().y;
            let tall = out.content_size.y;
            if let Some((_, was, true)) = self.end.as_ref().filter(|e| e.0 == id && t >= 1.0 && !self.grew && self.height >= 0.0) {
                // Only as far as the list really had to move: a short chat just grows downwards.
                let more = (tall - was).min(tall - out.inner_rect.height());
                if theme::MOTION.load(std::sync::atomic::Ordering::Relaxed) && (1.0..600.0).contains(&more) {
                    self.lift = Some((lift + more, time));
                    ui.ctx().request_discard("a message joined below");
                }
            }
            self.end = Some((id.to_string(), tall, tall - out.inner_rect.height() - offset < 2.0 || tall <= out.inner_rect.height()));
            // Near the top: bring in older ones, then keep what is on screen where it is.
            if self.height < 0.0 {
                self.height = offset + out.content_size.y + self.height;
                self.grew = true;
                ui.ctx().request_discard("older messages joined above");
            } else if start > 0 && offset < 300.0 && t >= 1.0 {
                self.shown += PAGE;
                self.height = -out.content_size.y;
                ui.ctx().request_repaint();
            }
            let up = theme::fade(ui.ctx(), egui::Id::unique("to_bottom"), out.content_size.y - out.inner_rect.height() - offset > 240.0, 0.16);
            if up > 0.0 {
                let c = egui::pos2(area.right() - 26.0, area.bottom() - 30.0 + 14.0 * (1.0 - up));
                let r = ui.interact(Rect::from_center_size(c, Vec2::splat(40.0)), egui::Id::unique("to_bottom_button"), Sense::click());
                let g = ui.painter();
                g.circle_filled(c + vec2(0.0, 2.0), 20.0, Color32::from_black_alpha((50.0 * up) as u8));
                g.circle_filled(c, 20.0, theme::alpha(p.bubble, (255.0 * up) as u8));
                g.text(c, Align2::CENTER_CENTER, icon::CARET_DOWN, FontId::proportional(20.0), theme::alpha(p.text, (255.0 * up) as u8));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Newest message")));
                if r.on_hover_text(tr("Newest message")).clicked() {
                    self.to_bottom = true;
                }
            }
            for a in actions {
                match a {
                    MsgAction::Save { id: msg, name } => self.save_file(id, &msg, &name),
                    MsgAction::Fetch(msg) => self.c.core.fetch(id, &msg),
                    MsgAction::Once(msg) => {
                        let film = self.c.core.chats[id].msgs.iter().any(|m| m.id == msg && m.body.once_video());
                        match self.c.open_once(id, &msg) {
                            Ok(b) => {
                                let again = self.c.core.chats[id].msgs.iter().any(|m| m.id == msg && m.body.is_once());
                                let note = if again { "One look left" } else { "Gone when you close it" };
                                self.sound = None;
                                if film {
                                    self.video = Some((Video::open(ui.ctx().clone(), b), None, Some(note)));
                                } else {
                                    self.once = media::show(ui.ctx(), "once", &b, false).map(|t| (t, note));
                                    if self.once.is_none() {
                                        self.toast(tr("Couldn't read the file").into());
                                    }
                                }
                            }
                            Err(e) => self.toast(engine_text(&e)),
                        }
                    }
                    MsgAction::Vote(msg, choices) => self.c.core.vote(id, &msg, &choices),
                    MsgAction::ClosePoll(msg) => self.c.core.close_poll(id, &msg),
                    MsgAction::Voters(msg) => {
                        let core = &self.c.core;
                        if let Some(MsgBody::Poll(p)) = core.chats[id].msgs.iter().find(|m| m.id == msg).map(|m| &m.body) {
                            let names = |i: usize| p.votes.iter().filter(|(_, v)| v.contains(&(i as u8))).map(|(a, _)| who(core.name_of(a))).collect();
                            self.dialog = Dialog::Voters { question: p.question.clone(), options: p.options.iter().enumerate().map(|(i, o)| (o.clone(), names(i))).collect() };
                        }
                    }
                    MsgAction::Contact(who, name) => self.visit_contact(who, name),
                    MsgAction::Pin(msg, on) => self.c.core.pin(id, &msg, on),
                    MsgAction::Join(code) => self.join_dialog(&code),
                    MsgAction::View(key) => self.viewing = Some(key),
                    // Message text is not cleared later: the person chose to take it elsewhere.
                    MsgAction::Copy(text) => crate::platform::copy(&text),
                    MsgAction::Open(url) if self.c.uses_tor() => self.dialog = Dialog::Open(url),
                    MsgAction::Open(url) => self.open_link(url),
                    MsgAction::Reply(msg) => {
                        self.stop_editing(id);
                        self.reply = Some(msg);
                        ui.memory_mut(|m| m.request_focus(egui::Id::unique("message")));
                    }
                    MsgAction::Edit(msg, text) => {
                        if self.editing.is_none() && !self.input.trim().is_empty() {
                            self.drafts.insert(id.to_string(), std::mem::take(&mut self.input));
                        }
                        (self.editing, self.reply, self.input) = (Some(msg), None, text);
                        ui.memory_mut(|m| m.request_focus(egui::Id::unique("message")));
                    }
                    MsgAction::Forward(msg) => self.dialog = Dialog::Forward { chat: id.to_string(), id: msg, picks: BTreeSet::new() },
                    MsgAction::React(msg, emoji) => self.c.core.react(id, &msg, emoji),
                    MsgAction::ReactSame(msg, emoji) => self.c.core.react(id, &msg, &emoji),
                    MsgAction::Delete { id: msg, mine } => self.dialog = Dialog::DeleteMsg { chat: id.to_string(), id: msg, mine },
                    MsgAction::Jump(msg) => self.jump_to(msg),
                    MsgAction::Sound(key, msg) => match self.sound.as_ref().filter(|s| s.key == key) {
                        Some(s) => s.toggle(),
                        None => {
                            self.sound = None; // the old one stops first
                            self.sound = self.c.content(id, &msg).and_then(|b| Playing::start(key, b));
                            if self.sound.is_none() {
                                self.toast(tr("Can't play this file").into());
                            }
                        }
                    },
                    MsgAction::Seek(part) => {
                        if let Some(s) = &self.sound {
                            s.seek(part);
                        }
                    }
                    MsgAction::Video(msg) => {
                        self.sound = None;
                        self.video = self.c.content(id, &msg).map(|b| (Video::open(ui.ctx().clone(), b), None, None));
                    }
                }
            }
        });
    }

    /// The newest pinned message; each click goes there and shows the one before.
    fn pin_bar(&mut self, ui: &mut egui::Ui, id: &str) {
        let pins = self.c.core.pins(id);
        if pins.is_empty() {
            return;
        }
        let at = pins.len() - 1 - self.pin % pins.len();
        let (msg, text) = (pins[at].id.clone(), summary(&self.c.core, pins[at]));
        let name = if pins.len() > 1 { format!("{} {}/{}", tr("Pinned message"), at + 1, pins.len()) } else { tr("Pinned message").into() };
        let p = theme::of(ui);
        let r = egui::Panel::top("chat_pins").show_separator_line(false).frame(Frame::new().inner_margin(Margin { left: 16, right: 16, top: 0, bottom: 6 })).show(ui, |ui| {
            Frame::new().fill(p.bubble).corner_radius(18).inner_margin(Margin::symmetric(14, 6)).shadow(float()).show(ui, |ui| ui.horizontal(|ui| {
                ui.set_height(34.0);
                ui.label(RichText::new(icon::PUSH_PIN).size(18.0).color(p.primary));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add(egui::Label::new(strong(&name, 12.5).color(p.primary)).selectable(false));
                    ui.add(egui::Label::new(RichText::new(&text).size(13.5)).truncate().selectable(false));
                });
                ui.set_width(ui.available_width());
            })).response
        }).inner;
        let r = r.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}: {text}")));
        if r.clicked() {
            self.jump_to(msg);
            self.pin += 1;
        }
    }

    /// Somebody from a message: straight to our chat, or first the question whether to add them.
    fn visit_contact(&mut self, id: String, name: String) {
        if self.c.core.chats.contains_key(&id) {
            self.open_chat(id);
        } else if Some(&id) != self.c.core.me.as_ref() {
            self.dialog = Dialog::NewChat { name, id, err: String::new() };
        }
    }

    /// Back to what was being typed before.
    fn stop_editing(&mut self, chat: &str) {
        if self.editing.take().is_some() {
            self.input = self.drafts.remove(chat).unwrap_or_default();
        }
    }

    fn blocked_bar(&mut self, ui: &mut egui::Ui, id: &str, name: &str) {
        let p = theme::of(ui);
        Frame::new().fill(p.bubble).corner_radius(20).inner_margin(Margin::symmetric(18, 14)).shadow(float()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let w = ui.available_width() - 150.0;
                ui.allocate_ui_with_layout(vec2(w, 36.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_width(w);
                    ui.add(egui::Label::new(strong(trf("You blocked %s", &[name]), 15.0)).truncate());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::primary_button(ui, tr("Unblock"), 130.0).clicked() {
                        self.c.core.set_blocked(id, false);
                    }
                });
            });
        });
    }

    fn jump_to(&mut self, msg: String) {
        self.jump = Some((msg, Instant::now(), false));
    }

    fn ttl_menu(&mut self, ui: &mut egui::Ui, id: &str, ttl: Option<u64>) {
        let glyph = if ttl.is_some() { icon::TIMER } else { icon::CLOCK_COUNTDOWN };
        menu_icon(glyph).ui(ui, |ui| self.ttl_choices(ui, id, ttl)).0.on_hover_text(tr("Disappearing messages"));
    }

    fn ttl_choices(&mut self, ui: &mut egui::Ui, id: &str, ttl: Option<u64>) {
        ui.label(strong(tr("Disappearing messages"), 13.0));
        for t in TTL_CHOICES {
            if ui.selectable_label(t == ttl, i18n::ttl(t)).clicked() {
                if t != ttl {
                    self.c.core.set_ttl(id, t);
                }
                ui.close();
            }
        }
    }

    /// Someone not in the contacts wrote first.
    fn request(&mut self, ui: &mut egui::Ui, id: &str, name: &str) {
        let p = theme::of(ui);
        Frame::new().fill(p.bubble).corner_radius(20).inner_margin(Margin::symmetric(18, 14)).shadow(float()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(strong(trf("%s wants to chat with you", &[name]), 15.0));
            let text = tr("They won't know you've seen this until you accept.");
            ui.add(egui::Label::new(RichText::new(text).small().color(p.muted)).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::primary_button(ui, tr("Accept"), 120.0).clicked() {
                    self.c.core.accept_chat(id);
                }
                if theme::pill_button(ui, tr("Delete"), true).clicked() {
                    self.dialog = Dialog::DeleteChats(vec![id.to_string()]);
                }
                if theme::pill_button(ui, tr("Block"), true).clicked() {
                    self.dialog = Dialog::Block { id: id.to_string(), delete: true };
                }
            });
        });
    }

    /// What the next message answers, above the text field.
    fn reply_bar(&mut self, ui: &mut egui::Ui, id: &str) {
        let p = theme::of(ui);
        let editing = self.editing.is_some();
        let Some(m) = self.editing.as_ref().or(self.reply.as_ref()).and_then(|r| self.c.core.chats[id].msgs.iter().rfind(|m| m.id == *r)) else {
            self.stop_editing(id);
            self.reply = None;
            return;
        };
        let title = if editing {
            format!("{}  {}", icon::PENCIL_SIMPLE, tr("Edit message"))
        } else {
            format!("{}  {}", icon::ARROW_BEND_UP_LEFT, trf("Reply to %s", &[&who(self.c.core.name_of(&m.sender))]))
        };
        let text = summary(&self.c.core, m);
        let mut close = false;
        theme::unfold(ui, egui::Id::unique("reply_bar"), |ui| Frame::new().inner_margin(Margin { left: 12, right: 2, top: 4, bottom: 0 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let w = ui.available_width() - 50.0;
                ui.allocate_ui_with_layout(vec2(w, 38.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(strong(title, 13.0).color(p.primary));
                    ui.add(egui::Label::new(RichText::new(text).size(13.0).color(p.muted)).truncate());
                });
                close = theme::icon_button(ui, icon::X, tr("Cancel")).clicked();
            });
        }));
        if close {
            self.stop_editing(id);
            self.reply = None;
        }
    }

    /// The microphone is on: time, loudness, throw away or send.
    fn recording(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(rec) = &self.rec else { return };
        if rec.failed() {
            self.rec = None;
            self.toast(tr("No microphone found, or Windows doesn't let this app use it").into());
            return;
        }
        ui.ctx().request_repaint();
        let p = theme::of(ui);
        let (length, level) = (rec.length(), theme_level(ui, rec.level()));
        let mut done = (false, length >= MAX_VOICE);
        Frame::new().fill(p.bubble).corner_radius(24).inner_margin(Margin::symmetric(8, 3)).shadow(float()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                done.0 = theme::icon_button(ui, icon::TRASH, tr("Cancel")).clicked();
                let (r, _) = ui.allocate_exact_size(vec2(30.0, 40.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 6.0 + 9.0 * level, theme::alpha(p.error, 60));
                ui.painter().circle_filled(r.center(), 5.0, p.error);
                ui.label(strong(clock(length), 15.0));
                ui.label(RichText::new(tr("Recording…")).small().color(p.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    done.1 |= theme::primary_button(ui, &format!("{}  {}", icon::PAPER_PLANE_RIGHT, tr("Send")), 110.0).clicked();
                });
            });
        });
        if done.0 {
            self.rec = None;
        } else if done.1 {
            if let Some(wav) = self.rec.take().and_then(Recorder::finish) {
                self.c.core.send_file(id, "voice_message.wav".into(), &wav);
                self.to_bottom = true;
            }
        }
    }

    fn composer(&mut self, ui: &mut egui::Ui, id: &str) {
        if self.rec.is_some() {
            self.recording(ui, id);
            return;
        }
        let p = theme::of(ui);
        let skin = self.look_of(id).skin(ui.visuals().dark_mode);
        self.mention_picker(ui, id);
        ui.horizontal(|ui| {
            let ready = theme::fade(ui.ctx(), egui::Id::unique("can_send"), self.editing.is_some() || !self.input.trim().is_empty(), 0.16);
            let focus = theme::fade(ui.ctx(), egui::Id::unique("composing"), ui.memory(|m| m.has_focus(egui::Id::unique("message"))), 0.16);
            let mut send = false;
            let frame = Frame::new().fill(p.bubble).corner_radius(24).inner_margin(Margin::symmetric(6, 3)).shadow(float()).stroke(egui::Stroke::new(1.5, theme::alpha(p.primary, (150.0 * focus) as u8)));
            let inner = ui.available_width() - 54.0 - 15.0;
            let island = frame.show(ui, |ui| {
            ui.set_width(inner);
            ui.vertical(|ui| {
            let waiting = self.c.core.v2.later.iter().filter(|l| l.chat == id).count();
            if waiting > 0 {
                let text = RichText::new(format!("{}  {} · {waiting}", icon::CLOCK, tr("Scheduled messages"))).size(13.0).color(p.primary);
                if ui.add(egui::Button::new(text).frame(false)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.dialog = Dialog::Scheduled(id.into());
                }
            }
            self.reply_bar(ui, id);
            ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            menu_icon(icon::PAPERCLIP).ui(ui, |ui| {
                ui.set_min_width(190.0);
                let item = |ui: &mut egui::Ui, glyph: &str, color: u32, text: &str| {
                    let c = Color32::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
                    let mut job = egui::text::LayoutJob::default();
                    job.append(glyph, 0.0, egui::TextFormat::simple(egui::FontId::proportional(22.0), c));
                    job.append(text, 12.0, egui::TextFormat::simple(egui::FontId::proportional(15.0), ui.visuals().text_color()));
                    let clicked = ui.add(egui::Button::new(job).min_size(Vec2::new(180.0, 38.0)).fill(Color32::TRANSPARENT)).clicked();
                    if clicked {
                        ui.close();
                    }
                    clicked
                };
                if item(ui, icon::CAMERA, 0xD5577B, tr("Camera")) {
                    self.webcam = Some(Webcam { camera: Some(Camera::open(ui.ctx().clone())), live: None, shot: None, looks: 0, failed: false, leaving: None, story: false });
                }
                if item(ui, icon::IMAGE, 0x8E5BD9, tr("Gallery")) {
                    let kinds: Vec<&str> = media::PICTURES.iter().chain(&media::VIDEOS).copied().collect();
                    if let Some(f) = rfd::FileDialog::new().add_filter(tr("Pictures and videos"), &kinds).pick_files() {
                        // One can be written and drawn on first.
                        if let [one] = &f[..] {
                            let shot = pick_shot(ui.ctx(), one);
                            self.webcam = Some(Webcam { camera: None, live: None, failed: shot.is_none(), shot, looks: 0, leaving: None, story: false });
                        } else {
                            self.send_paths(id, f, true);
                        }
                    }
                }
                if item(ui, icon::FILE, 0x2C6BED, tr("File")) {
                    if let Some(f) = rfd::FileDialog::new().pick_file() {
                        self.send_paths(id, vec![f], false);
                    }
                }
                if item(ui, icon::USER, 0xC97320, tr("Contact")) {
                    self.dialog = Dialog::Contact { chat: id.into(), picks: BTreeSet::new() };
                }
                if item(ui, icon::CHART_BAR_HORIZONTAL, 0x2E9E5B, tr("Poll")) {
                    self.dialog = Dialog::Poll { question: String::new(), options: vec![String::new(); 2], multi: false };
                }
            })
            .0
            .on_hover_text(tr("Attach"));

            let edit_id = egui::Id::unique("message");
            let width = ui.available_width() - 44.0;
            let edit = egui::TextEdit::multiline(&mut self.input)
                .id(edit_id)
                .desired_rows(1)
                .hint_text(tr("Message"))
                .desired_width(width)
                .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                .frame(Frame::NONE)
                .margin(Margin::symmetric(8, 10));
            let r = egui::ScrollArea::vertical().id_salt("input").min_scrolled_height(40.0).max_height(150.0).max_width(width).show(ui, |ui| ui.add(edit)).inner;
            if r.changed() && !self.input.trim().is_empty() && self.editing.is_none() {
                self.c.core.set_typing(id);
            }
            if theme::icon_toggle(ui, icon::SMILEY, tr("Emoji, stickers, GIF"), self.picker.is_some()).clicked() {
                self.picker = if self.picker.is_some() { None } else { Some(Tab::Emoji) };
            }
            r
            }).inner
            }).inner
            });
            let r = island.inner;
            let rect = Rect::from_min_size(island.response.rect.right_bottom() + vec2(8.0, -47.0), Vec2::splat(46.0));
            let b = ui.interact(rect, egui::Id::unique("send_or_record"), Sense::click());
            let hot = theme::fade(ui.ctx(), b.id.with("hot"), b.hovered() || b.has_focus(), 0.12);
            let down = theme::fade(ui.ctx(), b.id.with("down"), b.is_pointer_button_down_on(), 0.07);
            let size = 23.0 + hot - 2.0 * down;
            ui.painter().circle_filled(rect.center(), size, theme::mix(skin.strong, Color32::WHITE, 0.12 * hot));
            for (glyph, t) in [(icon::MICROPHONE, 1.0 - ready), (icon::PAPER_PLANE_RIGHT, ready)] {
                if t > 0.0 {
                    theme::glyph(ui.painter(), rect.center(), glyph, 21.0, 0.4 + 0.6 * t, theme::alpha(Color32::WHITE, (255.0 * t) as u8));
                }
            }
            let typed = self.editing.is_some() || !self.input.trim().is_empty();
            let label = if typed { tr("Send") } else { tr("Record a voice message") };
            b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            let b = b.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label);
            if typed && self.editing.is_none() {
                b.context_menu(|ui| {
                    if ui.button(format!("{}  {}", icon::CLOCK, tr("Send later"))).clicked() {
                        use chrono::Timelike;
                        let soon = chrono::Local::now() + chrono::Duration::hours(1);
                        let day = (soon.date_naive() - chrono::Local::now().date_naive()).num_days();
                        self.dialog = Dialog::Later { chat: id.into(), text: self.input.trim().into(), day, hour: soon.hour(), minute: soon.minute() };
                        ui.close();
                    }
                });
            }
            if b.clicked() {
                if typed {
                    send = true;
                } else {
                    self.sound = None;
                    self.rec = Some(Recorder::start());
                    return;
                }
            }
            let enter = r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
            if enter || send {
                let text = self.input.trim().to_string();
                if let Some(msg) = self.editing.clone() {
                    if !text.is_empty() {
                        self.stop_editing(id);
                        self.c.core.edit_message(id, &msg, &text);
                    }
                    r.request_focus();
                    return;
                }
                self.input.clear();
                if !text.is_empty() {
                    self.c.core.send_reply(id, text, self.reply.take());
                    self.first_new = None;
                    self.to_bottom = true;
                }
                r.request_focus();
            }
        });
    }

    /// Offers the people of the group while "@…" is being typed. Enter or Tab takes the first.
    fn mention_picker(&mut self, ui: &mut egui::Ui, id: &str) {
        let edit = egui::Id::unique("message");
        let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), edit).filter(|_| ui.memory(|m| m.has_focus(edit))) else { return };
        let Some(at) = state.cursor.char_range().filter(|r| r.is_empty()).map(|r| usize::from(r.primary.index)) else { return };
        let people: Vec<(String, String)> = self.c.core.members(id).map(|m| (m.clone(), title(&self.c.core, m))).collect();
        let Some((start, found)) = mention(&self.input, at, &people) else { return };
        let mut pick = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab) || i.consume_key(Modifiers::NONE, Key::Enter)).then_some(0);
        let p = theme::of(ui);
        Frame::new().fill(p.bubble).corner_radius(18).inner_margin(Margin::same(6)).shadow(float()).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, who) in found.iter().enumerate() {
                let (rect, r) = ui.allocate_exact_size(vec2(300.0, 40.0), Sense::click());
                let hot = r.hovered() || n == 0;
                ui.painter().rect_filled(rect, 12.0, theme::alpha(p.text, if hot { 16 } else { 0 }));
                face(ui, &mut self.pictures, &self.c.core, &who.0, Rect::from_center_size(rect.left_center() + vec2(22.0, 0.0), Vec2::splat(28.0)));
                let mut job = egui::text::LayoutJob::simple_singleline(who.1.clone(), FontId::proportional(14.5), p.text);
                job.wrap = egui::text::TextWrapping::truncate_at_width(240.0);
                let t = ui.painter().layout_job(job);
                ui.painter().galley(egui::pos2(rect.left() + 46.0, rect.center().y - t.size().y / 2.0), t, p.text);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &who.1));
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    pick = Some(n);
                }
            }
        });
        ui.add_space(4.0);
        if let Some((_, name)) = pick.and_then(|n| found.get(n)) {
            let byte = |c: usize| self.input.char_indices().nth(c).map_or(self.input.len(), |(b, _)| b);
            let (from, to) = (byte(start), byte(at));
            self.input.replace_range(from..to, &format!("@{name} "));
            let end = start + name.chars().count() + 2;
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(end))));
            state.store(ui.ctx(), edit);
            ui.memory_mut(|m| m.request_focus(edit));
        }
    }

    fn insert_emoji(&mut self, ctx: &egui::Context, emoji: char) {
        let at = egui::TextEdit::load_state(ctx, egui::Id::unique("message"))
            .and_then(|s| s.cursor.char_range())
            .map_or(usize::MAX, |r| r.primary.index.into());
        let byte = self.input.char_indices().nth(at).map_or(self.input.len(), |(b, _)| b);
        self.input.insert(byte, emoji);
    }

    fn picker_panel(&mut self, ui: &mut egui::Ui, id: &str) {
        // Still drawn while it slides away.
        let closing = self.picker.is_none();
        let mut tab = self.picker.unwrap_or(Tab::Emoji);
        theme::segmented(ui, &mut tab, &[(Tab::Emoji, tr("Emoji").into()), (Tab::Stickers, tr("Stickers").into()), (Tab::Gif, "GIF".into())]);
        if closing {
            return;
        }
        self.picker = Some(tab);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match tab {
            Tab::Emoji => {
                if self.emoji.is_empty() {
                    self.emoji = known_emoji(ui.ctx());
                }
                let mut picked = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    for &e in &self.emoji {
                        let b = egui::Button::new(RichText::new(e.to_string()).size(24.0)).fill(Color32::TRANSPARENT).min_size(Vec2::splat(40.0));
                        if ui.add(b).clicked() {
                            picked = Some(e);
                        }
                    }
                });
                if let Some(e) = picked {
                    self.insert_emoji(ui.ctx(), e);
                }
            }
            Tab::Stickers => {
                ui.horizontal_wrapped(|ui| {
                    for mood in media::STICKERS {
                        let Some(pic) = self.pictures.get(ui.ctx(), hash(("sticker", mood)), false, || Some(media::sticker_png(mood))) else { continue };
                        let image = egui::Image::new(pic.frame(ui)).fit_to_exact_size(Vec2::splat(92.0_f32.min((ui.max_rect().width() - 6.0 * 20.0) / 6.0).max(64.0)));
                        if ui.add(egui::Button::image(image).fill(Color32::TRANSPARENT)).on_hover_text(mood).clicked() {
                            self.c.core.send_file(id, format!("sticker_{mood}.png"), &media::sticker_png(mood));
                            self.picker = None;
                        }
                    }
                });
            }
            Tab::Gif => self.gif_tab(ui, id),
        });
    }

    /// GIFs already in your chats, plus any from this computer. No online search: it would leak what you look for.
    fn gif_tab(&mut self, ui: &mut egui::Ui, id: &str) {
        if theme::pill_button(ui, &format!("{}  {}", icon::PLUS, tr("Add a GIF")), false).clicked() {
            if let Some(f) = rfd::FileDialog::new().add_filter("GIF", &["gif"]).pick_file() {
                self.send_paths(id, vec![f], true);
                self.picker = None;
                return;
            }
        }
        let mut seen = BTreeSet::new();
        let gifs: Vec<(u64, &FileRef)> = self
            .c
            .core
            .chats
            .values()
            .flat_map(|c| c.msgs.iter())
            .filter_map(|m| match &m.body {
                MsgBody::File { name, file, once: false, more, .. } if media::is_gif(name) && more.is_empty() && file.state == FileState::Ready => Some((hash(&file.id), file)),
                _ => None,
            })
            .filter(|(k, _)| seen.insert(*k))
            .take(30)
            .collect();
        if gifs.is_empty() {
            let text = tr("GIFs from your chats appear here");
            ui.label(RichText::new(text).small().color(theme::of(ui).muted));
        }
        let mut send = None;
        ui.horizontal_wrapped(|ui| {
            for (key, file) in gifs {
                let Some(pic) = self.pictures.get(ui.ctx(), key, true, || self.c.file(file)) else { continue };
                let image = egui::Image::new(pic.frame(ui)).fit_to_exact_size(Vec2::splat(110.0));
                if ui.add(egui::Button::image(image).fill(Color32::TRANSPARENT)).clicked() {
                    send = self.c.file(file);
                }
            }
        });
        if let Some(bytes) = send {
            if let Some((name, bytes)) = media::clean_image("chat.gif", bytes) {
                self.c.core.send_file(id, name, &bytes);
                self.picker = None;
            }
        }
    }

    /// `clean`: pictures are re-encoded without metadata; otherwise files go exactly as they are.
    fn send_paths(&mut self, chat: &str, paths: Vec<PathBuf>, clean: bool) {
        self.busy += paths.len();
        let (tx, dir, chat, ctx) = (self.work.0.clone(), self.c.files_dir(), chat.to_string(), self.ctx.clone());
        // One thread for all of them, so they arrive in the order they were picked.
        std::thread::spawn(move || {
            for path in paths {
                let picture = clean && media::is_picture(&path.to_string_lossy());
                let r = read_to_send(&path, picture).and_then(|(name, data)| client::pack(&dir, name, &data, 0));
                if tx.send(Done::Packed(chat.clone(), r)).is_err() {
                    return; // locked meanwhile
                }
                ctx.request_repaint();
            }
        });
    }

    fn save_file(&mut self, chat: &str, msg: &str, name: &str) {
        // The name came from the other side: keep only its last part.
        let safe = std::path::Path::new(&name.replace('\\', "/")).file_name().map_or("file".into(), |n| n.to_string_lossy().replace(':', "_"));
        let Some(path) = rfd::FileDialog::new().set_directory(downloads_dir()).set_file_name(safe).save_file() else {
            return;
        };
        let Some(mut reader) = self.c.reader(chat, msg) else {
            self.toast(tr("No longer available").into());
            return;
        };
        self.busy += 1;
        let (tx, ctx) = (self.work.0.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let written = std::fs::File::create(&path).and_then(|mut f| reader.write_to(&mut f));
            if written.is_ok() {
                crate::platform::mark_foreign(&path);
            }
            let _ = tx.send(Done::Saved(written.map(|_| path).map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
    }

    fn info_panel(&mut self, ui: &mut egui::Ui, id: &str) {
        let p = theme::of(ui);
        let me = self.c.core.me.clone().unwrap_or_default();
        let frame = Frame::new().fill(p.page).inner_margin(Margin::symmetric(14, 10));
        let mut open = self.info_open;
        egui::Panel::right("info").exact_size(330.0).resizable(false).show_separator_line(false).frame(frame).show_collapsible(ui, &mut open, |ui| {
            let notes = self.c.core.is_notes(id);
            let (name, group, verified, pinned, muted, ttl, left, admin, admins, themed) = {
                let c = &self.c.core.chats[id];
                (title(&self.c.core, id), c.group.clone(), c.verified, c.pinned, c.muted, c.ttl, c.left, c.admin.clone(), c.admins.clone(), !c.theme.is_empty())
            };
            if theme::header(ui, if group.is_some() { tr("Group info") } else { tr("Chat info") }, icon::X, tr("Close")) {
                self.info_open = false;
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    chat_avatar(ui, &mut self.pictures, &self.c.core, id, 96.0);
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(strong(&name, 20.0)).truncate());
                    if self.c.on_team(id) {
                        theme::dev_tag(ui);
                    }
                    let sub = match &group {
                        Some(m) => trf("%d members", &[&m.len().to_string()]),
                        None if self.c.core.is_notes(id) => tr("Only on your devices").into(),
                        None if self.c.core.self_named(id) => tr("Name they chose themselves").into(),
                        None => short_id(id),
                    };
                    ui.label(RichText::new(sub).small().color(p.muted));
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 16.0) / if notes { 2.0 } else { 3.0 };
                    if theme::quick(ui, if muted { icon::BELL_SLASH } else { icon::BELL }, if muted { tr("Unmute") } else { tr("Mute") }, muted, w).clicked() {
                        self.c.core.set_muted(id, !muted);
                    }
                    if theme::quick(ui, icon::PUSH_PIN, if pinned { tr("Unpin") } else { tr("Pin") }, pinned, w).clicked() {
                        self.c.core.set_pinned(id, !pinned);
                    }
                    if !notes && theme::quick(ui, icon::PENCIL_SIMPLE, tr("Rename"), false, w).clicked() {
                        self.rename_dialog(id);
                    }
                });
                theme::section(ui, None, None, |ui| {
                    let r = theme::nav_row(ui, icon::TIMER, tr("Disappearing messages"), &i18n::ttl(ttl), false, false);
                    egui::Popup::menu(&r).show(|ui| self.ttl_choices(ui, id, ttl));
                    if theme::nav_row(ui, icon::PALETTE, tr("Chat theme"), if themed { "" } else { tr("Same as others") }, false, false).clicked() {
                        self.dialog = Dialog::Theme { chat: id.to_string(), look: self.look_of(id) };
                    }
                    if group.is_none() && !notes {
                        let state = if verified { tr("Verified") } else { tr("Not verified") };
                        if theme::nav_row(ui, icon::SEAL_CHECK, tr("Verify identity"), state, false, false).clicked() {
                            self.dialog = Dialog::Safety(id.to_string(), String::new());
                        }
                        if theme::nav_row(ui, icon::COPY, tr("Copy ID"), "", false, false).clicked() {
                            self.copy = Some(id.to_string());
                        }
                    }
                });
                if let Some(members) = &group {
                    let (edit, owner) = (self.c.core.can_edit(id), self.c.core.is_owner(id));
                    if edit {
                        self.invite_section(ui, id);
                    }
                    theme::section(ui, Some(&trf("Members (%d)", &[&members.len().to_string()])), None, |ui| {
                        if edit && theme::nav_row(ui, icon::USER_PLUS, tr("Add people"), "", false, false).clicked() {
                            self.dialog = Dialog::AddMembers { group: id.to_string(), picks: BTreeSet::new() };
                        }
                        for m in members {
                            ui.horizontal(|ui| {
                                ui.set_height(48.0);
                                ui.add_space(8.0);
                                avatar(ui, &mut self.pictures, &self.c.core, m, 36.0);
                                let is_admin = admins.contains(m);
                                let role = if *m == admin { tr("Owner") } else if is_admin { tr("Admin") } else { "" };
                                let menu = edit && *m != me && *m != admin && (owner || !is_admin);
                                let w = ui.available_width() - if menu { 48.0 } else { 8.0 };
                                ui.allocate_ui_with_layout(vec2(w, 40.0), Layout::top_down(Align::Min), |ui| {
                                    ui.set_width(w);
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.add_space(if role.is_empty() { 9.0 } else { 1.0 });
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        let dev = self.c.on_team(m);
                                        ui.scope(|ui| {
                                            ui.set_max_width(w - if dev { 40.0 } else { 0.0 });
                                            ui.add(egui::Label::new(who(self.c.core.name_of(m))).truncate());
                                        });
                                        if dev {
                                            theme::dev_tag(ui);
                                        }
                                    });
                                    if !role.is_empty() {
                                        ui.label(RichText::new(role).small().color(p.muted));
                                    }
                                });
                                if menu {
                                    menu_icon(icon::DOTS_THREE_VERTICAL).ui(ui, |ui| {
                                        if owner && ui.button(format!("{}  {}", icon::SHIELD_CHECK, tr(if is_admin { "Remove as admin" } else { "Make admin" }))).clicked() {
                                            if let Err(e) = self.c.core.set_admin(id, m, !is_admin) {
                                                self.toast(engine_text(&e));
                                            }
                                            ui.close();
                                        }
                                        if ui.button(format!("{}  {}", icon::USER_MINUS, tr("Remove from group"))).clicked() {
                                            self.dialog = Dialog::RemoveMember { group: id.to_string(), id: m.clone() };
                                            ui.close();
                                        }
                                    });
                                }
                            });
                        }
                    });
                }
                theme::section(ui, None, None, |ui| {
                    if group.is_some() && !left && theme::nav_row(ui, icon::SIGN_OUT, tr("Leave group"), "", false, true).clicked() {
                        self.dialog = Dialog::Leave(id.to_string());
                    }
                    if group.is_none() && !notes {
                        let on = self.c.core.is_blocked(id);
                        if theme::nav_row(ui, icon::PROHIBIT, tr(if on { "Unblock" } else { "Block" }), "", false, true).clicked() {
                            if on {
                                self.c.core.set_blocked(id, false);
                            } else {
                                self.dialog = Dialog::Block { id: id.to_string(), delete: false };
                            }
                        }
                    }
                    if theme::nav_row(ui, icon::TRASH, tr("Delete chat"), "", false, true).clicked() {
                        self.dialog = Dialog::DeleteChats(vec![id.to_string()]);
                    }
                });
                ui.add_space(16.0);
            });
        });
    }

    fn invite_section(&mut self, ui: &mut egui::Ui, id: &str) {
        let link = self.c.core.invite(id);
        theme::section(ui, Some(tr("Invite link")), Some(tr("Anyone with the link can join while one of your devices is online.")), |ui| {
            let mut set = None;
            theme::row(ui, icon::LINK_SIMPLE, tr("Allow joining by link"), "", 56.0, |ui| {
                let mut on = link.is_some();
                if theme::switch(ui, &mut on, tr("Allow joining by link")).changed() {
                    set = Some(on);
                }
            });
            if let Some(link) = link {
                if theme::nav_row(ui, icon::QR_CODE, tr("Show QR code"), "", false, false).clicked() {
                    self.dialog = Dialog::InviteQr(id.to_string());
                }
                if theme::nav_row(ui, icon::COPY, tr("Copy link"), "", false, false).clicked() {
                    self.copy = Some(link);
                }
                if theme::nav_row(ui, icon::ARROWS_CLOCKWISE, tr("Make a new link"), "", false, false).on_hover_text(tr("The old one stops working")).clicked() {
                    set = Some(true);
                    self.toast(tr("New link made").into());
                }
            }
            if let Some(Err(e)) = set.map(|on| self.c.core.set_invite(id, on)) {
                self.toast(engine_text(&e));
            }
        });
    }

    /// People I have a chat with: (id, name).
    fn contacts(&self) -> Vec<(String, String)> {
        self.c.core.chats.iter().filter(|(k, c)| c.group.is_none() && c.accepted && !self.c.core.is_notes(k) && !self.c.core.is_blocked(k)).map(|(k, _)| (k.clone(), title(&self.c.core, k))).collect()
    }

    fn pick_people(&mut self, ui: &mut egui::Ui, contacts: &[(String, String)], picks: &mut BTreeSet<String>) {
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            if contacts.is_empty() {
                ui.label(RichText::new(tr("No contacts yet. Start a 1:1 chat first.")).color(theme::of(ui).muted));
            }
            for (k, n) in contacts {
                let mut on = picks.contains(k);
                ui.horizontal(|ui| {
                    chat_avatar(ui, &mut self.pictures, &self.c.core, k, 30.0);
                    if ui.checkbox(&mut on, n).changed() {
                        if on {
                            picks.insert(k.clone());
                        } else {
                            picks.remove(k);
                        }
                    }
                });
            }
        });
    }

    /// True when it was written.
    fn save_backup(&mut self, messages: bool) -> bool {
        let data = match self.c.backup(messages) {
            Ok(d) => d,
            Err(e) => {
                self.toast(engine_text(&e));
                return false;
            }
        };
        let name = format!("ghosting-{}.backup", chrono::Local::now().format("%Y-%m-%d"));
        let Some(path) = rfd::FileDialog::new().set_directory(downloads_dir()).set_file_name(name).save_file() else { return false };
        let ok = std::fs::write(&path, data).is_ok();
        if ok {
            self.c.core.backed_up();
        }
        self.toast(if ok { format!("{}: {}", tr("Saved"), path.display()) } else { tr("Couldn't write the file").into() });
        ok
    }

    /// A video fills the window; nothing is written to disk to play it.
    fn video_ui(&mut self, ctx: &egui::Context) {
        let Some((v, tex, note)) = &mut self.video else { return };
        let max = ctx.content_rect().size() * vec2(0.88, 0.8);
        let mut close = false;
        let r = theme::modal(ctx, if note.is_some() { "once" } else { "video" }, 0.0, |ui| {
            if v.state.lock().unwrap().error {
                ui.set_width(380.0);
                let why = if note.is_some() { "Can't play this file" } else { "Windows can't play this video. You can save it and open it in another app." };
                ui.add(egui::Label::new(tr(why)).wrap());
                close = theme::pill_button(ui, tr("Close"), false).clicked();
                return;
            }
            player(ui, v, tex, max, |ui| close = theme::icon_button(ui, icon::X, tr("Close")).clicked());
            if let Some(n) = note {
                ui.label(RichText::new(tr(n)).small());
            }
        });
        if close || r.should_close() {
            self.video = None;
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let mut dialog = std::mem::take(&mut self.dialog);
        let mut close = false;
        let mut next = None;
        let p = theme::pal(ctx.global_style().visuals.dark_mode);
        match &mut dialog {
            Dialog::None => return,
            Dialog::NewChat { name, id, err } => {
                let r = theme::modal(ctx, "new_chat", 420.0, |ui| {
                    ui.label(strong(tr("New chat"), 20.0));
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr("Paste an ID or an invite link")).small().color(p.muted));
                    let first = theme::field(ui, id, tr("Friend's ID"), false, f32::INFINITY);
                    if id.is_empty() && name.is_empty() && !first.has_focus() {
                        first.request_focus();
                    }
                    theme::field(ui, name, tr("Name"), false, f32::INFINITY);
                    if !err.is_empty() {
                        ui.colored_label(p.error, err.as_str());
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Start chat"), 130.0).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                            if let Some(name) = Core::invite_name(id.trim()) {
                                next = Some(Dialog::Join { code: id.trim().into(), name });
                                return;
                            }
                            match self.c.core.add_contact(id, name) {
                                Ok(id) => {
                                    self.open_chat(id);
                                    close = true;
                                }
                                Err(e) => *err = engine_text(&e),
                            }
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::AddMembers { group, picks } => {
                let inside = self.c.core.chats.get(group).and_then(|c| c.group.clone()).unwrap_or_default();
                let contacts: Vec<(String, String)> = self.contacts().into_iter().filter(|(k, _)| !inside.contains(k)).collect();
                let r = theme::modal(ctx, "add_members", 420.0, |ui| {
                    ui.label(strong(tr("Add people"), 20.0));
                    ui.add(egui::Label::new(RichText::new(tr("New members can't see what was written before they joined.")).small().color(p.muted)).wrap());
                    ui.add_space(8.0);
                    self.pick_people(ui, &contacts, picks);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled_ui(!picks.is_empty(), |ui| theme::primary_button(ui, tr("Add"), 130.0)).inner.clicked() {
                            if let Err(e) = self.c.core.add_members(group, picks.iter().cloned().collect()) {
                                self.toast(engine_text(&e));
                            }
                            close = true;
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::RemoveMember { group, id } => {
                let title = trf("Remove %s from the group?", &[&self.c.core.name_of(id)]);
                let (yes, no) = confirm(ctx, &title, tr("They can't read anything written from now on. What they already received stays with them."), tr("Remove"));
                if yes {
                    if let Err(e) = self.c.core.remove_member(group, id) {
                        self.toast(engine_text(&e));
                    }
                }
                close = yes || no;
            }
            Dialog::MyQr => {
                let me = self.c.core.me.clone().unwrap_or_default();
                let r = theme::modal(ctx, "my_qr", 320.0, |ui| {
                    ui.vertical_centered(|ui| {
                        let name = &self.c.core.profile().name;
                        ui.label(strong(if name.is_empty() { tr("My ID") } else { name }, 20.0));
                        ui.add_space(8.0);
                        theme::qr(ui, &self.c.core.contact_code(), 240.0);
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(&me).monospace().size(12.5)).wrap().selectable(true));
                        ui.add_space(8.0);
                        if theme::primary_button(ui, &format!("{}  {}", icon::COPY, tr("Copy")), 320.0).clicked() {
                            self.copy = Some(me.clone());
                            close = true;
                        }
                    });
                });
                close |= r.should_close();
            }
            Dialog::InviteQr(id) => {
                let link = self.c.core.invite(id);
                let r = theme::modal(ctx, "invite_qr", 300.0, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Label::new(strong(title(&self.c.core, id), 20.0)).truncate());
                        ui.add_space(8.0);
                        match &link {
                            Some(l) => theme::qr(ui, l, 260.0),
                            None => close = true,
                        }
                        ui.add_space(8.0);
                        close |= theme::pill_button(ui, tr("Close"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::Join { code, name } => {
                let r = theme::modal(ctx, "join", 380.0, |ui| {
                    ui.add(egui::Label::new(strong(trf("Join %s?", &[name]), 20.0)).wrap());
                    ui.label(RichText::new(tr("Everyone in the group will see you.")).small().color(p.muted));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Join"), 130.0).clicked() {
                            match self.c.core.join(code) {
                                Ok(id) if self.c.core.chats.get(&id).is_some_and(|c| !c.left) => self.open_chat(id),
                                Ok(_) => self.toast(tr("Asked to join. The group appears when its admin is online.").into()),
                                Err(e) => self.toast(engine_text(&e)),
                            }
                            close = true;
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::Poll { question, options, multi } => {
                let r = theme::modal(ctx, "poll", 420.0, |ui| {
                    ui.label(strong(tr("New poll"), 20.0));
                    ui.add_space(8.0);
                    let first = theme::field(ui, question, tr("Question"), false, f32::INFINITY);
                    if question.is_empty() && options.iter().all(String::is_empty) && ui.memory(|m| m.focused().is_none()) {
                        first.request_focus();
                    }
                    for (i, o) in options.iter_mut().enumerate() {
                        theme::field(ui, o, &trf("Option %d", &[&(i + 1).to_string()]), false, f32::INFINITY);
                    }
                    // A new line as soon as the last one is used.
                    if options.len() < 12 && options.last().is_some_and(|o| !o.is_empty()) {
                        options.push(String::new());
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        theme::switch(ui, multi, tr("Several answers"));
                        ui.label(tr("Several answers"));
                    });
                    ui.label(RichText::new(tr("Everyone in the chat sees who voted for what.")).small().color(p.muted));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let filled: Vec<String> = options.iter().map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect();
                        let ok = !question.trim().is_empty() && filled.len() >= 2;
                        if ui.add_enabled_ui(ok, |ui| theme::primary_button(ui, tr("Send"), 130.0)).inner.clicked() {
                            let chat = self.sel.clone().unwrap_or_default();
                            match self.c.core.send_poll(&chat, question.trim(), filled, *multi) {
                                Ok(()) => (close, self.to_bottom) = (true, true),
                                Err(e) => self.toast(engine_text(&e)),
                            }
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::NewStory(text, on) => (close, next) = self.new_story(ctx, text, on),
            Dialog::StoryPeople { picks, text, on } => {
                if self.story_people(ctx, picks) {
                    next = Some(Dialog::NewStory(std::mem::take(text), *on));
                }
            }
            Dialog::Folder { at, name, picks } => {
                let core = &self.c.core;
                let mut chats: Vec<(String, String)> = core.chats.iter().filter(|(_, c)| c.accepted).map(|(id, _)| (id.clone(), title(core, id))).collect();
                chats.sort_by_key(|c| c.1.to_lowercase());
                let r = theme::modal(ctx, "folder", 380.0, |ui| {
                    ui.label(strong(tr(if at.is_some() { "Edit folder" } else { "New folder" }), 20.0));
                    ui.add_space(8.0);
                    theme::field(ui, name, tr("Name"), false, f32::INFINITY);
                    ui.add_space(4.0);
                    self.pick_people(ui, &chats, picks);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled_ui(!name.trim().is_empty(), |ui| theme::primary_button(ui, tr("Save"), 110.0)).inner.clicked() {
                            match self.c.core.set_folder(*at, name, picks.iter().cloned().collect()) {
                                Ok(()) => {
                                    self.folder = Folder::Mine(at.unwrap_or(self.c.core.v2.folders.len() - 1));
                                    close = true;
                                }
                                Err(e) => self.toast(engine_text(&e)),
                            }
                        }
                        if let Some(i) = at.filter(|_| theme::pill_button(ui, tr("Delete"), true).clicked()) {
                            self.c.core.delete_folder(i);
                            self.folder = Folder::All;
                            close = true;
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::Later { chat, text, day, hour, minute } => {
                use chrono::TimeZone;
                let date = chrono::Local::now().date_naive() + chrono::Duration::days(*day);
                let at = date.and_hms_opt(*hour, *minute, 0).and_then(|t| chrono::Local.from_local_datetime(&t).earliest()).map_or(0, |t| t.timestamp().max(0) as u64);
                let r = theme::modal(ctx, "later", 340.0, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(strong(tr("Send later"), 20.0));
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(text.as_str()).color(p.muted)).truncate());
                    });
                    ui.add_space(12.0);
                    // Placed by hand, so that the day and the time share one middle line whatever they say.
                    let (row, _) = ui.allocate_exact_size(vec2(340.0, 40.0), Sense::hover());
                    let label = if *day == 0 { tr("Today").to_string() } else { date.format("%d/%m/%Y").to_string() };
                    ui.painter().text(row.center(), Align2::CENTER_CENTER, label, theme::semibold(17.0), p.text);
                    for (side, on, glyph, tip, step) in [(-1.0, *day > 0, icon::CARET_LEFT, "Back", -1), (1.0, *day < 365, icon::CARET_RIGHT, "Next", 1)] {
                        let at = Rect::from_center_size(row.center() + vec2(side * 110.0, 0.0), Vec2::splat(40.0));
                        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(at));
                        if ui.add_enabled_ui(on, |ui| theme::icon_button(ui, glyph, tr(tip))).inner.clicked() {
                            *day += step;
                        }
                    }
                    ui.add_space(8.0);
                    let (row, _) = ui.allocate_exact_size(vec2(340.0, 64.0), Sense::hover());
                    ui.painter().text(row.center() - vec2(0.0, 2.0), Align2::CENTER_CENTER, ":", theme::semibold(30.0), p.text);
                    ui.scope(|ui| {
                        let s = ui.style_mut();
                        s.override_font_id = Some(theme::semibold(30.0));
                        s.text_styles.insert(s.drag_value_text_style.clone(), theme::semibold(30.0)); // also while it is typed
                        let two = |n: f64, _: std::ops::RangeInclusive<usize>| format!("{:02}", n as u32);
                        let at = |side: f32| Rect::from_center_size(row.center() + vec2(side * 58.0, 0.0), vec2(88.0, 64.0));
                        ui.put(at(-1.0), egui::DragValue::new(hour).range(0..=23).speed(0.1).custom_formatter(two));
                        ui.put(at(1.0), egui::DragValue::new(minute).range(0..=59).speed(0.2).custom_formatter(two));
                    });
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Label::new(RichText::new(tr("Kept on this computer and sent when Ghosting is open at that time or later.")).small().color(p.muted)).wrap());
                        ui.add_space(10.0);
                        if ui.add_enabled_ui(at > now(), |ui| theme::primary_button(ui, tr("Schedule"), 340.0)).inner.clicked() {
                            match self.c.core.send_later(chat, text, at) {
                                Ok(()) => {
                                    if self.sel.as_ref() == Some(chat) {
                                        self.input.clear();
                                    }
                                    close = true;
                                }
                                Err(e) => self.toast(engine_text(&e)),
                            }
                        }
                        ui.add_space(4.0);
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::Scheduled(chat) => {
                let list: Vec<_> = self.c.core.v2.later.iter().filter(|l| l.chat == *chat).cloned().collect();
                close = list.is_empty();
                let r = theme::modal(ctx, "scheduled", 420.0, |ui| {
                    close |= theme::header(ui, tr("Scheduled messages"), icon::X, tr("Close"));
                    egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                        for l in &list {
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(vec2(320.0, 40.0), Layout::top_down(Align::Min), |ui| {
                                    ui.set_width(320.0);
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.add(egui::Label::new(l.text.as_str()).truncate());
                                    ui.label(RichText::new(local(l.at).format("%d/%m/%Y %H:%M").to_string()).size(12.5).color(p.primary));
                                });
                                let send = theme::icon_button(ui, icon::PAPER_PLANE_RIGHT, tr("Send now")).clicked();
                                let drop = theme::icon_button(ui, icon::TRASH, tr("Delete")).clicked();
                                if send || drop {
                                    if let Some(l) = self.c.core.take_later(&l.id).filter(|_| send) {
                                        self.c.core.send_text(&l.chat, l.text);
                                        self.to_bottom = true;
                                    }
                                }
                            });
                        }
                    });
                });
                close |= r.should_close();
            }
            Dialog::Voters { question, options } => {
                let r = theme::modal(ctx, "voters", 360.0, |ui| {
                    ui.add(egui::Label::new(strong(question.as_str(), 18.0)).wrap());
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                        for (o, names) in options.iter() {
                            ui.add_space(4.0);
                            ui.add(egui::Label::new(strong(format!("{o} · {}", names.len()), 13.5).color(p.primary)).wrap());
                            for n in names {
                                ui.label(n);
                            }
                        }
                    });
                    ui.add_space(8.0);
                    close |= theme::pill_button(ui, tr("Close"), false).clicked();
                });
                close |= r.should_close();
            }
            Dialog::Theme { chat, look } => {
                let r = theme::modal(ctx, "theme", 500.0, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(strong(tr("Theme of this chat"), 20.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| close |= theme::icon_button(ui, icon::X, tr("Close")).clicked());
                    });
                    let corner = self.corner;
                    egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 170.0).max(300.0)).show(ui, |ui| self.look_editor(ui, look, corner, if ui.visuals().dark_mode { p.card } else { p.bg }));
                    if self.c.core.chats.get(chat).is_some_and(|c| !c.theme.is_empty()) {
                        ui.add_space(8.0);
                        if theme::pill_button(ui, tr("Same as other chats"), false).clicked() {
                            self.c.core.set_theme(chat, "");
                            *look = self.look;
                        }
                    }
                });
                // Written once the mouse lets go, not on every step of a drag.
                if *look != self.look_of(chat) && !ctx.input(|i| i.pointer.any_down()) {
                    self.c.core.set_theme(chat, &look.encode());
                }
                close |= r.should_close();
            }
            Dialog::LinkDevice { history } => {
                let r = theme::modal(ctx, "link_device", 400.0, |ui| {
                    ui.label(strong(tr("Link this device?"), 20.0));
                    ui.add(egui::Label::new(tr("It can read and write everything in your chats.")).wrap());
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        theme::switch(ui, history, tr("Copy my chats to it"));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(tr("Copy my chats to it"));
                            ui.label(RichText::new(tr("With the newest 50 MB of files")).small().color(p.muted));
                        });
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Link"), 130.0).clicked() {
                            match self.c.link_device(&self.form.link_code, *history) {
                                Ok(()) => {
                                    self.form.link_code.clear();
                                    self.toast(tr("Device linked").into());
                                }
                                Err(e) => self.form.err = engine_text(&e),
                            }
                            close = true;
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::Safety(id, said) => {
                let me = self.c.core.me.clone().unwrap_or_default();
                let number = safety_number(&me, id);
                let verified = self.c.core.chats.get(id).is_some_and(|c| c.verified);
                let name = title(&self.c.core, id);
                let r = theme::modal(ctx, "safety", 420.0, |ui| {
                    let high = (ctx.content_rect().height() - 90.0).max(260.0);
                    egui::ScrollArea::vertical().max_height(high).min_scrolled_height(high).show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(strong(tr("Verify identity"), 20.0));
                            ui.add_space(8.0);
                            theme::qr(ui, &number, 176.0);
                            ui.add_space(4.0);
                            for row in number.split(' ').collect::<Vec<_>>().chunks(4) {
                                ui.label(RichText::new(row.join("  ")).monospace().size(15.0));
                            }
                            ui.add_space(4.0);
                            let help = trf("Meet %s or call them, and compare this number. If it is the same on both sides, no one is in between.", &[&name]);
                            ui.add(egui::Label::new(RichText::new(help).small().color(p.muted)).wrap());
                            ui.add_space(8.0);
                            if verified {
                                ui.label(RichText::new(format!("{}  {}", icon::SEAL_CHECK, tr("Verified"))).color(theme::GREEN));
                                if theme::pill_button(ui, tr("Remove verification"), true).clicked() {
                                    self.c.core.set_verified(id, false);
                                }
                            } else if theme::primary_button(ui, tr("Mark as verified"), ui.available_width()).clicked() {
                                self.c.core.set_verified(id, true);
                                close = true;
                            }
                        });
                        if !verified {
                            ui.add_space(8.0);
                            let wide = ui.available_width();
                            theme::field(ui, said, tr("Or paste their number or public key"), false, wide);
                            ui.add(egui::Label::new(RichText::new(tr("Get it some other way than this chat.")).small().color(p.muted)).wrap());
                            if !said.trim().is_empty() {
                                if same_identity(&me, id, said) {
                                    self.c.core.set_verified(id, true);
                                    said.clear();
                                    self.toast(tr("They match. Identity verified.").into());
                                } else {
                                    ui.label(RichText::new(tr("They don't match. Don't trust this chat yet.")).color(p.error));
                                }
                            }
                        }
                        ui.add_space(10.0);
                        let mut keys = vec![(trf("%s's public key", &[&name]), id.clone()), (tr("Your public key").to_string(), me.clone())];
                        keys.extend(self.c.core.device_keys(id).into_iter().enumerate().map(|(i, k)| (trf("%s's device %s", &[&name, &(i + 1).to_string()]), k)));
                        for (label, key) in keys {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width() - 52.0);
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.add(egui::Label::new(RichText::new(label).small().color(p.muted)).truncate());
                                    ui.add(egui::Label::new(RichText::new(&key).monospace().size(12.0)).truncate());
                                });
                                if theme::icon_button(ui, icon::COPY, tr("Copy")).clicked() {
                                    self.copy = Some(key);
                                }
                            });
                        }
                    });
                });
                close |= r.should_close();
            }
            Dialog::Leave(id) => {
                let (yes, no) = confirm(ctx, tr("Leave this group?"), tr("You stop receiving its messages. If you are the admin, the next member takes over."), tr("Leave group"));
                if yes {
                    self.c.core.leave_group(id);
                }
                close = yes || no;
            }
            Dialog::DeleteMsg { chat, id, mine } => {
                let r = theme::modal(ctx, "delete_msg", 380.0, |ui| {
                    ui.label(strong(tr("Delete message?"), 20.0));
                    if *mine {
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(tr("Deleting for everyone asks the other side's app to remove it. They may already have read or copied it.")).small().color(p.muted)).wrap());
                    }
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        if *mine && theme::pill_button(ui, tr("Delete for everyone"), true).clicked() {
                            self.c.core.delete_message(chat, id, true);
                            close = true;
                        }
                        if theme::pill_button(ui, tr("Delete for me"), true).clicked() {
                            self.c.core.delete_message(chat, id, false);
                            close = true;
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::Block { id, delete } => {
                let title = trf("Block %s?", &[&title(&self.c.core, id)]);
                let (yes, no) = confirm(ctx, &title, tr("You won't get their messages, and they can't add you to groups. They aren't told."), tr("Block"));
                if yes {
                    self.c.core.set_blocked(id, true);
                    if *delete {
                        self.c.core.delete_chat(id);
                        self.sel = None;
                        self.info_open = false;
                    }
                }
                close = yes || no;
            }
            Dialog::Open(url) => {
                let (yes, no) = confirm(ctx, tr("Open without Tor?"), &format!("{url}\n\n{}", tr("Your browser opens it, so the website sees your IP address.")), tr("Open"));
                if yes {
                    let url = url.clone();
                    self.open_link(url);
                }
                close = yes || no;
            }
            Dialog::Blocked => {
                let r = theme::modal(ctx, "blocked", 420.0, |ui| {
                    ui.label(strong(tr("Blocked people"), 20.0));
                    ui.add_space(8.0);
                    let people: Vec<String> = self.c.core.v2.blocked.iter().cloned().collect();
                    if people.is_empty() {
                        ui.label(RichText::new(tr("Nothing here")).color(p.muted));
                    }
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for id in &people {
                            ui.horizontal(|ui| {
                                avatar(ui, &mut self.pictures, &self.c.core, id, 34.0);
                                let w = ui.available_width() - 140.0;
                                ui.allocate_ui_with_layout(vec2(w, 34.0), Layout::left_to_right(Align::Center), |ui| {
                                    ui.set_width(w);
                                    ui.add(egui::Label::new(title(&self.c.core, id)).truncate());
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if theme::pill_button(ui, tr("Unblock"), false).clicked() {
                                        self.c.core.set_blocked(id, false);
                                    }
                                });
                            });
                        }
                    });
                    ui.add_space(8.0);
                    close |= theme::pill_button(ui, tr("Close"), false).clicked();
                });
                close |= r.should_close();
            }
            Dialog::Forward { chat, id, picks } => {
                let core = &self.c.core;
                let mut to: Vec<_> = core.chats.iter().filter(|(k, c)| c.accepted && !c.left && !core.is_blocked(k)).map(|(k, c)| (c.last_ts(), k.clone(), title(core, k))).collect();
                to.sort_by_key(|t| std::cmp::Reverse(t.0));
                let to: Vec<(String, String)> = to.into_iter().map(|(_, k, n)| (k, n)).collect();
                let r = theme::modal(ctx, "forward", 420.0, |ui| {
                    ui.label(strong(tr("Forward to"), 20.0));
                    ui.add_space(8.0);
                    self.pick_people(ui, &to, picks);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled_ui(!picks.is_empty(), |ui| theme::primary_button(ui, tr("Forward"), 130.0)).inner.clicked() {
                            let to: Vec<String> = picks.iter().cloned().collect();
                            match self.c.forward(chat, id, &to) {
                                Ok(()) => self.toast(tr("Forwarded").into()),
                                Err(e) => self.toast(engine_text(&e)),
                            }
                            close = true;
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::Main { device, code, pass, err } => close = self.main_dialog(ctx, device, code, pass, err),
            Dialog::Contact { chat, picks } => {
                let people: Vec<_> = self.contacts().into_iter().filter(|(k, _)| k != chat).collect();
                let r = theme::modal(ctx, "contact", 420.0, |ui| {
                    ui.label(strong(tr("Send a contact"), 20.0));
                    ui.add(egui::Label::new(tr("Whoever reads it can add them and see their name and picture.")).wrap());
                    ui.add_space(8.0);
                    self.pick_people(ui, &people, picks);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled_ui(!picks.is_empty(), |ui| theme::primary_button(ui, tr("Send"), 130.0)).inner.clicked() {
                            for id in picks.iter() {
                                if let Err(e) = self.c.core.send_contact(chat, id) {
                                    self.toast(engine_text(&e));
                                }
                            }
                            self.to_bottom = true;
                            close = true;
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::Backup { messages } => {
                let r = theme::modal(ctx, "backup", 440.0, |ui| {
                    ui.label(strong(tr("Account backup"), 20.0));
                    ui.add(egui::Label::new(tr("Restoring needs your 12 words. Files are not included.")).wrap());
                    ui.add_space(6.0);
                    ui.checkbox(messages, tr("Include my messages"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Save backup…"), 150.0).clicked() {
                            close = self.save_backup(*messages);
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::Duress { pass, new, confirm, err } => {
                let r = theme::modal(ctx, "duress", 440.0, |ui| {
                    ui.label(strong(tr("Emergency password"), 20.0));
                    ui.add(egui::Label::new(tr("If you are forced to unlock, enter this instead. Everything here is erased at once and can't be undone.")).wrap());
                    if self.c.core.v2.auto_backup.is_some() {
                        ui.add(egui::Label::new(RichText::new(tr("Backup files in your folder are not erased.")).color(theme::WARN)).wrap());
                    }
                    ui.add_space(8.0);
                    theme::field(ui, pass, tr("Your password"), true, f32::INFINITY);
                    theme::field(ui, new, tr("Emergency password (8+ characters)"), true, f32::INFINITY);
                    theme::field(ui, confirm, tr("Confirm password"), true, f32::INFINITY);
                    if !err.is_empty() {
                        ui.colored_label(p.error, err.as_str());
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Turn on"), 130.0).clicked() {
                            let done = if new == confirm { self.c.set_duress(pass, new) } else { Err("Passwords don't match".into()) };
                            match done {
                                Ok(()) => {
                                    self.toast(tr("Emergency password is on").into());
                                    close = true;
                                }
                                Err(e) => *err = engine_text(&e),
                            }
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            // The password is asked for both ways: whoever turned the lock on without knowing it would be locked out for good.
            Dialog::Lock { on, pass, err } => {
                let r = theme::modal(ctx, "app_lock", 400.0, |ui| {
                    ui.label(strong(tr(if *on { "Turn on the app lock?" } else { "Turn off the app lock?" }), 20.0));
                    let what = if *on { "From then on, this password opens the app." } else { "Anyone who can use this Windows account can read your chats." };
                    ui.add(egui::Label::new(tr(what)).wrap());
                    ui.add_space(8.0);
                    let field = theme::field(ui, pass, tr("Your password"), true, f32::INFINITY);
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if !err.is_empty() {
                        ui.colored_label(p.error, err.as_str());
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr(if *on { "Turn on" } else { "Turn off" }), 130.0).clicked() || enter {
                            match self.c.open_key(pass) {
                                Ok(k) => (self.set_lock, close) = (Some((!*on).then_some(k)), true),
                                Err(e) => *err = engine_text(&e),
                            }
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::NewGroup { name, picks } => {
                let contacts = self.contacts();
                let r = theme::modal(ctx, "new_group", 420.0, |ui| {
                    ui.label(strong(tr("New group"), 20.0));
                    ui.add_space(8.0);
                    theme::field(ui, name, tr("Group name"), false, f32::INFINITY);
                    ui.label(RichText::new(trf("Members (%d)", &[&picks.len().to_string()])).small().color(p.muted));
                    self.pick_people(ui, &contacts, picks);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let ok = !name.trim().is_empty() && !picks.is_empty();
                        if ui.add_enabled_ui(ok, |ui| theme::primary_button(ui, tr("Create group"), 130.0)).inner.clicked() {
                            let group = self.c.core.create_group(name.trim().to_string(), picks.iter().cloned().collect());
                            self.open_chat(group);
                            close = true;
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::DeleteChats(ids) => {
                let title = if ids.len() == 1 { tr("Delete this chat?").to_string() } else { trf("Delete %s chats?", &[&ids.len().to_string()]) };
                let text = tr("Deleted from this computer only. Groups you delete, you also leave.");
                let (yes, no) = confirm(ctx, &title, text, tr("Delete"));
                if yes {
                    for id in ids.iter() {
                        self.drafts.remove(id);
                        self.c.core.delete_chat(id);
                    }
                    if self.sel.as_ref().is_some_and(|s| ids.contains(s)) {
                        self.sel = None;
                        self.info_open = false;
                    }
                    self.picked.clear();
                }
                close = yes || no;
            }
            Dialog::Rename { id, name } => {
                let r = theme::modal(ctx, "rename", 360.0, |ui| {
                    ui.label(strong(tr("Rename"), 20.0));
                    ui.add_space(8.0);
                    let field = theme::field(ui, name, tr("Name"), false, f32::INFINITY);
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if !enter && !field.has_focus() && ui.memory(|m| m.focused().is_none()) {
                        field.request_focus();
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Save"), 130.0).clicked() || enter {
                            self.c.core.rename(id, name);
                            self.picked.clear();
                            close = true;
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
            }
            Dialog::RecoveryMake { pass, extra, err } => {
                let mut made = None;
                let r = theme::modal(ctx, "recovery_make", 420.0, |ui| {
                    ui.label(strong(tr("Recovery phrase"), 20.0));
                    ui.add(egui::Label::new(tr("Enter your password. A new phrase replaces the old one.")).wrap());
                    ui.add_space(8.0);
                    let field = theme::field(ui, pass, tr("Password"), true, f32::INFINITY);
                    let enter = extra.is_none() && field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if let Some([a, b]) = extra {
                        theme::field(ui, a, tr("Extra password"), true, f32::INFINITY);
                        theme::field(ui, b, tr("Confirm password"), true, f32::INFINITY);
                        let note = tr("Signing in on a new device then needs the 12 words and this password. Forget it, and the words alone don't bring the account back.");
                        ui.add(egui::Label::new(RichText::new(note).small().color(p.muted)).wrap());
                    } else if self.c.core.is_primary() && ui.link(tr("Add an extra password")).clicked() {
                        *extra = Some(Default::default());
                    }
                    if !err.is_empty() {
                        ui.colored_label(p.error, err.as_str());
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Create"), 130.0).clicked() || enter {
                            let [a, b] = extra.clone().unwrap_or_default();
                            if a != b {
                                *err = tr("Passwords don't match").into();
                                return;
                            }
                            match self.c.create_recovery(pass, &a) {
                                Ok(phrase) => made = Some(phrase),
                                Err(e) => *err = engine_text(&e),
                            }
                        }
                        close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                    });
                });
                close |= r.should_close();
                if let Some(phrase) = made {
                    self.dialog = Dialog::RecoveryShown { phrase, new: false };
                    return;
                }
            }
            // Only the button closes it, so a stray click can't lose the words.
            Dialog::RecoveryShown { phrase, new } => {
                let mut written = false;
                theme::modal(ctx, "recovery_shown", 420.0, |ui| {
                    ui.label(strong(tr("Your recovery phrase"), 20.0));
                    ui.add(egui::Label::new(tr(if self.c.core.is_primary() { "They are your way in: with them you sign in on a new device. Write them down in order, they are shown only once." } else { "Write the words down in order. They are shown only once." })).wrap());
                    ui.add_space(8.0);
                    let words: Vec<&str> = phrase.split(' ').collect();
                    ui.columns(2, |cols| {
                        for (i, w) in words.iter().enumerate() {
                            cols[i / 6].label(RichText::new(format!("{:>2}.  {w}", i + 1)).monospace().size(17.0));
                        }
                    });
                    ui.add_space(8.0);
                    let warn = RichText::new(tr("Keep them on paper, and never share them: whoever has them can take your account.")).small().color(p.muted);
                    ui.add(egui::Label::new(warn).wrap());
                    ui.add_space(8.0);
                    written = theme::primary_button(ui, tr("I wrote it down"), 420.0).clicked();
                    close = written || *new && ui.vertical_centered(|ui| theme::pill_button(ui, tr("Later"), false).clicked()).inner;
                });
                if written && *new {
                    if let Err(e) = self.c.use_phrase(phrase, "") {
                        self.toast(engine_text(&e));
                    }
                }
            }
            Dialog::SignOut { sure } => {
                let main = self.c.core.is_primary();
                let copy = self.c.core.v2.safe.as_ref().is_some_and(|s| s.on && s.at > 0);
                let r = theme::modal(ctx, "sign_out", 420.0, |ui| {
                    ui.label(strong(tr("Sign out?"), 20.0));
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(tr(if main && copy { OUT_COPY } else if main { OUT_MAIN } else { OUT_LINKED })).wrap());
                    ui.add_space(8.0);
                    if main {
                        ui.checkbox(sure, tr(if copy { "I have my 12 words, or don't need this account" } else { "I have a backup, or don't need this account" }));
                        ui.add_space(8.0);
                    }
                    ui.horizontal(|ui| {
                        let yes = ui.add_enabled_ui(*sure || !main, |ui| theme::pill_button(ui, tr("Sign out"), true).clicked()).inner;
                        let back = main && theme::pill_button(ui, tr("Back up"), false).clicked();
                        (yes, back, theme::pill_button(ui, tr("Cancel"), false).clicked())
                    }).inner
                });
                let (yes, back, no) = r.inner;
                if yes {
                    self.c.sign_out();
                }
                if back {
                    self.form.page = crate::settings::Page::Backup;
                }
                close = yes || back || no || r.should_close();
            }
            Dialog::Revoke(id) => {
                let text = tr("It can't read new messages any more and erases its data the next time it connects.");
                let (yes, no) = confirm(ctx, tr("Revoke this device?"), text, tr("Revoke"));
                if yes {
                    if let Err(e) = self.c.core.revoke_device(id) {
                        self.toast(engine_text(&e));
                    }
                }
                close = yes || no;
            }
        }
        if let Some(d) = next {
            self.dialog = d;
        } else if !close {
            self.dialog = dialog;
        }
    }

    /// The webcam, and what was taken or picked before it is sent.
    fn webcam_dialog(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.webcam else { return };
        let p = theme::pal(ctx.global_style().visuals.dark_mode);
        let (mut close, mut back, mut send) = (false, false, false);
        let room = ctx.content_rect().size();
        let wide = if matches!(w.shot, Some(Shot::Photo(_))) { (room.x - 120.0).min(860.0) } else { 600.0 };
        let r = theme::modal(ctx, "camera", wide, |ui| {
            ui.horizontal(|ui| {
                close = theme::header(ui, tr(if w.camera.is_some() { "Camera" } else { "Preview" }), icon::X, tr("Close"));
                if let Some(Shot::Photo(e)) = &mut w.shot {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| e.tools(ui));
                }
            });
            let most = vec2(wide, room.y - 230.0);
            match &mut w.shot {
                Some(Shot::Photo(e)) => {
                    if self.emoji.is_empty() {
                        self.emoji = known_emoji(ui.ctx());
                    }
                    e.ui(ui, most, &self.emoji, &mut self.pictures);
                }
                Some(Shot::Whole { film: Some(v), still, .. }) => {
                    ui.vertical_centered(|ui| {
                        if v.state.lock().unwrap().error {
                            ui.add_space(60.0);
                            ui.label(tr("Can't play this file"));
                            ui.add_space(60.0);
                        } else {
                            player(ui, v, still, most - vec2(0.0, 40.0), |_| {});
                        }
                    });
                }
                Some(Shot::Whole { still, .. }) => {
                    if let Some(t) = still {
                        ui.vertical_centered(|ui| ui.add(egui::Image::new(&*t).max_size(most).corner_radius(16)));
                    }
                }
                None => {
                    let (frame, error) = w.camera.as_ref().map_or((None, true), |c| {
                        let s = c.state.lock().unwrap();
                        (s.frame.clone(), s.error)
                    });
                    if let Some(f) = &frame {
                        let img = egui::ColorImage::from_rgb([f.width() as usize, f.height() as usize], f.as_raw());
                        match &mut w.live {
                            Some(t) => t.set(img, Default::default()),
                            None => w.live = Some(ui.ctx().load_texture("live", img, Default::default())),
                        }
                    }
                    ui.vertical_centered(|ui| match &w.live {
                        // Mirrored like a selfie; the taken photo already is.
                        Some(t) => {
                            let uv = Rect::from_min_max(egui::pos2(1.0, 0.0), egui::pos2(0.0, 1.0));
                            ui.add(egui::Image::new(t).max_size(vec2(600.0, 420.0)).corner_radius(16).uv(uv));
                        }
                        None => {
                            ui.add_space(150.0);
                            ui.label(if error { tr("No camera found, or another app is using it") } else { tr("Opening the camera…") });
                            ui.add_space(150.0);
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(120.0);
                        let label = format!("{}  {}", icon::CAMERA, tr("Take photo"));
                        let ready = frame.is_some() && !error;
                        if ui.add_enabled_ui(ready, |ui| theme::primary_button(ui, &label, 180.0)).inner.clicked() {
                            if let Some(mut f) = frame {
                                image::imageops::flip_horizontal_in_place(&mut f);
                                w.shot = Some(Shot::Photo(Box::new(crate::editor::Editor::new(ui.ctx(), image::DynamicImage::ImageRgb8(f).into_rgba8()))));
                            }
                        }
                        if theme::pill_button(ui, tr("From gallery"), false).clicked() {
                            let kinds: Vec<&str> = media::PICTURES.iter().chain(&media::VIDEOS).copied().collect();
                            if let Some(f) = rfd::FileDialog::new().add_filter(tr("Pictures and videos"), &kinds).pick_file() {
                                w.shot = pick_shot(ui.ctx(), &f);
                                w.failed = w.shot.is_none();
                            }
                        }
                    });
                }
            }
            if w.shot.is_some() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    back = theme::pill_button(ui, tr(if w.camera.is_some() { "Retake" } else { "Cancel" }), false).clicked();
                    if !w.story {
                    let tip = tr(["View once", "Can be viewed once", "Can be viewed twice"][w.looks.min(2) as usize]);
                    theme::looks_button(ui, &mut w.looks, tip);
                    if w.looks > 0 {
                        ui.label(RichText::new(tip).size(13.5));
                    }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        send = theme::primary_button(ui, &format!("{}  {}", icon::PAPER_PLANE_RIGHT, tr("Send")), 130.0).clicked();
                    });
                });
            } else {
                ui.vertical_centered(|ui| ui.label(RichText::new(tr("Photos stay in memory and are never saved to this computer")).small().color(p.muted)));
            }
        });
        close |= r.should_close();
        if (close || back) && w.leaving.is_none() && w.shot.as_ref().is_some_and(Shot::changed) {
            w.leaving = Some(back);
            (close, back) = (false, false);
        }
        if let Some(only_back) = w.leaving {
            let (yes, no) = confirm(ctx, tr("Discard changes?"), "", tr("Discard"));
            // What is behind the question isn't asked again by the same click or key.
            (close, back, send) = (yes && !only_back, yes && only_back, false);
            if yes || no {
                w.leaving = None;
            }
        }
        if back {
            w.shot = None;
            close |= w.camera.is_none();
        }
        if send {
            if let (Some(shot), Some(chat)) = (w.shot.take(), if w.story { Some(engine::chat::STORIES.into()) } else { self.sel.clone() }) {
                self.busy += 1;
                let (tx, dir, looks, ctx) = (self.work.0.clone(), self.c.files_dir(), w.looks, self.ctx.clone());
                std::thread::spawn(move || {
                    let r = shot.file().ok_or("Couldn't read the file".to_string()).and_then(|(name, data)| client::pack(&dir, name, &data, looks));
                    let _ = tx.send(Done::Packed(chat, r));
                    ctx.request_repaint();
                });
            }
            close = true;
        }
        if std::mem::take(&mut w.failed) {
            close |= w.camera.is_none();
            self.toast(tr("Couldn't read the file").into());
        }
        if close {
            self.webcam = None; // stops the capture thread
        }
    }

    fn viewer(&mut self, ctx: &egui::Context) {
        let Some(key) = self.viewing else { return };
        let Some(pic) = self.pictures.get(ctx, key, false, || None) else {
            self.viewing = None;
            return;
        };
        let max = ctx.content_rect().size() * 0.85;
        let r = egui::Modal::new(egui::Id::unique("viewer")).show(ctx, |ui| {
            let tex = pic.frame(ui);
            let size = tex.resolution_vec2();
            let scale = (max.x / size.x).min(max.y / size.y).min(1.0);
            ui.add(egui::Image::new(tex).fit_to_exact_size(size * scale).sense(Sense::click())).clicked()
        });
        if r.inner || r.should_close() {
            self.viewing = None;
        }
    }

    /// The one look at a view-once photo: gone when closed.
    fn once_ui(&mut self, ctx: &egui::Context) {
        let Some((tex, note)) = &self.once else { return };
        let max = ctx.content_rect().size() * 0.85;
        let r = theme::modal(ctx, "once", 0.0, |ui| {
            let size = tex.resolution_vec2();
            ui.add(egui::Image::new(tex).fit_to_exact_size(size * (max.x / size.x).min(max.y / size.y).min(1.0)).corner_radius(12));
            ui.horizontal(|ui| {
                let close = theme::icon_button(ui, icon::X, tr("Close")).clicked();
                ui.label(tr(note));
                close
            })
            .inner
        });
        if r.inner || r.should_close() {
            self.once = None;
        }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((t, at)) = &self.message else { return };
        if at.elapsed() > Duration::from_secs(6) {
            self.message = None;
            return;
        }
        let t = t.clone();
        let id = egui::Id::unique("toast");
        let leaving = (at.elapsed().as_secs_f32() - 5.75).max(0.0) / 0.25;
        if leaving > 0.0 {
            ctx.request_repaint();
        }
        let show = theme::pop(ctx, id, 0.3, 0.0) * (1.0 - leaving).max(0.0);
        egui::Area::new(id).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -160.0 + 24.0 * (1.0 - show))).show(ctx, |ui| {
            ui.multiply_opacity(show.min(1.0));
            Frame::new().fill(Color32::from_rgb(54, 56, 60)).corner_radius(20).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
                ui.set_max_width(480.0);
                ui.label(RichText::new(t).color(Color32::WHITE));
            });
        });
    }

    /// Returns true when the user asked to lock.
    fn waiting_for_link(&mut self, ui: &mut egui::Ui, lock_off: bool) -> bool {
        let p = theme::of(ui);
        let code = self.c.core.link_code();
        let mut lock = false;
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(30.0);
                ui.label(strong(tr("Scan this code with your main device"), 22.0));
                ui.add_space(6.0);
                ui.label(RichText::new(tr("On your main device: Settings → Linked devices → Link a new device")).color(p.muted));
                ui.label(RichText::new(tr("To move here for good: Settings → Backup and recovery → Move to a new device")).color(p.muted));
                ui.add_space(16.0);
                theme::qr(ui, &code, 260.0);
                ui.add_space(12.0);
                if theme::pill_button(ui, &format!("{}  {}", icon::COPY, tr("Copy code")), false).clicked() {
                    self.copy = Some(code.clone());
                }
                ui.add_space(8.0);
                let (c, t) = if self.c.online { (theme::GREEN, tr("Waiting for the main device…")) } else { (p.muted, tr("Connecting to the server…")) };
                ui.label(RichText::new(t).color(c));
                ui.add_space(20.0);
                lock = !lock_off && theme::pill_button(ui, tr("Lock"), false).clicked();
            });
        });
        lock
    }
}

/// A frameless icon that opens a menu, sized like the other round buttons.
fn menu_icon<'a>(glyph: &str) -> egui::containers::menu::MenuButton<'a> {
    egui::containers::menu::MenuButton::from_button(egui::Button::new(RichText::new(glyph).size(22.0)).frame(false).min_size(Vec2::splat(40.0)))
}

/// The shadow of what floats over the wallpaper.
fn float() -> egui::Shadow {
    egui::Shadow { offset: [0, 1], blur: 6, spread: 0, color: Color32::from_black_alpha(36) }
}

/// The address drawn at `at`, if there is one right there and not only nearby.
fn under<'a>(galley: &egui::Galley, at: Vec2, text: &str, links: &'a [(std::ops::Range<usize>, String)]) -> Option<&'a str> {
    if links.is_empty() || !galley.rows.iter().any(|r| r.rect().contains(at.to_pos2())) {
        return None;
    }
    let i = galley.cursor_from_pos(at).index.0;
    let byte = |b: usize| text[..b].chars().count();
    links.iter().find(|(r, _)| (byte(r.start)..=byte(r.end)).contains(&i)).map(|(_, url)| url.as_str())
}

/// Loudness jumps; the dot should breathe.
fn theme_level(ui: &egui::Ui, level: f32) -> f32 {
    ui.ctx().animate_value_with_time(egui::Id::unique("mic_level"), (level * 2.5).min(1.0), 0.1)
}

/// The time of a message without a bubble around it, `end` is its bottom right corner.
fn time_pill(ui: &egui::Ui, end: egui::Pos2, meta: std::sync::Arc<egui::Galley>) {
    let r = Rect::from_min_max(end - meta.size() - vec2(14.0, 5.0), end);
    ui.painter().rect_filled(r, r.height() / 2.0, Color32::from_black_alpha(110));
    ui.painter().galley(r.center() - meta.size() / 2.0, meta, Color32::WHITE);
}

/// The picture of a video, and below it what controls it.
fn player(ui: &mut egui::Ui, v: &Video, tex: &mut Option<egui::TextureHandle>, max: Vec2, more: impl FnOnce(&mut egui::Ui)) {
    let (at, total, paused, ended) = {
        let mut s = v.state.lock().unwrap();
        if let Some(f) = s.frame.take() {
            match tex {
                Some(t) => t.set(f, Default::default()),
                None => *tex = Some(ui.ctx().load_texture("video", f, Default::default())),
            }
        }
        (s.at, s.total, s.paused, s.ended)
    };
    let Some(t) = tex else {
        ui.add_sized([300.0, 200.0], egui::Spinner::new());
        return;
    };
    let size = t.resolution_vec2();
    let size = size * (max.x / size.x).min(max.y / size.y).min(if size.x.max(size.y) < 640.0 { 2.0 } else { 1.0 });
    if ui.add(egui::Image::new(&*t).fit_to_exact_size(size).corner_radius(12).sense(Sense::click())).clicked() {
        v.toggle();
    }
    ui.horizontal(|ui| {
        let on = !paused && !ended;
        if theme::icon_button(ui, if on { icon::PAUSE } else { icon::PLAY }, tr(if on { "Pause" } else { "Play" })).clicked() || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)) {
            v.toggle();
        }
        let time = |s: f64| clock(Duration::from_secs_f64(s.max(0.0)));
        ui.label(RichText::new(format!("{} / {}", time(at), time(total))).size(13.0));
        let mut to = at;
        ui.spacing_mut().slider_width = (size.x - 220.0).max(60.0);
        if ui.add_enabled(total > 0.0, egui::Slider::new(&mut to, 0.0..=total.max(0.1)).show_value(false).trailing_fill(true)).changed() {
            v.seek(to);
        }
        more(ui);
    });
}

/// A file picked to be looked at before it is sent.
fn pick_shot(ctx: &egui::Context, path: &std::path::Path) -> Option<Shot> {
    let (name, bytes) = read_to_send(path, false).ok()?;
    Shot::open(ctx, &name, bytes)
}

/// Reads a file to send. Errors are texts to show.
fn read_to_send(path: &std::path::Path, picture: bool) -> Result<(String, Vec<u8>), String> {
    let limit = engine::chat::MAX_FILE as u64;
    // Checked before reading, so a huge file never lands in memory.
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > limit {
        return Err(format!("File is too large (MB limit): {}", limit >> 20));
    }
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let name = path.file_name().map_or("file".into(), |n| n.to_string_lossy().to_string());
    if picture {
        media::clean_image(&name, data).ok_or("Couldn't read the file".into())
    } else {
        Ok((name, data))
    }
}

/// The "@…" ending at `at` (characters), where it starts and who it could be. None: nothing to offer.
fn mention<'a>(text: &str, at: usize, people: &'a [(String, String)]) -> Option<(usize, Vec<&'a (String, String)>)> {
    let typed: Vec<char> = text.chars().take(at).collect();
    let start = typed.iter().rposition(|c| *c == '@')?;
    if start > 0 && !typed[start - 1].is_whitespace() {
        return None; // an e-mail address
    }
    let q = typed[start + 1..].iter().collect::<String>().to_lowercase();
    let found: Vec<_> = people.iter().filter(|(_, n)| n.to_lowercase().starts_with(&q)).take(5).collect();
    // Written out in full: Enter sends.
    (!found.is_empty() && !found.iter().any(|(_, n)| n.to_lowercase() == q)).then_some((start, found))
}

/// Those this computer has a picture for.
fn known_emoji(ctx: &egui::Context) -> Vec<char> {
    let font = FontId::proportional(26.0);
    ctx.fonts_mut(|f| media::EMOJI.chars().filter(|c| f.has_glyph(&font, *c)).collect())
}

/// Returns (confirmed, cancelled).
// The same words as on the phone, see Settings.kt.
const OUT_LINKED: &str = "Your chats are erased from this device but stay on your main device. To come back, link it again.";
const OUT_COPY: &str = "This is your main device. Your account and chats are erased from it. With your 12 words you can sign in again.";
const OUT_MAIN: &str = "This is your main device. Your account and chats are erased from it, and only a backup file with its 12 words brings them back.";

fn confirm(ctx: &egui::Context, title: &str, text: &str, yes: &str) -> (bool, bool) {
    let r = theme::modal(ctx, "confirm", 380.0, |ui| {
        ui.label(strong(title, 20.0));
        ui.add_space(6.0);
        ui.add(egui::Label::new(text).wrap());
        ui.add_space(10.0);
        ui.horizontal(|ui| (theme::pill_button(ui, yes, true).clicked(), theme::pill_button(ui, tr("Cancel"), false).clicked())).inner
    });
    (r.inner.0, r.inner.1 || r.should_close())
}

struct Bubble<'a> {
    /// The chat it is in.
    id: &'a str,
    m: &'a Msg,
    /// Name above the bubble, in groups.
    sender: Option<String>,
    /// Same person wrote just before / just after.
    run: (bool, bool),
    max_w: f32,
    chat: &'a Chat,
    client: &'a Client,
    sound: Option<&'a Playing>,
    skin: theme::Skin,
    corner: f32,
}

/// Ticks of a message that was read; bright enough for the blue bubble.
const READ: Color32 = Color32::from_rgb(0x86, 0xF3, 0xFF);

impl Bubble<'_> {
    fn show(&self, ui: &mut egui::Ui, pictures: &mut Pictures, actions: &mut Vec<MsgAction>) {
        let (m, p) = (self.m, theme::of(ui));
        let sticker = matches!(&m.body, MsgBody::File { name, once: false, .. } if media::is_sticker(name));
        let deleted = matches!(m.body, MsgBody::Deleted);
        let big = matches!(&m.body, MsgBody::Text(t) if big_emoji(t));
        let once = m.body.is_once() || matches!(m.body, MsgBody::Opened | MsgBody::OpenedVideo);
        let bare = sticker || big;
        let visual = matches!(&m.body, MsgBody::File { name, once: false, .. } if media::is_picture(name) && m.body.file_state() == FileState::Ready) && !sticker;
        let text = if bare || once { p.text } else if m.mine { Color32::WHITE } else if deleted { p.muted } else { p.text };
        let faint = text.gamma_multiply(0.72);
        let mut meta = local(m.ts).format("%H:%M").to_string();
        if let Some(e) = m.expires {
            meta = format!("{} {}  {meta}", icon::TIMER, i18n::ttl(Some(e.saturating_sub(now()).max(1))));
        }
        let pinned = self.client.core.is_pinned(self.id, &m.id);
        if pinned {
            meta = format!("{} {meta}", icon::PUSH_PIN);
        }
        if m.edited {
            meta = format!("{} {meta}", tr("edited"));
        }
        let small = |c| egui::TextFormat::simple(FontId::proportional(11.0), c);
        let mut line = egui::text::LayoutJob::default();
        line.append(&meta, 0.0, small(Color32::PLACEHOLDER));
        if m.mine && !deleted {
            line.append(state_icon(m.state), 3.0, small(if m.state == State::Read { if once { p.primary } else { READ } } else { Color32::PLACEHOLDER }));
        }
        let meta = ui.painter().layout_job(line);
        let under = ui.painter().add(egui::Shape::Noop);
        // The click area for the menu goes in first: added afterwards it would lie on top and swallow every click inside.
        let bubble = ui.scope_builder(egui::UiBuilder::new().sense(Sense::click()), |ui| Frame::new().inner_margin(if bare { Margin::ZERO } else if visual { Margin::same(4) } else { Margin::symmetric(12, 7) }).show(ui, |ui| {
            ui.set_max_width(self.max_w);
            if let Some(s) = &self.sender {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(strong(s, 13.0).color(theme::name_color(s, ui.visuals().dark_mode)));
                    if self.client.on_team(&m.sender) {
                        theme::dev_tag(ui);
                    }
                });
            }
            if let Some(r) = &m.reply {
                self.quote(ui, r, text, actions);
            }
            match &m.body {
                MsgBody::Text(t) if big => {
                    let r = ui.add(egui::Label::new(RichText::new(plain(t)).size(46.0)).sense(Sense::click()));
                    r.context_menu(|ui| self.menu(ui, actions));
                    let at = ui.allocate_exact_size(vec2(r.rect.width().max(meta.size().x + 14.0), 20.0), Sense::hover()).0;
                    time_pill(ui, at.right_bottom(), meta);
                }
                MsgBody::Text(t) if Core::invite_name(t).is_some() => {
                    let name = Core::invite_name(t).unwrap_or_default();
                    if self.card(ui, icon::USERS_THREE, &name, tr("Invite to a group"), (text, faint), !m.mine) {
                        actions.push(MsgAction::Join(t.clone()));
                    }
                    self.foot(ui, meta, faint);
                }
                MsgBody::Text(t) if contact_in(t).is_some() => {
                    let (id, name) = contact_in(t).unwrap_or_default();
                    let me = Some(&id) == self.client.core.me.as_ref();
                    let sub = if me { tr("You") } else if self.client.core.chats.contains_key(&id) { tr("Open chat") } else { tr("Add contact") };
                    if self.card(ui, icon::USER, &name, sub, (text, faint), !me) {
                        actions.push(MsgAction::Contact(id, name));
                    }
                    self.foot(ui, meta, faint);
                }
                MsgBody::Text(t) => {
                    let (t, marks) = self.client.core.text_of(t, &m.mentions);
                    self.text(ui, &t, &marks, (text, faint), meta, actions);
                }
                MsgBody::Poll(q) => self.poll(ui, q, (text, faint), meta, actions),
                MsgBody::File { once: true, .. } | MsgBody::Opened | MsgBody::OpenedVideo => self.once(ui, meta, actions),
                MsgBody::File { name, file, .. } if visual || sticker => {
                    self.file(ui, name, file, sticker, (text, faint), pictures, actions);
                    time_pill(ui, ui.min_rect().right_bottom() - Vec2::splat(6.0), meta);
                }
                MsgBody::File { name, file, .. } => {
                    self.file(ui, name, file, sticker, (text, faint), pictures, actions);
                    self.foot(ui, meta, faint);
                }
                MsgBody::Deleted => self.text(ui, &format!("{}  {}", icon::PROHIBIT, tr("Message deleted")), &[], (faint, faint), meta, actions),
                MsgBody::System(_) => {}
            }
        }));
        let rect = bubble.response.rect;
        if !bare && ui.is_rect_visible(rect) {
            let color = if m.mine { self.skin.mine } else { self.skin.theirs };
            if once {
                ui.painter().set(under, egui::Shape::rect_filled(rect, 28.0, p.high));
            } else {
            ui.painter().set(under, theme::bubble(ui.painter(), rect, m.mine, !self.run.0, !self.run.1, color, self.corner));
            }
        }
        bubble.response.context_menu(|ui| self.menu(ui, actions));
        if !deleted {
            self.tools(ui, rect, actions);
        }
        self.reactions(ui, actions);
    }

    /// Something to look at once or twice: a ring with the looks left, bright as long as it can be opened.
    fn once(&self, ui: &mut egui::Ui, meta: std::sync::Arc<egui::Galley>, actions: &mut Vec<MsgAction>) {
        let (m, p, state) = (self.m, theme::of(ui), self.m.body.file_state());
        let open = m.body.is_once();
        let (left, looked) = m.body.looks();
        let live = open && !m.mine && self.chat.accepted;
        let (ready, offered) = (live && state == FileState::Ready, live && state == FileState::Offered);
        let name = tr(match (m.body.once_video(), ready) {
            (true, true) => "View video",
            (true, false) => "Video",
            (false, true) => "View photo",
            (false, false) => "Photo",
        });
        let note = match state {
            _ if !open => tr("Opened").to_string(),
            FileState::Lost => tr("No longer available").into(),
            _ if m.mine => if looked { tr("Opened once").into() } else { String::new() },
            FileState::Ready => if looked { tr("One look left").into() } else { String::new() },
            _ if !live => tr("Not downloaded").into(),
            FileState::Offered => format!("{} {}", icon::DOWNLOAD_SIMPLE, size_label(m.body.size())),
            FileState::Waiting if m.body.progress() > 0 => format!("{}%", m.body.progress()),
            FileState::Waiting => tr("Downloading…").into(),
        };
        let on = ready || offered;
        let ink = if on { p.text } else { p.muted };
        // As high as a line of text.
        let size = theme::message_size();
        let a = ui.painter().layout_no_wrap(name.into(), if on { theme::semibold(size) } else { FontId::proportional(size) }, ink);
        let b = ui.painter().layout_no_wrap(if note.is_empty() { note.clone() } else { format!("{note}  ·  ") }, FontId::proportional(11.0), p.muted);
        let (rect, r) = ui.allocate_exact_size(vec2(42.0 + a.size().x + b.size().x + meta.size().x, a.size().y.max(24.0)), if on { Sense::click() } else { Sense::hover() });
        let (y, hot) = (rect.center().y, theme::fade(ui.ctx(), r.id.with("hot"), on && r.hovered(), 0.12));
        theme::look_ring(ui.painter(), egui::pos2(rect.left() + 11.0, y), 12.0 + hot, if open { left } else { 0 }, if on { theme::ONCE } else { p.muted });
        let mut x = rect.left() + 31.0;
        for (line, gap) in [(a, 11.0), (b, 0.0), (meta, 0.0)] {
            let wide = line.size().x + gap;
            ui.painter().galley(egui::pos2(x, y - line.size().y / 2.0), line, p.muted);
            x += wide;
        }
        if !on {
            return;
        }
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, if offered { format!("{name}, {}", tr("Click to download")) } else if note.is_empty() { name.to_string() } else { format!("{name}, {note}") }));
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(if ready { MsgAction::Once(m.id.clone()) } else { MsgAction::Fetch(m.id.clone()) });
        }
    }

    /// The time, below on the right.
    fn foot(&self, ui: &mut egui::Ui, meta: std::sync::Arc<egui::Galley>, color: Color32) {
        ui.add_space(1.0);
        let right = ui.min_rect().right();
        let (r, _) = ui.allocate_exact_size(meta.size(), Sense::hover());
        ui.painter().galley(egui::pos2(right - meta.size().x, r.top()), meta, color);
    }

    /// An icon with two lines. True when it was clicked.
    fn card(&self, ui: &mut egui::Ui, glyph: &str, title: &str, sub: &str, (text, faint): (Color32, Color32), active: bool) -> bool {
        let line = |t: &str, font: FontId, c: Color32| {
            let mut job = egui::text::LayoutJob::simple_singleline(t.into(), font, c);
            job.wrap = egui::text::TextWrapping::truncate_at_width(self.max_w - 90.0);
            ui.painter().layout_job(job)
        };
        let (a, b) = (line(title, theme::semibold(14.5), text), line(sub, FontId::proportional(12.5), faint));
        let size = vec2(a.size().x.max(b.size().x) + 60.0, 44.0);
        let (rect, r) = ui.allocate_exact_size(size, if active { Sense::click() } else { Sense::hover() });
        let g = ui.painter();
        let c = rect.left_center() + vec2(20.0, 0.0);
        g.circle_filled(c, 20.0, text.gamma_multiply(if active && r.hovered() { 0.28 } else { 0.16 }));
        g.text(c, Align2::CENTER_CENTER, glyph, FontId::proportional(21.0), text);
        let y = rect.center().y;
        g.galley(egui::pos2(rect.left() + 52.0, y - a.size().y), a, text);
        g.galley(egui::pos2(rect.left() + 52.0, y + 1.0), b, faint);
        if !active {
            return false;
        }
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{title}, {sub}")));
        r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// Choices to click, or the results once I voted.
    fn poll(&self, ui: &mut egui::Ui, q: &engine::chat::Poll, (text, faint): (Color32, Color32), meta: std::sync::Arc<egui::Galley>, actions: &mut Vec<MsgAction>) {
        let width = 290.0_f32.min(self.max_w);
        ui.set_width(width);
        let size = theme::message_size();
        let kind = tr(if q.closed { "Final results" } else if q.multi { "Poll · several answers" } else { "Poll" });
        for (t, font, color) in [(q.question.as_str(), theme::semibold(size), text), (kind, FontId::proportional(12.0), faint)] {
            let t = ui.painter().layout(t.into(), font, color, width);
            let (r, _) = ui.allocate_exact_size(vec2(width, t.size().y), Sense::hover());
            ui.painter().galley(r.min, t, color);
        }
        ui.add_space(4.0);
        let mine = self.client.core.me.as_ref().and_then(|me| q.votes.get(me));
        let open = self.can_vote(q);
        let results = !open || mine.is_some_and(|v| !v.is_empty());
        let voters = q.votes.values().filter(|v| !v.is_empty()).count();
        let id = egui::Id::unique(("poll", &self.m.id));
        let mut chosen: BTreeSet<u8> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        for (i, o) in q.options.iter().enumerate() {
            let i = i as u8;
            let label = ui.painter().layout(o.clone(), FontId::proportional(size), text, width - if results { 74.0 } else { 36.0 });
            if results {
                let count = q.votes.values().filter(|v| v.contains(&i)).count();
                let part = ui.ctx().animate_value_with_time(id.with(i), count as f32 / voters.max(1) as f32, 0.4);
                let (r, resp) = ui.allocate_exact_size(vec2(width, label.size().y + 11.0), Sense::hover());
                let g = ui.painter();
                g.text(r.left_top() + vec2(0.0, 2.0), Align2::LEFT_TOP, format!("{}%", (part * 100.0).round()), theme::semibold(13.0), text);
                if mine.is_some_and(|v| v.contains(&i)) {
                    g.text(r.right_top() + vec2(0.0, 2.0), Align2::RIGHT_TOP, icon::CHECK, FontId::proportional(16.0), text);
                }
                let bar = Rect::from_min_max(egui::pos2(r.left() + 46.0, r.bottom() - 6.0), egui::pos2(r.right(), r.bottom() - 2.0));
                g.rect_filled(bar, 2.0, text.gamma_multiply(0.2));
                g.rect_filled(bar.with_max_x(bar.left() + bar.width() * part), 2.0, text);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{o}: {count}")));
                g.galley(r.left_top() + vec2(46.0, 0.0), label, text);
            } else {
                let (r, resp) = ui.allocate_exact_size(vec2(width, label.size().y + 12.0), Sense::click());
                let on = chosen.contains(&i);
                let g = ui.painter();
                let c = egui::pos2(r.left() + 11.0, r.center().y);
                let (ring, round) = (Rect::from_center_size(c, Vec2::splat(20.0)), if q.multi { 5.0 } else { 10.0 });
                g.rect_filled(ring, round, text.gamma_multiply(if on { 1.0 } else if resp.hovered() { 0.16 } else { 0.0 }));
                g.rect_stroke(ring, round, egui::Stroke::new(1.8, text.gamma_multiply(if resp.has_focus() { 1.0 } else { 0.6 })), egui::StrokeKind::Inside);
                if on {
                    g.text(c, Align2::CENTER_CENTER, icon::CHECK, FontId::proportional(14.0), if self.m.mine { self.skin.mine } else { self.skin.theirs });
                }
                g.galley(egui::pos2(r.left() + 34.0, r.center().y - label.size().y / 2.0), label, text);
                resp.widget_info(|| egui::WidgetInfo::selected(if q.multi { egui::Role::CheckBox } else { egui::Role::RadioButton }, true, on, o));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    if !q.multi {
                        actions.push(MsgAction::Vote(self.m.id.clone(), vec![i]));
                    } else if !chosen.remove(&i) {
                        chosen.insert(i);
                    }
                }
            }
        }
        ui.data_mut(|d| d.insert_temp(id, chosen.clone()));
        let voting = !results && q.multi;
        let label = if voting { tr("Vote").to_string() } else { trf("%d voted", &[&voters.to_string()]) };
        let ready = if voting { !chosen.is_empty() } else { voters > 0 };
        let t = ui.painter().layout_no_wrap(label.clone(), theme::semibold(13.0), text.gamma_multiply(if ready || !voting { 1.0 } else { 0.5 }));
        let (r, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
        let hit = Rect::from_min_size(r.min, vec2(t.size().x + 10.0, 26.0));
        let b = ui.interact(hit, id.with("foot"), if ready { Sense::click() } else { Sense::hover() });
        if ready && (b.hovered() || b.has_focus()) {
            ui.painter().line_segment([egui::pos2(r.left(), r.center().y + 9.0), egui::pos2(r.left() + t.size().x, r.center().y + 9.0)], egui::Stroke::new(1.0, text));
        }
        ui.painter().galley(egui::pos2(r.left(), r.center().y - t.size().y / 2.0), t, text);
        ui.painter().galley(r.right_bottom() - meta.size(), meta, faint);
        if ready {
            b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
            if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                actions.push(if voting { MsgAction::Vote(self.m.id.clone(), chosen.into_iter().collect()) } else { MsgAction::Voters(self.m.id.clone()) });
            }
        }
    }

    fn can_vote(&self, q: &engine::chat::Poll) -> bool {
        let blocked = self.chat.group.is_none() && self.client.core.is_blocked(self.id);
        !q.closed && self.chat.accepted && !self.chat.left && !blocked
    }

    /// The message this one answers; a click goes there.
    fn quote(&self, ui: &mut egui::Ui, id: &str, color: Color32, actions: &mut Vec<MsgAction>) {
        let here = self.chat.msgs.iter().rfind(|m| m.id == id);
        let found = here.or_else(|| self.client.core.v2.stories.iter().find(|m| m.id == id));
        let name = found.map_or(tr("Message").into(), |m| who(self.client.core.name_of(&m.sender)));
        let text = found.map_or(tr("No longer available").into(), |m| summary(&self.client.core, m));
        let line = |t: String, font: FontId, c: Color32| {
            let mut job = egui::text::LayoutJob::simple_singleline(t, font, c);
            job.wrap = egui::text::TextWrapping::truncate_at_width(self.max_w - 50.0);
            ui.painter().layout_job(job)
        };
        let (a, b) = (line(name.clone(), theme::semibold(12.5), color), line(text, FontId::proportional(13.0), color.gamma_multiply(0.8)));
        let (rect, r) = ui.allocate_exact_size(vec2(a.size().x.max(b.size().x) + 24.0, 42.0), Sense::click());
        let g = ui.painter();
        g.rect_filled(rect, 10.0, color.gamma_multiply(0.13));
        g.rect_filled(Rect::from_min_size(rect.min + vec2(5.0, 7.0), vec2(3.0, 28.0)), 2.0, color.gamma_multiply(0.7));
        g.galley(rect.min + vec2(15.0, 4.0), a, color);
        g.galley(rect.min + vec2(15.0, 21.0), b, color);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, trf("Reply to %s", &[&name])));
        if here.is_some() && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(MsgAction::Jump(id.into()));
        }
        ui.add_space(2.0);
    }

    /// Buttons beside the bubble while the mouse is on its line.
    fn tools(&self, ui: &mut egui::Ui, bubble: Rect, actions: &mut Vec<MsgAction>) {
        let id = egui::Id::unique(("tools", &self.m.id));
        let (smile, more) = (id.with("smile"), id.with("more"));
        let open = [smile, more].iter().any(|i| egui::Popup::is_id_open(ui.ctx(), *i));
        let row = Rect::from_x_y_ranges(ui.max_rect().x_range(), bubble.y_range());
        if self.chat.left || !(open || ui.rect_contains_pointer(row)) {
            return;
        }
        let p = theme::of(ui);
        let side = if self.m.mine { -1.0 } else { 1.0 };
        let start = if self.m.mine { bubble.left() } else { bubble.right() };
        let y = bubble.center().y;
        let button = |n: f32, glyph: &str, tip: &str, key: &str| {
            let r = Rect::from_center_size(egui::pos2(start + side * (20.0 + 30.0 * n), y), Vec2::splat(28.0));
            let resp = ui.interact(r, id.with(key), Sense::click());
            let hot = resp.hovered() || resp.has_focus();
            let (pop, big) = (theme::pop(ui.ctx(), id, 0.24, 0.03 * n), theme::fade(ui.ctx(), resp.id.with("hot"), hot, 0.12));
            ui.painter().circle_filled(r.center(), (14.0 + 1.5 * big) * pop, theme::alpha(p.bubble, (190.0 + 65.0 * big) as u8));
            theme::glyph(ui.painter(), r.center(), glyph, 17.0, (1.0 + 0.12 * big) * pop, theme::mix(p.muted, p.text, big));
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip)
        };
        let r = button(0.0, icon::SMILEY, tr("React"), "a");
        egui::Popup::menu(&r).id(smile).show(|ui| self.quick(ui, actions));
        if button(1.0, icon::ARROW_BEND_UP_LEFT, tr("Reply"), "b").clicked() {
            actions.push(MsgAction::Reply(self.m.id.clone()));
        }
        let r = button(2.0, icon::DOTS_THREE, tr("More"), "c");
        egui::Popup::menu(&r).id(more).show(|ui| self.menu(ui, actions));
    }

    fn quick(&self, ui: &mut egui::Ui, actions: &mut Vec<MsgAction>) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (i, e) in REACTIONS.into_iter().enumerate() {
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                let big = theme::bounce(ui.ctx(), r.id.with("hot"), r.hovered() || r.has_focus(), 0.2);
                let pop = theme::pop(ui.ctx(), r.id, 0.3, 0.028 * i as f32);
                theme::glyph(ui.painter(), rect.center(), &plain(e), 22.0, pop * (1.0 + 0.25 * big), ui.visuals().text_color());
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, e));
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    actions.push(MsgAction::React(self.m.id.clone(), e));
                    ui.close();
                }
            }
        });
    }

    fn menu(&self, ui: &mut egui::Ui, actions: &mut Vec<MsgAction>) {
        let m = self.m;
        let blocked = self.chat.group.is_none() && self.client.core.is_blocked(if m.mine { self.id } else { &m.sender });
        let live = !matches!(m.body, MsgBody::Deleted) && !self.chat.left && !blocked;
        if live {
            self.quick(ui, actions);
        }
        let mut item = |on: bool, glyph: &str, label: &str, a: &dyn Fn() -> MsgAction| {
            if on && ui.button(format!("{glyph}  {label}")).clicked() {
                actions.push(a());
                ui.close();
            }
        };
        item(live, icon::ARROW_BEND_UP_LEFT, tr("Reply"), &|| MsgAction::Reply(m.id.clone()));
        let pinned = self.client.core.is_pinned(self.id, &m.id);
        if pinned || engine::chat::can_pin(m) {
            item(live, if pinned { icon::PUSH_PIN_SLASH } else { icon::PUSH_PIN }, tr(if pinned { "Unpin" } else { "Pin for everyone" }), &|| MsgAction::Pin(m.id.clone(), !pinned));
        }
        let written = if let MsgBody::Text(t) = &m.body { self.client.core.text_of(t, &m.mentions).0 } else { String::new() };
        let card = contact_in(&written).is_some();
        let link = engine::links::find(&written).into_iter().next().map(|l| l.1).unwrap_or_default();
        item(!link.is_empty(), icon::ARROW_SQUARE_OUT, tr("Open link"), &|| MsgAction::Open(link.clone()));
        item(!link.is_empty(), icon::LINK_SIMPLE, tr("Copy link"), &|| MsgAction::Copy(link.clone()));
        let ready = matches!(&m.body, MsgBody::File { once: false, .. }) && m.body.file_state() == FileState::Ready;
        item(live && m.mine && !written.is_empty() && !card, icon::PENCIL_SIMPLE, tr("Edit"), &|| MsgAction::Edit(m.id.clone(), written.clone()));
        if let MsgBody::Poll(q) = &m.body {
            let voted = self.client.core.me.as_ref().and_then(|me| q.votes.get(me)).is_some_and(|v| !v.is_empty());
            item(voted && self.can_vote(q), icon::ARROW_COUNTER_CLOCKWISE, tr("Take back my vote"), &|| MsgAction::Vote(m.id.clone(), vec![]));
            item(m.mine && self.can_vote(q), icon::LOCK_SIMPLE, tr("Close poll"), &|| MsgAction::ClosePoll(m.id.clone()));
        }
        let whole = !written.is_empty() || ready;
        item(whole, icon::ARROW_BEND_UP_RIGHT, tr("Forward"), &|| MsgAction::Forward(m.id.clone()));
        item(!written.is_empty(), icon::COPY, tr("Copy message"), &|| MsgAction::Copy(written.clone()));
        if let MsgBody::File { name, .. } = &m.body {
            item(ready, icon::DOWNLOAD_SIMPLE, tr("Save file…"), &|| MsgAction::Save { id: m.id.clone(), name: name.clone() });
        }
        item(true, icon::TRASH, tr("Delete"), &|| MsgAction::Delete { id: m.id.clone(), mine: m.mine && live });
    }

    fn reactions(&self, ui: &mut egui::Ui, actions: &mut Vec<MsgAction>) {
        if self.m.reactions.is_empty() {
            return;
        }
        let p = theme::of(ui);
        let core = &self.client.core;
        let mut by: std::collections::BTreeMap<&str, Vec<&String>> = Default::default();
        for (from, e) in &self.m.reactions {
            by.entry(e).or_default().push(from);
        }
        let layout = if self.m.mine { Layout::right_to_left(Align::Min) } else { Layout::left_to_right(Align::Min) };
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 26.0), layout, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (e, from) in by {
                let mine = from.iter().any(|f| Some(*f) == core.me.as_ref());
                let label = if from.len() > 1 { format!("{} {}", plain(e), from.len()) } else { plain(e) };
                let g = ui.painter().layout_no_wrap(label, FontId::proportional(14.0), p.text);
                let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 16.0, 24.0), Sense::click());
                // Again when one more joins.
                let pop = theme::pop(ui.ctx(), egui::Id::unique(("reaction", &self.m.id, e, from.len())), 0.36, 0.0);
                let (at, from_here) = (rect, theme::mark(ui));
                ui.painter().rect_filled(at, 12.0, if mine { theme::mix(p.bubble, p.strong, 0.35) } else { p.bubble });
                ui.painter().rect_stroke(at, 12.0, egui::Stroke::new(1.0, theme::alpha(if mine { p.primary } else { p.muted }, 90)), egui::StrokeKind::Inside);
                ui.painter().galley(rect.center() - g.size() / 2.0, g, p.text);
                theme::shift(ui, from_here, theme::scaled(rect.center(), 0.5 + 0.5 * pop));
                let names: Vec<String> = from.iter().map(|f| who(core.name_of(f))).collect();
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{e} {}", names.join(", "))));
                if r.on_hover_text(names.join(", ")).clicked() && !self.chat.left {
                    actions.push(MsgAction::ReactSame(self.m.id.clone(), e.into()));
                }
            }
        });
    }

    /// Play button, how far it is, and the time.
    fn audio(&self, ui: &mut egui::Ui, name: &str, key: u64, (text, faint): (Color32, Color32), pictures: &mut Pictures, actions: &mut Vec<MsgAction>) {
        let on = self.sound.filter(|s| s.key == key);
        if on.is_some_and(|s| !s.paused()) {
            ui.ctx().request_repaint();
        }
        if !media::is_voice(name) {
            ui.add(egui::Label::new(strong(name, 14.0).color(text)).truncate());
        }
        // The same way round in my own messages, which are laid out from the right.
        let width = ui.available_width().min(290.0);
        ui.allocate_ui_with_layout(vec2(width, 40.0), Layout::left_to_right(Align::Center), |ui| {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
            let hot = theme::fade(ui.ctx(), resp.id.with("hot"), resp.hovered() || resp.has_focus(), 0.12);
            let down = theme::fade(ui.ctx(), resp.id.with("down"), resp.is_pointer_button_down_on(), 0.07);
            ui.painter().circle_filled(r.center(), 20.0 - 2.0 * down, text.gamma_multiply(0.16 + 0.1 * hot));
            let playing = on.is_some_and(|s| !s.paused());
            let turn = theme::bounce(ui.ctx(), resp.id.with("turn"), playing, 0.26);
            theme::glyph(ui.painter(), r.center(), if playing { icon::PAUSE } else { icon::PLAY }, 20.0, 0.5 + 0.5 * if playing { turn } else { 1.0 - turn.min(1.0) }, text);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr(if playing { "Pause" } else { "Play" })));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                actions.push(MsgAction::Sound(key, self.m.id.clone()));
            }
            let (bar, resp) = ui.allocate_exact_size(vec2(width - 140.0, 40.0), Sense::click());
            let y = bar.center().y;
            let track = |to: f32| Rect::from_x_y_ranges(bar.left()..=to, y - 2.0..=y + 2.0);
            ui.painter().rect_filled(track(bar.right()), 2.0, text.gamma_multiply(0.3));
            let part = on.and_then(|s| Some(s.position().as_secs_f32() / s.total()?.as_secs_f32())).unwrap_or(0.0).clamp(0.0, 1.0);
            if on.is_some() {
                let x = bar.left() + bar.width() * part;
                ui.painter().rect_filled(track(x), 2.0, text);
                ui.painter().circle_filled(egui::pos2(x, y), 6.0, text);
                if let (true, Some(at)) = (resp.clicked(), resp.interact_pointer_pos()) {
                    actions.push(MsgAction::Seek((at.x - bar.left()) / bar.width()));
                }
            }
            let time = match on {
                Some(s) => s.total().map_or(clock(s.position()), |t| format!("{} / {}", clock(s.position()), clock(t))),
                None if media::is_voice(name) => pictures.length(key, || self.client.voice_length(self.id, &self.m.id)).map_or_else(|| size_label(self.m.body.size()), clock),
                None => size_label(self.m.body.size()),
            };
            ui.label(RichText::new(time).size(12.5).color(faint));
        });
    }

    /// The time sits on the last line when it fits there, otherwise on its own.
    fn text(&self, ui: &mut egui::Ui, t: &str, marks: &[(std::ops::Range<usize>, bool)], (color, faint): (Color32, Color32), meta: std::sync::Arc<egui::Galley>, actions: &mut Vec<MsgAction>) {
        let wrap = self.max_w - 24.0;
        let size = theme::message_size();
        let mut job = egui::text::LayoutJob { wrap: egui::text::TextWrapping::wrap_at_width(wrap), ..Default::default() };
        let links = engine::links::find(t);
        let accent = if self.m.mine { color } else { self.skin.accent };
        // Names and addresses, in the order they stand. Where they overlap, the address wins.
        let mut parts: Vec<(&std::ops::Range<usize>, Option<bool>)> = links.iter().map(|(r, _)| (r, None)).collect();
        parts.extend(marks.iter().filter(|(m, _)| !links.iter().any(|(l, _)| l.start < m.end && m.start < l.end)).map(|(r, me)| (r, Some(*me))));
        parts.sort_by_key(|(r, _)| r.start);
        let mut at = 0;
        for (r, me) in parts {
            job.append(&t[at..r.start], 0.0, egui::TextFormat::simple(FontId::proportional(size), color));
            let mut f = egui::TextFormat::simple(if me.is_some() { theme::semibold(size) } else { FontId::proportional(size) }, accent);
            match me {
                None => f.underline = egui::Stroke::new(1.0, accent),
                Some(true) => f.background = theme::alpha(self.skin.accent, 45),
                Some(false) => {}
            }
            job.append(&t[r.clone()], 0.0, f);
            at = r.end;
        }
        job.append(&t[at..], 0.0, egui::TextFormat::simple(FontId::proportional(size), color));
        let galley = ui.painter().layout_job(job);
        let last = galley.rows.last().map_or(0.0, |r| r.rect().right());
        let need = last + 12.0 + meta.size().x;
        let fits = need <= wrap;
        let size = vec2(galley.size().x.max(if fits { need } else { meta.size().x }), galley.size().y + if fits { 0.0 } else { meta.size().y });
        let r = ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
            ui.set_min_size(size);
            ui.add(egui::Label::new(galley.clone()).selectable(true))
        });
        ui.painter().galley(r.response.rect.right_bottom() - meta.size() + vec2(2.0, 2.0), meta, faint);
        let over = r.inner.hover_pos().and_then(|at| under(&galley, at - r.inner.rect.min, t, &links));
        if let Some(url) = over {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if r.inner.clicked() {
                actions.push(MsgAction::Open(url.to_owned()));
            }
        }
        r.inner.context_menu(|ui| self.menu(ui, actions));
    }

    fn file(&self, ui: &mut egui::Ui, name: &str, file: &FileRef, sticker: bool, (text, faint): (Color32, Color32), pictures: &mut Pictures, actions: &mut Vec<MsgAction>) {
        let (state, size) = (self.m.body.file_state(), self.m.body.size());
        let ready = state == FileState::Ready;
        let save = || MsgAction::Save { id: self.m.id.clone(), name: name.to_owned() };
        let key = hash(&file.id);
        let picture = (ready && media::is_picture(name)).then(|| pictures.get(ui.ctx(), key, media::is_gif(name), || self.client.content(self.id, &self.m.id))).flatten();
        if let Some(pic) = picture {
            let tex = pic.frame(ui);
            let size = tex.resolution_vec2();
            let limit = if sticker { 160.0 } else { 340.0_f32.min(self.max_w) };
            let scale = (limit / size.x.max(size.y)).min(1.0);
            let r = ui.add(egui::Image::new(tex).fit_to_exact_size(size * scale).corner_radius(12).sense(Sense::click()));
            if r.clicked() && !sticker {
                actions.push(MsgAction::View(key));
            }
            r.context_menu(|ui| self.menu(ui, actions));
            return;
        }
        if ready && media::is_audio(name) {
            self.audio(ui, name, key, (text, faint), pictures, actions);
            return;
        }
        let video = ready && media::is_video(name);
        let row = vec2(280.0_f32.min(self.max_w), 44.0);
        ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
            let offered = state == FileState::Offered && self.chat.accepted;
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(40.0), if video || offered { Sense::click() } else { Sense::hover() });
            ui.painter().circle_filled(r.center(), 20.0, text.gamma_multiply(if (video || offered) && resp.hovered() { 0.28 } else { 0.16 }));
            if video {
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Play")));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Play")).clicked() {
                    actions.push(MsgAction::Video(self.m.id.clone()));
                }
            } else if offered {
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Download")));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Download")).clicked() {
                    actions.push(MsgAction::Fetch(self.m.id.clone()));
                }
            }
            if state == FileState::Waiting && self.chat.accepted {
                egui::Spinner::new().color(text).paint_at(ui, r.shrink(10.0));
            } else {
                let glyph = if state == FileState::Lost { icon::PROHIBIT } else if offered { icon::DOWNLOAD_SIMPLE } else if video { icon::PLAY } else { icon::FILE };
                ui.painter().text(r.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(21.0), text);
            }
            // Of a voice message the size says little, and its length is only known once it is here.
            let with_size = |t: &str| if media::is_voice(name) { t.to_string() } else { format!("{} · {t}", size_label(size)) };
            let sub = match state {
                FileState::Ready => size_label(size),
                FileState::Waiting if self.chat.accepted && self.m.body.progress() > 0 => with_size(&format!("{}%", self.m.body.progress())),
                FileState::Waiting if self.chat.accepted => with_size(tr("Downloading…")),
                FileState::Waiting | FileState::Offered => with_size(tr("Not downloaded")),
                FileState::Lost => tr("No longer available").into(),
            };
            ui.allocate_ui_with_layout(vec2(row.x - 104.0, 40.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(row.x - 104.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                let label = if media::is_voice(name) { tr("Voice message") } else if media::is_video(name) { tr("Video") } else { name };
                ui.add(egui::Label::new(strong(label, 14.5).color(text)).truncate().halign(Align::LEFT));
                ui.label(RichText::new(sub).small().color(faint));
            });
            let download = egui::Button::new(RichText::new(icon::DOWNLOAD_SIMPLE).size(21.0).color(text)).frame(false).min_size(Vec2::splat(40.0));
            if ready && ui.add(download).on_hover_text(tr("Save file…")).clicked() {
                actions.push(save());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_from_another_relay_moves_to_ours() {
        let dir = std::env::temp_dir().join(format!("ghosting-moves-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, proxy) = (dir.join("a.db"), Some("127.0.0.1:1".to_string()));
        let old = Client::create_via(path.clone(), "password1", "ws://192.168.1.2:8080/ws".into(), proxy.clone(), "PC".into(), false, Box::new(|| {})).unwrap();
        let me = old.core.me.clone();
        let mut u = Unlocked::new(old);
        u.c.pump();
        drop(u);
        let c = Client::unlock(path, "password1", Box::new(|| {})).unwrap();
        assert_eq!((c.core.server.as_str(), &c.core.v2.proxy, &c.core.me), (crate::SERVER, &proxy, &me));
        drop(c);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_notification_shows_only_what_it_may() {
        let mut core = Core::new_account(String::new(), "PC".into());
        let mut c = Chat::default();
        let m = |mine, body| Msg { id: "1".into(), state: State::Sent, mine, sender: "x".into(), ts: 1, expires: None, body, reply: None, reactions: Default::default(), edited: false, mentions: vec![] };
        c.msgs = vec![m(false, MsgBody::Text("hi\nthere".into()))];
        c.accepted = false;
        core.chats.insert("x".into(), c);
        assert_eq!(notice(&core, "x"), None, "not accepted yet");
        core.chats.get_mut("x").unwrap().accepted = true;
        assert_eq!(notice(&core, "x").as_deref(), Some("hi"));
        core.chats.get_mut("x").unwrap().msgs.push(m(false, MsgBody::File { name: "voice_message.wav".into(), file: FileRef::default(), more: vec![], once: false, looks: 0, data: String::new() }));
        assert_eq!(notice(&core, "x").as_deref(), Some(tr("Voice message")));
        core.chats.get_mut("x").unwrap().msgs.push(m(true, MsgBody::Text("mine".into())));
        assert_eq!(notice(&core, "x"), None);
    }

    #[test]
    fn mentions_are_offered_while_a_name_is_typed() {
        let people: Vec<(String, String)> = [("1", "Mali"), ("2", "Bob Marley"), ("3", "มะลิ")].map(|(a, b)| (a.into(), b.into())).into();
        let ask = |t: &str| mention(t, t.chars().count(), &people).map(|(at, f)| (at, f.iter().map(|p| p.0.clone()).collect::<Vec<_>>().join("")));
        assert_eq!(ask("ว่าไง @"), Some((6, "123".into())));
        assert_eq!(ask("@bob m"), Some((0, "2".into())));
        assert_eq!(ask("@มะ"), Some((0, "3".into())));
        assert_eq!((ask("a@m"), ask("@zed"), ask("hi"), ask("@Mali"), ask("@Bob Marley hi")), (None, None, None, None, None));
    }
}
