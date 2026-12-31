#![windows_subsystem = "windows"]
mod chat;
mod draw;
mod editor;
mod i18n;
mod keep;
mod media;
mod platform;
mod screen;
mod settings;
mod rtc;
mod sound;
mod theme;
mod tickets;
mod tray;
mod update;
mod video;

use eframe::egui::{self, Align, Frame, Key, Layout, Margin, RichText};
use egui_phosphor::regular as icon;
use engine::client::Client;
use i18n::{engine_text, tr};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

/// The one relay this app uses; there is no setting for it. A debug build talks to one on this computer.
const SERVER: &str = if cfg!(debug_assertions) { "ws://127.0.0.1:8080/ws" } else { "wss://ghostrelay.link/ws" };
const AUTO_LOCK: [u64; 4] = [0, 1, 5, 15];
const CLIPBOARD: [u64; 3] = [15, 30, 60];

/// Settings that must apply before unlocking, kept beside the profile. Nothing secret.
#[derive(Clone, PartialEq)]
struct Prefs {
    theme: egui::ThemePreference,
    lang: String,
    block_capture: bool,
    /// Minutes without input before locking; 0 = lock when minimized.
    lock_minutes: u64,
    lock_with_windows: bool,
    clipboard_secs: u64,
    notify: Notices,
    /// Closing the window leaves the app running by the clock.
    tray: bool,
    /// For while the profile is locked: the random token the relay knows this computer's anonymous connection by,
    /// and the proxy it goes through.
    wake: Option<(String, String)>,
    look: theme::Look,
    text_size: i32,
    corner: i32,
}

/// What a Windows notification may say.
#[derive(Clone, Copy, PartialEq)]
enum Notices {
    Off,
    Hidden,
    Name,
    Message,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { theme: egui::ThemePreference::System, lang: "system".into(), block_capture: true, lock_minutes: 5, lock_with_windows: true, clipboard_secs: 30, notify: Notices::Message, tray: false, wake: None, look: theme::Look::default(), text_size: theme::TEXT, corner: theme::CORNER }
    }
}

impl Prefs {
    fn parse(text: &str) -> Self {
        let mut p = Prefs::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "theme" => {
                    p.theme = match v {
                        "light" => egui::ThemePreference::Light,
                        "dark" => egui::ThemePreference::Dark,
                        _ => egui::ThemePreference::System,
                    }
                }
                "look" => p.look = theme::Look::parse(v).unwrap_or_default(),
                "text_size" => p.text_size = v.parse().ok().filter(|n| theme::TEXT_SIZES.contains(n)).unwrap_or(p.text_size),
                "corner" => p.corner = v.parse().ok().filter(|n| theme::CORNERS.contains(n)).unwrap_or(p.corner),
                "lang" if i18n::LANGS.contains(&v) => p.lang = v.into(),
                // Anything but an explicit "false" keeps the protections on.
                "block_capture" => p.block_capture = v != "false",
                "lock_with_windows" => p.lock_with_windows = v != "false",
                "lock_minutes" => p.lock_minutes = v.parse().ok().filter(|n| AUTO_LOCK.contains(n)).unwrap_or(p.lock_minutes),
                "clipboard_secs" => p.clipboard_secs = v.parse().ok().filter(|n| CLIPBOARD.contains(n)).unwrap_or(p.clipboard_secs),
                "tray" => p.tray = v == "true",
                "wake" => p.wake = v.split_once(' ').filter(|(t, _)| t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())).map(|(t, x)| (t.into(), x.into())),
                "notify" => {
                    p.notify = match v {
                        "off" => Notices::Off,
                        "name" => Notices::Name,
                        "message" => Notices::Message,
                        _ => Notices::Hidden,
                    }
                }
                _ => {}
            }
        }
        p
    }

    fn text(&self) -> String {
        let theme = match self.theme {
            egui::ThemePreference::Light => "light",
            egui::ThemePreference::Dark => "dark",
            egui::ThemePreference::System => "system",
        };
        let notify = match self.notify {
            Notices::Off => "off",
            Notices::Hidden => "hidden",
            Notices::Name => "name",
            Notices::Message => "message",
        };
        let wake = self.wake.as_ref().map_or(String::new(), |(t, x)| format!("wake={t} {x}\n"));
        format!(
            "{wake}tray={}\nnotify={notify}\ntheme={theme}\nlook={}\ntext_size={}\ncorner={}\nlang={}\nblock_capture={}\nlock_minutes={}\nlock_with_windows={}\nclipboard_secs={}\n",
            self.tray, self.look.encode(), self.text_size, self.corner, self.lang, self.block_capture, self.lock_minutes, self.lock_with_windows, self.clipboard_secs
        )
    }

    fn apply(&self, ctx: &egui::Context) {
        i18n::set(&self.lang);
        ctx.set_theme(self.theme);
        theme::dress(ctx, &self.look, self.text_size);
        ctx.send_viewport_cmd(egui::ViewportCommand::ContentProtected(self.block_capture));
    }
}

/// The profile when none is named: the one in the folder the program was started from if there is one, else in the user's own.
fn default_profile() -> PathBuf {
    let here = PathBuf::from("ghosting.db");
    match std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Ghosting")) {
        Some(d) if !here.exists() && std::fs::create_dir_all(&d).is_ok() => d.join(here),
        _ => here,
    }
}

fn main() -> eframe::Result {
    // `ghosting <profile.db>` lets you run two accounts side by side while testing.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.iter().find(|a| !a.starts_with("--")).map_or_else(default_profile, PathBuf::from);
    let path = std::path::absolute(&path).unwrap_or(path);
    // Beside the profile, wherever that is.
    engine::tor::home(path.with_extension("tor"));
    let Some(bell) = tray::Bell::new(&path) else { return Ok(()) };
    let _ = tray::PROFILE.set(path.clone());
    let quiet = args.iter().any(|a| a == tray::QUIET);
    tickets::founding(args.iter().any(|a| a == tickets::DESK));
    theme::MOTION.store(platform::wants_motion(), std::sync::atomic::Ordering::Relaxed);
    let prefs = Prefs::parse(&std::fs::read_to_string(path.with_extension("prefs")).unwrap_or_default());
    let logo = image::load_from_memory(chat::LOGO).expect("our own picture").into_rgba8();
    let icon = egui::IconData { width: logo.width(), height: logo.height(), rgba: logo.into_raw() };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 740.0]).with_min_inner_size([860.0, 560.0]).with_title("Ghosting").with_icon(icon),
        ..Default::default()
    };
    platform::clear_notifications(); // left over if the app was ended by force
    let end = eframe::run_native(
        "Ghosting",
        opts,
        Box::new(|cc| {
            theme::setup(&cc.egui_ctx);
            prefs.apply(&cc.egui_ctx);
            let (tx, calls) = std::sync::mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            let call: tray::Caller = std::sync::Arc::new(move |c| {
                let _ = tx.send(c);
                ctx.request_repaint();
            });
            tray::listen(call.clone());
            bell.listen(call.clone());
            Ok(Box::new(App::new(path, prefs, quiet, call, calls)))
        }),
    );
    platform::clear_notifications(); // they may name who wrote
    draw::done();
    end
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME").map_or_else(|_| "Desktop".into(), |n| format!("Desktop · {n}"))
}

/// Results of Windows Hello prompts, which block and so run off the UI thread.
enum Hello {
    Key(Result<[u8; 32], String>),
    Enabled(Result<(), String>),
}

#[derive(Default)]
struct Start {
    pass: String,
    confirm: String,
    err: String,
    /// First run: there is an account already. How it comes here is chosen next.
    have: bool,
    /// First run: link this computer to an existing account instead of creating one.
    link: bool,
    /// First run: with the 12 words alone.
    words: bool,
    /// The extra password that goes with the words, and whether its field is shown.
    extra: String,
    more: bool,
    /// The account is on its way.
    coming: Option<std::sync::mpsc::Receiver<Result<Client, String>>>,
    /// Forgot the password: typing the recovery phrase instead.
    recover: bool,
    phrase: String,
    /// First run: a backup file to restore instead.
    backup: Option<(String, Vec<u8>)>,
    /// First run: connect through Tor from the start.
    tor: bool,
    /// First run: the proxy field is shown.
    network: bool,
    proxy: String,
}

impl Start {
    fn proxy(&self) -> Option<String> {
        let proxy = if self.tor { engine::tor::TOR } else { self.proxy.trim() };
        Some(proxy.to_string()).filter(|p| !p.is_empty())
    }
}

struct App {
    path: PathBuf,
    prefs: Prefs,
    start: Start,
    pictures: media::Pictures,
    u: Option<chat::Unlocked>,
    last_input: Instant,
    /// What we put on the clipboard, and when to take it back.
    copied: Option<(String, Instant)>,
    hello_tx: Sender<Hello>,
    hello_rx: Receiver<Hello>,
    hello_busy: bool,
    /// Quick unlock is offered by itself once, when the app opens.
    hello_asked: bool,
    hello_ready: bool,
    /// Theme the title bar was last coloured for.
    tinted: Option<bool>,
    call: tray::Caller,
    calls: Receiver<tray::Call>,
    /// The icon by the clock, for which language it was made, and the number it shows.
    tray: Option<(tray::Tray, String, u32)>,
    /// Started by Windows: go straight to the tray.
    quiet: bool,
    /// Only the icon by the clock is there.
    away: bool,
    quitting: bool,
    /// While locked: hears that something is waiting. Dropping it disconnects.
    watch: Option<Box<dyn std::any::Any>>,
    /// The relay knows where to call this computer, or that it shouldn't.
    told: Option<bool>,
}

impl App {
    fn new(path: PathBuf, prefs: Prefs, quiet: bool, call: tray::Caller, calls: Receiver<tray::Call>) -> Self {
        let (hello_tx, hello_rx) = std::sync::mpsc::channel();
        App {
            path,
            prefs,
            pictures: Default::default(),
            start: Start::default(),
            u: None,
            last_input: Instant::now(),
            copied: None,
            hello_tx,
            hello_rx,
            hello_busy: false,
            hello_asked: false,
            hello_ready: platform::HELLO && platform::available(),
            tinted: None,
            call,
            calls,
            tray: None,
            quiet,
            away: false,
            quitting: false,
            watch: None,
            told: None,
        }
    }

    fn hello_enabled(&self) -> bool {
        platform::HELLO && self.path.with_extension("hello").exists()
    }

    fn hello(&mut self, ctx: &egui::Context, run: impl FnOnce(&Path) -> Hello + Send + 'static) {
        if std::mem::replace(&mut self.hello_busy, true) {
            return;
        }
        let (tx, path, ctx) = (self.hello_tx.clone(), self.path.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(run(&path));
            ctx.request_repaint();
        });
    }

    fn notify(ctx: &egui::Context) -> engine::client::Notify {
        let ctx = ctx.clone();
        Box::new(move || ctx.request_repaint())
    }

    /// The app lock is off: open without asking.
    fn open_by_itself(&mut self, ctx: &egui::Context) {
        if self.u.is_some() || !platform::lock_off(&self.path) || !self.path.exists() {
            return;
        }
        let r = platform::open_key(&self.path).ok_or_else(String::new).and_then(|k| Client::unlock_with_key(self.path.clone(), k, Self::notify(ctx)));
        match r {
            Ok(c) => self.u = Some(chat::Unlocked::new(c)),
            Err(e) if e.contains("already open") => self.start.err = engine_text(&e),
            Err(e) => {
                platform::turn_lock_on(&self.path); // tried once, not on every frame
                self.start.err = if e.is_empty() { tr("The app lock is on again. Use your password.").into() } else { engine_text(&e) };
            }
        }
    }

    fn save_prefs(&mut self) {
        if let Err(e) = std::fs::write(self.path.with_extension("prefs"), self.prefs.text()) {
            if let Some(u) = &mut self.u {
                u.toast(format!("{}{e}", tr("Couldn't save: ")));
            }
        }
    }

    /// The icon by the clock, and coming and going from it.
    fn background(&mut self, ctx: &egui::Context, unread: u32) {
        use egui::ViewportCommand as V;
        if !self.prefs.tray {
            self.tray = None;
        } else if self.tray.as_ref().is_none_or(|t| t.1 != self.prefs.lang) {
            self.tray = None; // the old one leaves before the new one comes
            self.tray = tray::Tray::new().map(|t| (t, self.prefs.lang.clone(), 0));
        }
        if let Some(t) = self.tray.as_mut().filter(|t| t.2 != unread) {
            t.0.unread(unread);
            t.2 = unread;
        }
        while let Ok(c) = self.calls.try_recv() {
            match c {
                tray::Call::Show(chat) => {
                    self.away = false;
                    ctx.send_viewport_cmd(V::Visible(true));
                    ctx.send_viewport_cmd(V::Minimized(false));
                    ctx.send_viewport_cmd(V::Focus);
                    if let (Some(id), Some(u)) = (chat, &mut self.u) {
                        u.visit(id);
                    }
                }
                tray::Call::Waiting if self.u.is_none() && self.prefs.notify != Notices::Off => {
                    let call = self.call.clone();
                    // Nowhere to say it if Windows won't show it: the app is locked.
                    let _ = platform::notify("Ghosting", tr("You may have new messages"), None, move || call(tray::Call::Show(None)));
                }
                tray::Call::Waiting => {}
                tray::Call::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(V::Close);
                }
            }
        }
        let closing = ctx.input(|i| i.viewport().close_requested()) && !self.quitting;
        // Without the icon there would be no way back.
        if (closing || std::mem::take(&mut self.quiet)) && self.tray.is_some() {
            ctx.send_viewport_cmd(V::CancelClose);
            ctx.send_viewport_cmd(V::Visible(false));
            self.away = true;
            if let Some(u) = &mut self.u {
                u.put_away();
            }
        }
    }

    /// Locked, the keys are gone from memory, so a second, anonymous connection only hears that something is waiting.
    fn listen_while_locked(&mut self) {
        let on = self.prefs.tray;
        if let Some(u) = self.u.as_mut().filter(|u| u.c.core.me.is_some()) {
            self.watch = None;
            let proxy = u.c.core.v2.proxy.clone().unwrap_or_default();
            let same = self.prefs.wake.as_ref().map(|w| &w.1) == on.then_some(&proxy);
            if self.told == Some(on) && same {
                return;
            }
            if on {
                let token = self.prefs.wake.take().map_or_else(|| engine::store::random::<32>().iter().map(|b| format!("{b:02x}")).collect(), |w| w.0);
                u.c.core.set_push(Some(engine::net::wake_endpoint(&token)));
                self.prefs.wake = Some((token, proxy));
            } else if self.prefs.wake.take().is_some() {
                u.c.core.set_push(None);
            }
            self.told = Some(on);
            if !same {
                self.save_prefs();
            }
        } else if let (true, None, None, Some((token, proxy))) = (on && self.path.exists(), &self.u, &self.watch, &self.prefs.wake) {
            let call = self.call.clone();
            let proxy = Some(proxy.as_str()).filter(|p| !p.is_empty());
            let w = engine::net::watch(SERVER, proxy, token.clone(), std::sync::Arc::new(move || call(tray::Call::Waiting)));
            self.watch = Some(Box::new(w));
        }
    }

    fn lock(&mut self) {
        self.told = None;
        if let Some(u) = self.u.as_mut().filter(|u| u.calling()) {
            u.c.core.end_call();
            u.c.core.end_room();
            u.c.pump();
        }
        // Dropping it takes the keys and decoded pictures out of memory.
        if self.u.take().is_some() {
            platform::clear_notifications(); // they may name who wrote
        }
        self.start = Start::default();
        if let Some((text, _)) = self.copied.take() {
            platform::clear_if_still(&text);
        }
    }
}

impl eframe::App for App {
    /// Runs even while the window is hidden or minimized: network, auto-lock and clipboard.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let unread = self.u.as_ref().map_or(0, |u| u.c.core.chats.values().filter(|c| !c.muted).map(|c| c.unread).sum());
        self.background(ctx, unread);
        self.listen_while_locked();
        while let Ok(done) = self.hello_rx.try_recv() {
            self.hello_busy = false;
            self.last_input = Instant::now();
            match done {
                Hello::Key(Ok(key)) if self.u.is_none() => match Client::unlock_with_key(self.path.clone(), key, Self::notify(ctx)) {
                    Ok(c) => self.u = Some(chat::Unlocked::new(c)),
                    Err(e) => {
                        platform::forget(&self.path);
                        self.start.err = engine_text(&e);
                    }
                },
                Hello::Key(Err(e)) => self.start.err = engine_text(&e),
                Hello::Key(Ok(_)) => {}
                Hello::Enabled(r) => {
                    if let (Err(e), Some(u)) = (r, &mut self.u) {
                        u.toast(engine_text(&e));
                    }
                }
            }
        }

        if let Some((text, at)) = &self.copied {
            let left = Duration::from_secs(self.prefs.clipboard_secs).saturating_sub(at.elapsed());
            if left.is_zero() {
                platform::clear_if_still(text);
                self.copied = None;
            } else {
                ctx.request_repaint_after(left);
            }
        }

        let (active, minimized) = ctx.input(|i| (i.viewport().focused != Some(false) && !i.events.is_empty(), i.viewport().minimized == Some(true)));
        // Checked before counting this frame's input, so the click that wakes a stale window doesn't renew it.
        let idle = self.prefs.lock_minutes > 0 && self.last_input.elapsed() >= Duration::from_secs(self.prefs.lock_minutes * 60);
        if active {
            self.last_input = Instant::now();
        }
        self.open_by_itself(ctx);
        let lock_off = platform::lock_off(&self.path);
        let Some(u) = &mut self.u else { return };
        let minimized = (minimized || self.away) && self.prefs.lock_minutes == 0;
        // A Hello prompt is its own window; don't lock under it.
        if !lock_off && !self.hello_busy && !u.calling() && (idle || minimized || (self.prefs.lock_with_windows && platform::session_locked())) {
            self.lock();
            return;
        }
        if !u.c.pump() {
            let left = u.c.leaving.is_some();
            platform::forget(&self.path);
            self.lock();
            self.prefs.wake = None;
            self.save_prefs();
            self.start.err = tr(if left { "You signed out. Everything on this device has been erased." } else { "This device was removed from the account. Its data has been erased." }).into();
            return;
        }
        u.tend_backup();
        u.update.tick(ctx, u.c.core.v2.proxy.as_deref());
        if let Some(setup) = u.update.ready.take() {
            match update::install(&setup, &self.path) {
                Ok(()) => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => u.toast(engine_text(&e)),
            }
        }
        let focused = !self.away && ctx.input(|i| i.viewport().focused == Some(true));
        u.tend_share(ctx);
        // The others in the call would read along.
        let notices = if u.sharing() && self.prefs.notify != Notices::Off { Notices::Hidden } else { self.prefs.notify };
        if let Some(who) = u.tend_call(ctx).or(u.tend_room(ctx)) {
            if !focused && notices != Notices::Off {
                let name = if notices == Notices::Hidden { "Ghosting".into() } else { chat::title(&u.c.core, &who) };
                let call = self.call.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Critical));
                let _ = platform::notify(&name, tr("Incoming call"), None, move || call(tray::Call::Show(None)));
            }
        }
        for id in std::mem::take(&mut u.c.core.incoming) {

            if focused && u.is_open(&id) {
                continue;
            }
            if !u.c.core.chats.contains_key(&id) {
                continue;
            }
            let (who, new) = (chat::title(&u.c.core, &id), tr("New message").to_string());
            let (title, body) = match notices {
                Notices::Off => continue,
                Notices::Hidden => ("Ghosting".into(), new),
                Notices::Name => (who, new),
                Notices::Message => (who, chat::notice(&u.c.core, &id).unwrap_or(new)),
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
            // Someone I haven't accepted doesn't get to put a picture on the screen either.
            let core = &u.c.core;
            let named = matches!(notices, Notices::Name | Notices::Message);
            let face = named.then(|| media::toast_face(&title, theme::face_color(&title), core.photo(&id).filter(|_| core.chats[&id].accepted).as_deref())).flatten();
            let call = self.call.clone();
            if let Err(e) = platform::notify(&title, &body, face, move || call(tray::Call::Show(Some(id.clone())))) {
                u.toast(format!("{}{e}", tr("Couldn't show a notification: ")));
            }
        }
        for (title, body) in u.ticket_news() {
            if notices == Notices::Off || focused && u.settings_open {
                continue;
            }
            let (call, shown) = (self.call.clone(), notices == Notices::Message);
            let _ = platform::notify(&title, if shown { &body } else { tr("New message") }, None, move || call(tray::Call::Show(None)));
        }
        let title = if unread == 0 { "Ghosting".to_string() } else { format!("({unread}) Ghosting") };
        if ctx.input(|i| i.viewport().title.as_deref() != Some(title.as_str())) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
        if let Some(n) = u.c.core.take_notice() {
            u.toast(engine_text(&n));
        }
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let dark = ui.visuals().dark_mode;
        if self.tinted != Some(dark) {
            let p = theme::of(ui);
            let c = |c: egui::Color32| [c.r(), c.g(), c.b()];
            platform::tint_title_bar(frame, c(p.mid), c(p.text), dark);
            self.tinted = Some(dark);
        }
        if self.u.is_none() {
            theme::forget_dialogs(ui.ctx());
            self.start_screen(ui);
            return;
        }
        let before = self.prefs.clone();
        let hello = settings::HelloState { ready: self.hello_ready, on: self.hello_enabled(), busy: self.hello_busy, lock_off: platform::lock_off(&self.path) };
        let Some(u) = &mut self.u else { return };
        let out = u.ui(ui, &mut self.prefs, hello);
        if let Some(text) = u.copy.take() {
            platform::copy(&text);
            u.toast(tr(if text.starts_with("ghosting-link:") { "Code copied" } else if text.starts_with("ghosting-join:") { "Link copied" } else { "ID copied" }).into());
            self.copied = Some((text, Instant::now()));
        }
        match u.set_lock.take() {
            Some(Some(key)) => {
                if let Err(e) = platform::turn_lock_off(&self.path, key) {
                    u.toast(e);
                }
            }
            Some(None) => platform::turn_lock_on(&self.path),
            None => {}
        }
        if let Some(on) = out.set_hello {
            if on {
                let key = u.c.data_key();
                self.hello(ui.ctx(), move |p| Hello::Enabled(platform::enable(p, key)));
            } else {
                platform::forget_hello(&self.path);
            }
        }
        if self.prefs != before {
            self.prefs.apply(ui.ctx());
            self.save_prefs();
        }
        if out.lock && !hello.lock_off {
            self.lock();
        }
    }
}

impl App {
    fn start_screen(&mut self, ui: &mut egui::Ui) {
        // One that is still being made isn't there yet.
        let exists = self.start.coming.is_none() && self.path.exists();
        let hello = exists && self.hello_enabled();
        if hello && !self.hello_asked && ui.input(|i| i.viewport().focused == Some(true)) {
            self.hello_asked = true;
            self.hello(ui.ctx(), |p| Hello::Key(platform::unlock(p)));
        }
        let p = theme::of(ui);
        egui::CentralPanel::default().frame(Frame::new().fill(p.mid)).show(ui, |ui| {
            theme::wallpaper(ui.painter(), ui.max_rect(), ui.visuals().dark_mode, &theme::Look { photo: false, ..self.prefs.look }, None, 1.0);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.add_space(12.0);
                let before = self.prefs.lang.clone();
                let list = egui::ComboBox::from_id_salt("lang").selected_text(format!("{}  {}", icon::GLOBE, i18n::lang_name(&self.prefs.lang))).show_ui(ui, |ui| {
                    for l in i18n::LANGS {
                        ui.selectable_value(&mut self.prefs.lang, l.to_string(), i18n::lang_name(l));
                    }
                });
                list.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, tr("Language")));
                if before != self.prefs.lang {
                    self.prefs.apply(ui.ctx());
                    let _ = std::fs::write(self.path.with_extension("prefs"), self.prefs.text());
                }
            });
            let width = 340.0;
            let height = ui.available_height();
            egui::ScrollArea::vertical().show(ui, |ui| ui.vertical_centered(|ui| {
                ui.add_space((height - 540.0).max(0.0) * 0.4);
                let shadow = egui::Shadow { offset: [0, 10], blur: 44, spread: 0, color: egui::Color32::from_black_alpha(if ui.visuals().dark_mode { 90 } else { 24 }) };
                let t = theme::appear(ui.ctx(), egui::Id::unique("start"), 0.35);
                ui.multiply_opacity(t);
                ui.add_space((1.0 - t) * 24.0);
                Frame::new().fill(p.bg).corner_radius(28).inner_margin(Margin::same(32)).shadow(shadow).show(ui, |ui| {
                    ui.set_width(width);
                    ui.vertical_centered(|ui| {
                        chat::ghost(ui, &mut self.pictures, "logo", if self.start.words || self.start.backup.is_some() { 56.0 } else { 120.0 });
                        ui.label(theme::strong("Ghosting", 28.0));
                        ui.label(RichText::new(tr("End-to-end encrypted chat\nNo phone number, no email")).color(p.muted));
                        ui.add_space(16.0);
                        if exists && self.start.recover {
                            self.recovery_form(ui, width);
                            return;
                        }
                        if !exists && (self.start.backup.is_some() || self.start.words) {
                            self.sign_in_form(ui, width);
                            return;
                        }
                        if !exists && !self.start.link {
                            theme::segmented(ui, &mut self.start.have, &[(false, tr("Create new account").into()), (true, tr("I have an account").into())]);
                            ui.add_space(6.0);
                        }
                        if !exists && self.start.have && !self.start.link {
                            theme::section(ui, None, None, |ui| {
                                let way = |ui: &mut egui::Ui, icon, title, sub| theme::nav_row(ui, icon, tr(title), "", false, false).on_hover_text(tr(sub)).clicked();
                                self.start.link = way(ui, icon::DEVICE_MOBILE, "With my other device", "It scans a code. Your chats come along.");
                                self.start.words = way(ui, icon::KEY, "With my 12 words", "If the other device is gone");
                                if way(ui, icon::FLOPPY_DISK, "From a backup file", "Also needs the 12 words") {
                                    self.pick_backup();
                                }
                            });
                            if !self.start.err.is_empty() {
                                ui.colored_label(p.error, &self.start.err);
                            }
                            return;
                        }
                        if !exists {
                            let help = tr("Choose a password. The app opens without it until you turn on the app lock in Settings.");
                            ui.label(RichText::new(help).small().color(p.muted));
                        }
                        ui.add_space(8.0);
                        let r = theme::field(ui, &mut self.start.pass, tr("Password"), true, width - 28.0);
                        if exists && !r.has_focus() && self.start.pass.is_empty() {
                            r.request_focus();
                        }
                        let enter = |r: &egui::Response, ui: &egui::Ui| r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        let mut submit = enter(&r, ui);
                        if !exists {
                            let r2 = theme::field(ui, &mut self.start.confirm, tr("Confirm password"), true, width - 28.0);
                            submit |= enter(&r2, ui);
                        }
                        ui.add_space(8.0);
                        let label = match (exists, self.start.link) {
                            (true, _) => tr("Unlock"),
                            (false, false) => tr("Create account"),
                            (false, true) => tr("Next"),
                        };
                        submit |= theme::primary_button(ui, label, width).clicked();
                        if hello {
                            let label = if self.hello_busy { tr("Waiting for Windows Hello…") } else { tr("Unlock with Windows Hello") };
                            let text = format!("{}  {label}", icon::FINGERPRINT);
                            if ui.add_enabled_ui(!self.hello_busy, |ui| theme::pill_button(ui, &text, false)).inner.clicked() {
                                self.hello(ui.ctx(), |p| Hello::Key(platform::unlock(p)));
                            }
                        }
                        if !self.start.err.is_empty() {
                            ui.colored_label(p.error, &self.start.err);
                        }
                        if submit {
                            self.try_start(ui.ctx(), exists);
                        }
                        let can_recover = exists && engine::store::has_recovery(&self.path);
                        if can_recover && ui.link(tr("Forgot password? Use recovery phrase")).clicked() {
                            self.start = Start { recover: true, ..Default::default() };
                        }
                        if !exists {
                            self.network_choice(ui, width);
                            if self.start.link && ui.link(tr("Back")).clicked() {
                                self.start = Start { have: true, ..Default::default() };
                            }
                        }
                        ui.add_space(12.0);
                        if !exists {
                            ui.label(RichText::new(tr("A forgotten password can't be recovered.")).small().color(p.muted));
                        }
                    });
                });
            }));
        });
    }

    fn recovery_form(&mut self, ui: &mut egui::Ui, width: f32) {
        let p = theme::of(ui);
        ui.label(RichText::new(tr("Type the 12 words in order, then choose a new password.")).small().color(p.muted));
        ui.add_space(8.0);
        let words = egui::TextEdit::multiline(&mut self.start.phrase).hint_text(tr("Recovery phrase"));
        ui.add(words.desired_width(width - 28.0).desired_rows(3).margin(Margin::symmetric(14, 9)));
        theme::field(ui, &mut self.start.pass, tr("New password (8+ characters)"), true, width - 28.0);
        let r = theme::field(ui, &mut self.start.confirm, tr("Confirm password"), true, width - 28.0);
        ui.add_space(8.0);
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if theme::primary_button(ui, tr("Reset password"), width).clicked() || enter {
            if self.start.pass != self.start.confirm {
                self.start.err = tr("Passwords don't match").into();
            } else {
                match Client::recover(self.path.clone(), &self.start.phrase, &self.start.pass, Self::notify(ui.ctx())) {
                    Ok(c) => {
                        platform::forget(&self.path); // the storage key changed
                        self.u = Some(chat::Unlocked::new(c));
                        self.last_input = Instant::now();
                        self.start = Start::default();
                        return;
                    }
                    Err(e) => self.start.err = engine_text(&e),
                }
            }
        }
        if theme::pill_button(ui, tr("Cancel"), false).clicked() {
            self.start = Start::default();
        }
        if !self.start.err.is_empty() {
            ui.colored_label(p.error, &self.start.err);
        }
    }

    /// The account comes to this computer: with the 12 words alone, or with a backup file and its words.
    fn sign_in_form(&mut self, ui: &mut egui::Ui, width: f32) {
        let p = theme::of(ui);
        if let Some(Ok(r)) = self.start.coming.as_ref().map(|c| c.try_recv()) {
            self.start.coming = None;
            match r {
                Ok(c) => {
                    self.open_without_asking(&c);
                    self.u = Some(chat::Unlocked::new(c));
                    self.last_input = Instant::now();
                    self.start = Start::default();
                    return;
                }
                Err(e) => self.start.err = engine_text(&e),
            }
        }
        let (title, help) = match &self.start.backup {
            Some((name, _)) => {
                ui.label(RichText::new(name).small().color(p.muted));
                ("Restore from a backup", "Type the 12 words that belong to the backup. Your old main device is locked out.")
            }
            None => ("Sign in", "Type your 12 words and choose a password for this device. It becomes your main device."),
        };
        ui.label(theme::strong(tr(title), 17.0));
        ui.label(RichText::new(tr(help)).small().color(p.muted));
        ui.add_space(8.0);
        let busy = self.start.coming.is_some();
        ui.add_enabled_ui(!busy, |ui| {
            let words = egui::TextEdit::multiline(&mut self.start.phrase).hint_text(tr("Recovery phrase"));
            ui.add(words.desired_width(width - 28.0).desired_rows(3).margin(Margin::symmetric(14, 9)));
            if self.start.more {
                theme::field(ui, &mut self.start.extra, tr("Extra password"), true, width - 28.0);
            } else if ui.link(tr("I set an extra password")).clicked() {
                self.start.more = true;
            }
            theme::field(ui, &mut self.start.pass, tr("New password (8+ characters)"), true, width - 28.0);
            theme::field(ui, &mut self.start.confirm, tr("Confirm password"), true, width - 28.0);
            if self.start.backup.is_none() {
                self.network_choice(ui, width);
            }
        });
        ui.add_space(8.0);
        if busy {
            ui.spinner();
        } else if theme::primary_button(ui, tr(if self.start.backup.is_some() { "Restore" } else { "Sign in" }), width).clicked() {
            self.start.err.clear();
            if self.start.pass != self.start.confirm {
                self.start.err = tr("Passwords don't match").into();
            } else {
                platform::forget(&self.path);
                let (tx, rx) = std::sync::mpsc::channel();
                self.start.coming = Some(rx);
                let (path, notify, ctx, proxy) = (self.path.clone(), Self::notify(ui.ctx()), ui.ctx().clone(), self.start.proxy());
                let (phrase, extra, pass, backup) = (self.start.phrase.clone(), self.start.extra.clone(), self.start.pass.clone(), self.start.backup.clone());
                // The network, and Argon2id twice.
                std::thread::spawn(move || {
                    let _ = tx.send(match backup {
                        Some((_, data)) => Client::restore(path, &data, &phrase, &extra, &pass, device_name(), notify),
                        None => Client::sign_in(path, SERVER.into(), proxy, &phrase, &extra, &pass, device_name(), notify),
                    });
                    ctx.request_repaint();
                });
            }
        }
        if !busy && theme::pill_button(ui, tr("Back"), false).clicked() {
            self.start = Start { have: true, ..Default::default() };
        }
        if !self.start.err.is_empty() {
            ui.colored_label(p.error, &self.start.err);
        }
    }

    fn network_choice(&mut self, ui: &mut egui::Ui, width: f32) {
        ui.add_space(6.0);
        if !self.start.network {
            if ui.link(tr("Tor or proxy")).clicked() {
                self.start.network = true;
            }
            return;
        }
        ui.horizontal(|ui| {
            theme::switch(ui, &mut self.start.tor, tr("Use Tor"));
            ui.label(tr("Use Tor"));
        });
        if !self.start.tor {
            ui.add_space(6.0);
            theme::field(ui, &mut self.start.proxy, tr("SOCKS5 proxy"), false, width - 28.0);
        }
    }

    fn pick_backup(&mut self) {
        let Some(f) = rfd::FileDialog::new().pick_file() else { return };
        // A backup without attachments never gets near this.
        let small = std::fs::metadata(&f).is_ok_and(|m| m.len() < 512 << 20);
        match std::fs::read(&f) {
            Ok(b) if small => {
                let name = f.file_name().map_or(String::new(), |n| n.to_string_lossy().into());
                self.start = Start { backup: Some((name, b)), ..Default::default() };
            }
            _ => self.start.err = tr("Couldn't read the file").into(),
        }
    }

    /// A profile that is new here opens by itself until the app lock is turned on. If that can't be set up, its password opens it.
    fn open_without_asking(&self, c: &Client) {
        let _ = platform::turn_lock_off(&self.path, c.data_key());
    }

    fn try_start(&mut self, ctx: &egui::Context, exists: bool) {
        if !exists && self.start.pass != self.start.confirm {
            self.start.err = tr("Passwords don't match").into();
            return;
        }
        let pass = std::mem::take(&mut self.start.pass);
        self.start.confirm.clear();
        let res = if exists {
            Client::unlock(self.path.clone(), &pass, Self::notify(ctx))
        } else {
            platform::forget(&self.path); // a key left by an older profile would not open this one
            Client::create_via(self.path.clone(), &pass, SERVER.into(), self.start.proxy(), device_name(), self.start.link, Self::notify(ctx))
        };
        match res {
            Ok(c) => {
                if c.wiped || !exists {
                    platform::forget(&self.path); // that key belonged to what was erased
                    self.prefs.wake = None;
                }
                if !exists {
                    self.open_without_asking(&c);
                }
                let mut u = chat::Unlocked::new(c);
                if !exists && !self.start.link {
                    u.show_words();
                }
                self.u = Some(u);
                self.last_input = Instant::now();
                self.start = Start::default();
            }
            Err(e) => self.start.err = engine_text(&e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GHOSTING_TRY: a new folder. Needs a relay on this computer.
    #[test]
    #[ignore]
    fn signing_out_leaves_the_account_and_no_files() {
        let dir = PathBuf::from(std::env::var("GHOSTING_TRY").unwrap());
        std::fs::create_dir(&dir).unwrap();
        let new = |name: &str, link| Client::create(dir.join(name), "only-for-trying-out", SERVER.into(), "PC".into(), link, Box::new(|| {})).unwrap();
        let (mut main, mut other) = (new("main.db", false), new("other.db", true));
        let mut until = |what: &str, done: &dyn Fn(&mut Client, &mut Client) -> bool| {
            for _ in 0..500 {
                let (a, b) = (main.pump(), other.pump());
                assert!(a, "the main device goes on");
                if done(&mut main, &mut other) && (b || what == "gone") {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("waited too long: {what}");
        };
        until("online", &|a, b| a.online && b.online);
        let code = std::cell::Cell::new(false);
        until("linked", &|a, b| {
            if !code.replace(true) {
                a.link_device(&b.core.link_code(), false).unwrap();
            }
            a.core.devices().len() == 2 && b.core.devices().len() == 2
        });
        let out = std::cell::Cell::new(false);
        until("gone", &|a, b| {
            if !out.replace(true) {
                b.sign_out();
            }
            a.core.devices().len() == 1 && !dir.join("other.db").exists()
        });
        assert!(dir.join("main.db").exists());
    }

    /// Not a check: makes a profile with friends and a group in the new folder GHOSTING_TRY, open without a password,
    /// for looking at the app with a relay on this computer.
    #[test]
    #[ignore]
    fn a_profile_to_try_things_on() {
        let dir = PathBuf::from(std::env::var("GHOSTING_TRY").unwrap());
        std::fs::create_dir(&dir).unwrap();
        let pass = "only-for-trying-out";
        let mut all: Vec<Client> = ["Me", "Anna", "Ben", "Chai", "Dao"].iter().map(|n| {
            let mut c = Client::create(dir.join(format!("{}.db", n.to_lowercase())), pass, SERVER.into(), "PC".into(), false, Box::new(|| {})).unwrap();
            c.core.set_profile(n, None).unwrap();
            c
        }).collect();
        let pump = |all: &mut Vec<Client>, done: &dyn Fn(&[Client]) -> bool| {
            for _ in 0..1000 {
                all.iter_mut().for_each(|c| {
                    c.pump();
                });
                if done(all) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("waited too long");
        };
        pump(&mut all, &|c| c.iter().all(|c| c.online));
        let ids: Vec<String> = all.iter().map(|c| c.core.me.clone().unwrap()).collect();
        std::fs::write(dir.join("ids.txt"), ids.join("\n")).unwrap();
        for i in 1..5 {
            all[0].core.add_contact(&ids[i], "").unwrap();
            all[0].core.send_text(&ids[i], "Hello!".into());
        }
        pump(&mut all, &|c| c[1..].iter().all(|c| c.core.chats.contains_key(&ids[0])));
        for c in &mut all[1..] {
            c.core.accept_chat(&ids[0]);
            c.core.send_text(&ids[0], "Hi, how are you?".into());
        }
        all[0].core.create_group("Weekend".into(), ids[1..].to_vec());
        pump(&mut all, &|c| c[0].core.chats.values().filter(|c| c.unread > 0).count() == 4 && c[1..].iter().all(|c| c.core.chats.len() > 1));
        for _ in 0..50 {
            pump(&mut all, &|_| true);
            std::thread::sleep(Duration::from_millis(20));
        }
        all[0].core.v2.remind = 1; // the reminder of a backup is there at once
        all[0].core.dirty = true;
        pump(&mut all, &|_| true);
        let keys: Vec<_> = all.iter().map(|c| c.open_key(pass).unwrap()).collect();
        drop(all);
        for (n, k) in ["me", "anna", "ben", "chai", "dao"].iter().zip(keys) {
            platform::turn_lock_off(&dir.join(format!("{n}.db")), k).unwrap();
        }
    }

    #[test]
    fn prefs_roundtrip_and_stay_protective_on_junk() {
        let p = Prefs { theme: egui::ThemePreference::Dark, lang: "th".into(), block_capture: false, lock_minutes: 15, lock_with_windows: false, clipboard_secs: 60, notify: Notices::Off, tray: true, wake: Some(("ab".repeat(32), "127.0.0.1:9050".into())), look: theme::Look { preset: 3, bubble: 40, ..Default::default() }, text_size: 18, corner: 8 };
        assert!(Prefs::parse(&p.text()) == p);
        let junk = Prefs::parse("lock_minutes=999999\nblock_capture=maybe\nlang=xx\nlook=?\ntext_size=900\n");
        assert!(junk == Prefs::default());
        assert!(Prefs::parse("notify=name").notify == Notices::Name, "a choice made earlier stays");
    }
}
