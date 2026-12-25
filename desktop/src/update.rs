//! New versions: asked for when a profile opens and now and then after that, fetched and checked by the engine,
//! put in place by our own installer.

use crate::i18n::{engine_text, tr, trf};
use crate::theme::{self, strong, tile};
use eframe::egui::{self, Frame, Margin, RichText};
use egui_phosphor::regular as icon;
use engine::update::Entry;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(12 * 3600);
const VERSION: &str = env!("CARGO_PKG_VERSION");
const SITE: &str = "https://ghostrelay.link/";

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking,
    Latest,
    Found(String, Entry),
    /// How much is here, of what.
    Loading(u64, String, Entry),
    Failed(String),
}

enum News {
    Checked(Result<Option<(String, Entry)>, String>),
    At(u64),
    Fetched(Result<PathBuf, String>),
}

pub struct Updates {
    state: State,
    news: (Sender<News>, Receiver<News>),
    last: Option<Instant>,
    /// Somebody pressed the button, so say it too when it doesn't work.
    asked: bool,
    /// The bar above the chats was closed.
    hidden: bool,
    /// The program let go of us: the download needn't go on.
    gone: Arc<AtomicBool>,
    /// The checked installer, for the app to start.
    pub ready: Option<PathBuf>,
}

impl Default for Updates {
    fn default() -> Self {
        Updates { state: State::Idle, news: channel(), last: None, asked: false, hidden: false, gone: Default::default(), ready: None }
    }
}

impl Drop for Updates {
    fn drop(&mut self) {
        self.gone.store(true, Ordering::Relaxed);
    }
}

fn folder() -> PathBuf {
    std::env::temp_dir().join("ghosting-update")
}

/// Whether this copy was put here by the installer, which can then replace it.
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|e| e.with_file_name("unins000.exe").exists())
}

impl Updates {
    pub fn check(&mut self, ctx: &egui::Context, proxy: Option<String>, asked: bool) {
        if matches!(self.state, State::Checking | State::Loading(..)) {
            return;
        }
        (self.state, self.last, self.asked) = (State::Checking, Some(Instant::now()), asked);
        let (tx, ctx) = (self.news.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = std::fs::remove_dir_all(folder()); // left by the last update
            let _ = tx.send(News::Checked(engine::update::check(crate::SERVER, proxy.as_deref(), "windows", VERSION)));
            ctx.request_repaint();
        });
    }

    /// Every frame.
    pub fn tick(&mut self, ctx: &egui::Context, proxy: Option<&str>) {
        if self.last.is_none_or(|t| t.elapsed() > EVERY) {
            self.check(ctx, proxy.map(String::from), false);
        }
        while let Ok(n) = self.news.1.try_recv() {
            self.state = match (n, std::mem::take(&mut self.state)) {
                (News::Checked(Ok(Some((v, f)))), _) => State::Found(v, f),
                (News::Checked(Ok(None)), _) => State::Latest,
                (News::Checked(Err(e)), _) => if self.asked { State::Failed(e) } else { State::Idle },
                (News::At(n), State::Loading(_, v, f)) => State::Loading(n, v, f),
                (News::Fetched(Ok(p)), State::Loading(_, v, f)) => {
                    self.ready = Some(p);
                    State::Found(v, f)
                }
                (News::Fetched(Err(e)), _) => State::Failed(e),
                (_, s) => s,
            };
        }
    }

    fn fetch(&mut self, ctx: &egui::Context, proxy: Option<String>) {
        let State::Found(v, f) = std::mem::take(&mut self.state) else { return };
        if !installed() {
            ctx.open_url(egui::OpenUrl::new_tab(SITE));
            self.state = State::Found(v, f);
            return;
        }
        self.state = State::Loading(0, v, f.clone());
        let (tx, ctx, gone) = (self.news.0.clone(), ctx.clone(), self.gone.clone());
        std::thread::spawn(move || {
            // A new folder with an unguessable name: an installer loads libraries it finds beside it.
            let dir = folder().join(engine::store::random::<16>().iter().map(|b| format!("{b:02x}")).collect::<String>());
            let to = dir.join(&f.name);
            let mut told = Instant::now();
            let progress = |n| {
                if told.elapsed() > Duration::from_millis(80) {
                    told = Instant::now();
                    let _ = tx.send(News::At(n));
                    ctx.request_repaint();
                }
                !gone.load(Ordering::Relaxed)
            };
            let r = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|()| engine::update::fetch(crate::SERVER, proxy.as_deref(), &f, &to, progress));
            let _ = tx.send(News::Fetched(r.map(|()| to)));
            ctx.request_repaint();
        });
    }

    /// Above the chats, when there is something new.
    pub fn bar(&mut self, ui: &mut egui::Ui, proxy: Option<String>) {
        let (text, loading) = match &self.state {
            State::Found(v, _) if !self.hidden => (trf("Version %s", &[v]), None),
            State::Loading(n, _, f) => (tr("Downloading…").to_string(), Some(*n as f32 / f.size.max(1) as f32)),
            _ => return,
        };
        let p = theme::of(ui);
        Frame::new().fill(p.high).corner_radius(16).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(36.0);
                ui.label(RichText::new(icon::ARROW_CIRCLE_DOWN).size(22.0).color(p.primary));
                if let Some(part) = loading {
                    ui.vertical(|ui| {
                        ui.label(strong(&text, 14.0));
                        ui.add(egui::ProgressBar::new(part).desired_height(5.0).fill(p.primary));
                    });
                    return;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::icon_button(ui, icon::X, tr("Close")).clicked() {
                        self.hidden = true;
                    }
                    if theme::pill_button(ui, tr("Update"), false).clicked() {
                        self.fetch(ui.ctx(), proxy);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(strong(&text, 14.0)).truncate()));
                });
            });
        });
        ui.add_space(6.0);
    }

    /// The line in the settings: looks for a new version, or gets the one that was found.
    pub fn row(&mut self, ui: &mut egui::Ui, proxy: Option<String>) {
        let value = match &self.state {
            State::Idle => VERSION.to_string(),
            State::Checking => tr("Checking…").into(),
            State::Latest => tr("Up to date").into(),
            State::Found(v, _) => v.clone(),
            State::Loading(n, _, f) => format!("{}%", n * 100 / f.size.max(1)),
            State::Failed(_) => tr("Try again").into(),
        };
        let found = matches!(self.state, State::Found(..));
        if theme::nav_row(ui, (icon::ARROW_CIRCLE_DOWN, tile::GREEN), tr(if found { "Update" } else { "Check for updates" }), &value, false, false).clicked() {
            if found {
                self.fetch(ui.ctx(), proxy);
            } else {
                self.check(ui.ctx(), proxy, true);
            }
        }
        if let State::Failed(e) = &self.state {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new(engine_text(e)).small().color(theme::of(ui).error));
            });
        }
    }
}

/// Starts the installer; the program must end right after, so its file can be replaced. It opens this profile again.
pub fn install(setup: &std::path::Path, profile: &std::path::Path) -> Result<(), String> {
    let mut c = std::process::Command::new(setup);
    c.arg("/SILENT").arg("/NORESTART").arg(format!("/PROFILE={}", profile.display()));
    c.spawn().map(|_| ()).map_err(|_| "Couldn't start the update".into())
}
