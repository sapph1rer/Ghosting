//! Report a problem and read the answer, all in Settings; and the inbox of the support desk, for whoever has its key.

use crate::chat::{list_time, Unlocked};
use crate::i18n::{engine_text, tr, trf};
use crate::theme::{self, strong};
use eframe::egui::{self, Frame, Margin, RichText};
use egui_phosphor::regular as icon;
use engine::client::{digits, Case, Order};
use proto::desk::{KINDS, MAX_NOTE, MAX_PICTURES};

/// For those who would rather write from outside of the app.
const SUPPORT: &str = "orion_you34@proton.me";

/// Shows the way to the inbox in an account that hasn't got its key yet: `ghosting --desk`.
pub const DESK: &str = "--desk";
static FOUNDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn founding(on: bool) {
    FOUNDING.store(on, std::sync::atomic::Ordering::Relaxed);
}

#[derive(Default)]
pub struct TicketForm {
    kind: usize,
    text: String,
    without_info: bool,
    pictures: Vec<(egui::TextureHandle, Vec<u8>)>,
    /// The report being read.
    pub open: Option<String>,
    /// The inbox shows the closed ones.
    closed: bool,
    sure: bool,
    /// Not to show the announcement again.
    hush: bool,
    /// Pictures of the ticket the desk is reading, by their place in it.
    shown: std::collections::HashMap<usize, egui::TextureHandle>,
}

fn kind_name(k: &str) -> &'static str {
    tr(match k {
        "bug" => "Something is broken",
        "idea" => "Idea",
        "security" => "Security",
        _ => "Other",
    })
}

/// One note of the conversation: who, when and what.
fn note(ui: &mut egui::Ui, who: &str, ts: u64, text: &str, desk: bool, more: impl FnOnce(&mut egui::Ui)) {
    let p = theme::of(ui);
    ui.add_space(8.0);
    Frame::new().fill(if desk { theme::mix(p.card, p.primary, 0.12) } else { p.card }).corner_radius(18).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(strong(who, 13.5));
            ui.label(RichText::new(list_time(ts)).small().color(p.muted));
        });
        if !text.is_empty() {
            ui.add(egui::Label::new(text).wrap().selectable(true));
        }
        more(ui);
    });
}

fn span(from: u64, until: u64) -> String {
    let at = |t| crate::chat::local(t).format("%d/%m/%Y %H:%M").to_string();
    format!("{} – {}", at(from), at(until))
}

fn back(ui: &mut egui::Ui, title: &str) -> bool {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let gone = theme::icon_button(ui, icon::ARROW_LEFT, tr("Back")).clicked();
        ui.add(egui::Label::new(strong(title, 16.0)).truncate());
        gone
    })
    .inner
}

impl Unlocked {
    pub fn desk_row(&self) -> bool {
        self.c.is_desk() || FOUNDING.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// What stands beside the inbox in the list of settings.
    pub fn desk_waiting(&self) -> String {
        match self.c.tickets.cases.iter().filter(|c| !c.closed && !c.answered).count() {
            0 => String::new(),
            n => n.to_string(),
        }
    }

    fn app_info(&self) -> String {
        self.c.report(&format!("Ghosting {}, {}", env!("CARGO_PKG_VERSION"), crate::platform::system()))
    }

    /// What is written, with pictures beside it. True when it should be sent.
    fn ticket_editor(&mut self, ui: &mut egui::Ui, hint: &str, rows: usize, pictures: bool) -> bool {
        theme::inset(ui, |ui| {
            let f = &mut self.form.tickets;
            ui.add(egui::TextEdit::multiline(&mut f.text).hint_text(hint).char_limit(MAX_NOTE).desired_rows(rows).desired_width(f32::INFINITY).margin(Margin::symmetric(14, 10)));
            let mut gone = None;
            if !f.pictures.is_empty() {
                ui.horizontal(|ui| {
                    for (i, (t, _)) in f.pictures.iter().enumerate() {
                        let size = t.resolution_vec2() * (72.0 / t.resolution_vec2().y);
                        let b = egui::Button::image((t.id(), size)).corner_radius(10);
                        if ui.add(b).on_hover_text(tr("Remove")).clicked() {
                            gone = Some(i);
                        }
                    }
                });
            }
            gone.map(|i| f.pictures.remove(i));
            ui.horizontal(|ui| {
                if pictures && self.form.tickets.pictures.len() < MAX_PICTURES && theme::pill_button(ui, tr("Add a picture"), false).clicked() {
                    self.add_ticket_picture(ui.ctx());
                }
                let w = ui.available_width();
                theme::primary_button(ui, tr("Send"), w).clicked()
            })
            .inner
        })
    }

    fn add_ticket_picture(&mut self, ctx: &egui::Context) {
        let Some(f) = rfd::FileDialog::new().add_filter(tr("Picture"), &crate::media::PICTURES).pick_file() else { return };
        let small = std::fs::read(f).ok().and_then(|b| crate::media::for_report(&b));
        match small.and_then(|b| Some((crate::media::texture(ctx, "report".into(), &crate::media::open(&b)?), b))) {
            Some(p) => self.form.tickets.pictures.push(p),
            None => self.toast(tr("Couldn't read the file").into()),
        }
    }

    fn send_ticket(&mut self, to: Option<&str>) {
        let f = &self.form.tickets;
        let info = if to.is_some() || f.without_info { String::new() } else { self.app_info() };
        let (kind, text) = (KINDS[f.kind], f.text.clone());
        let pictures: Vec<_> = f.pictures.iter().map(|(_, b)| b.clone()).collect();
        match self.c.send_report(to, kind, &text, &info, &pictures) {
            Ok(id) => {
                self.form.tickets = TicketForm { open: Some(id), ..Default::default() };
                self.toast(tr("Thank you! The answer will appear here.").into());
            }
            Err(e) => self.toast(engine_text(&e)),
        }
    }

    pub fn report_page(&mut self, ui: &mut egui::Ui) {
        self.c.look_reports();
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        let open = self.form.tickets.open.clone().and_then(|id| self.c.core.v2.tickets.iter().find(|r| r.id == id).cloned());
        if let Some(r) = open {
            return self.report_thread(ui, r);
        }
        theme::section(ui, None, Some(tr("Encrypted on this device. Only the Ghosting team can read it, and it doesn't say who you are.")), |ui| {
            theme::inset(ui, |ui| {
                let kinds: Vec<_> = KINDS.iter().enumerate().map(|(i, k)| (i, kind_name(k).to_string())).collect();
                theme::segmented(ui, &mut self.form.tickets.kind, &kinds);
            });
            let mut with = !self.form.tickets.without_info;
            let send = self.ticket_editor(ui, tr("What happened, and what did you do before it?"), 7, true);
            theme::row(ui, icon::INFO, tr("Send details about the app"), tr("They help to find the cause"), 56.0, |ui| {
                theme::switch(ui, &mut with, tr("Send details about the app"));
            });
            self.form.tickets.without_info = !with;
            if with {
                let info = self.app_info();
                theme::inset(ui, |ui| ui.add(egui::Label::new(RichText::new(info).small().color(theme::of(ui).muted)).wrap()));
            }
            if send {
                self.send_ticket(None);
            }
        });
        if !self.c.core.v2.tickets.is_empty() {
            theme::section(ui, Some(tr("My reports")), None, |ui| {
                let mut open = None;
                for r in &self.c.core.v2.tickets {
                    let (glyph, state) = match r {
                        r if r.unread => (icon::CHAT_CIRCLE_DOTS, "New answer"),
                        r if r.waiting() => (icon::CLOCK, "Sending…"),
                        r if r.closed => (icon::CHECK_CIRCLE, "Closed"),
                        _ => (icon::CHAT_CIRCLE, "Open now"),
                    };
                    if theme::nav_row(ui, glyph, r.title(), tr(state), false, false).clicked() {
                        open = Some(r.id.clone());
                    }
                }
                if open.is_some() {
                    self.form.tickets = TicketForm { open, ..Default::default() };
                }
            });
        }
        ui.add_space(12.0);
        ui.vertical_centered(|ui| ui.add(egui::Label::new(RichText::new(format!("{} {SUPPORT}", tr("Or by e-mail:"))).small().color(theme::of(ui).muted)).selectable(true)));
    }

    fn report_thread(&mut self, ui: &mut egui::Ui, r: engine::client::Report) {
        self.c.read_report(&r.id);
        if back(ui, kind_name(&r.kind)) {
            self.form.tickets = Default::default();
            return;
        }
        for l in &r.lines {
            note(ui, if l.desk { "Ghosting" } else { tr("You") }, l.ts, &l.text, l.desk, |ui| {
                if l.pictures > 0 {
                    ui.label(RichText::new(format!("{} {}", icon::IMAGE, l.pictures)).small().color(theme::of(ui).muted));
                }
            });
        }
        let state = if r.waiting() { "Sent as soon as you are connected." } else if r.closed { "This one is closed. Writing again opens it again." } else { "The answer will appear here." };
        theme::section(ui, None, Some(tr(state)), |ui| {
            if self.ticket_editor(ui, tr("Add something"), 3, true) {
                self.send_ticket(Some(&r.id));
            }
        });
        ui.add_space(12.0);
        if theme::pill_button(ui, tr(if self.form.tickets.sure { "Really delete?" } else { "Delete from this device" }), true).clicked() {
            if self.form.tickets.sure {
                self.c.forget_report(&r.id);
                self.form.tickets = Default::default();
            } else {
                self.form.tickets.sure = true;
            }
        }
    }

    // ---------- the desk ----------

    pub fn desk_page(&mut self, ui: &mut egui::Ui) {
        if !self.c.is_desk() {
            theme::section(ui, None, Some(tr("Only for whoever runs Ghosting. Its public half has to be built into the apps and the relay.")), |ui| {
                theme::inset(ui, |ui| {
                    if theme::primary_button(ui, tr("Create the support inbox"), ui.available_width()).clicked() {
                        let to = crate::tray::PROFILE.get().cloned().unwrap_or_default().with_extension("desk.json");
                        let done = self.c.found_desk().ok_or_else(String::new).and_then(|p| std::fs::write(&to, p).map_err(|e| e.to_string()));
                        self.toast(done.map_or_else(|e| e, |()| to.display().to_string()));
                    }
                })
            });
            return;
        }
        self.c.look_desk();
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        if let Some(c) = self.c.tickets.case.clone() {
            return self.case_page(ui, c);
        }
        theme::section(ui, None, None, |ui| {
            theme::inset(ui, |ui| theme::segmented(ui, &mut self.form.tickets.closed, &[(false, tr("Open now").into()), (true, tr("Closed").into())]));
            let mut open = None;
            let (closed, mut any) = (self.form.tickets.closed, false);
            for c in self.c.tickets.cases.iter().filter(|c| c.closed == closed) {
                any = true;
                let Case { kind, text, answered, .. } = c;
                let glyph = match kind.as_str() {
                    "bug" => icon::BUG,
                    "idea" => icon::LIGHTBULB,
                    "security" => icon::SHIELD_WARNING,
                    _ => icon::CHAT_CIRCLE,
                };
                let when = if c.web { format!("{} · {}", tr("Website"), list_time(c.ts)) } else { list_time(c.ts) };
                let row = theme::nav_row(ui, glyph, text.lines().next().unwrap_or_default(), &when, false, false);
                if !answered && !closed {
                    ui.painter().circle_filled(row.rect.left_center() + egui::vec2(37.0, -9.0), 4.0, theme::of(ui).error);
                }
                if row.clicked() {
                    open = Some(c.id.clone());
                }
            }
            if !any {
                theme::inset(ui, |ui| ui.vertical_centered(|ui| ui.label(RichText::new(tr("Nothing here")).color(theme::of(ui).muted))));
            }
            if open.is_some() {
                self.form.tickets = TicketForm { closed, ..Default::default() };
                self.c.open_case(open.as_deref());
            }
        });
    }

    fn case_page(&mut self, ui: &mut egui::Ui, c: engine::client::OpenCase) {
        let head = self.c.tickets.cases.iter().find(|h| h.id == c.id).cloned();
        if back(ui, head.as_ref().map_or("", |h| kind_name(&h.kind))) {
            self.form.tickets = TicketForm { closed: self.form.tickets.closed, ..Default::default() };
            self.c.open_case(None);
            return;
        }
        if !c.loaded {
            ui.vertical_centered(|ui| ui.spinner());
            return;
        }
        for (i, n) in c.notes.iter().enumerate() {
            let shown = &mut self.form.tickets.shown;
            note(ui, tr(if n.desk { "You" } else { "The other side" }), n.ts, &n.text, n.desk, |ui| {
                if !n.info.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&n.info).small().color(theme::of(ui).muted)).wrap().selectable(true));
                }
                let Some(b) = &n.picture else { return };
                if !shown.contains_key(&i) {
                    // Nothing to see in what isn't a picture.
                    if let Some(p) = crate::media::open(b) {
                        shown.insert(i, crate::media::texture(ui.ctx(), format!("case{i}"), &p));
                    }
                }
                if let Some(t) = shown.get(&i) {
                    let s = t.resolution_vec2();
                    ui.image((t.id(), s * (ui.available_width() / s.x).min(560.0 / s.y).min(1.0)));
                }
            });
        }
        theme::section(ui, None, None, |ui| {
            if self.ticket_editor(ui, tr("Write an answer"), 4, false) {
                let text = self.form.tickets.text.clone();
                match self.c.answer_case(&text) {
                    Ok(()) => self.form.tickets.text.clear(),
                    Err(e) => self.toast(engine_text(&e)),
                }
            }
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let closed = head.is_some_and(|h| h.closed);
            if theme::pill_button(ui, tr(if closed { "Open again" } else { "Close this report" }), false).clicked() {
                self.c.close_case(&c.id, !closed);
            }
            if theme::pill_button(ui, tr(if self.form.tickets.sure { "Really delete?" } else { "Delete" }), true).clicked() {
                if self.form.tickets.sure {
                    self.c.delete_case(&c.id);
                }
                self.form.tickets.sure = !self.form.tickets.sure;
            }
        });
    }

    // ---------- the owner's side of the dashboard ----------

    pub fn dash_waits(&self) -> bool {
        !self.c.tickets.logins.is_empty() || !self.c.tickets.orders.is_empty()
    }

    pub fn dash_page(&mut self, ui: &mut egui::Ui) {
        self.c.look_dash();
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        let muted = theme::of(ui).muted;
        for (id, browser) in self.c.tickets.logins.clone() {
            theme::section(ui, Some(tr("Let this browser in?")), Some(tr("Only if it shows the same number. If you aren't logging in right now, somebody else knows your password.")), |ui| {
                theme::inset(ui, |ui| {
                    let d = digits(&browser);
                    ui.vertical_centered(|ui| ui.label(strong(format!("{} {}", &d[..3], &d[3..]), 34.0)));
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Allow"), 150.0).clicked() {
                            self.c.let_in(&id);
                        }
                        if theme::pill_button(ui, tr("Don't allow"), true).clicked() {
                            self.c.keep_out(&id);
                        }
                    });
                });
            });
        }
        for o in self.c.tickets.orders.clone() {
            let (title, text) = match &o {
                Order::Grant(id) => ("Make this person a dev?", format!("{}\n{id}\n\n{}", self.c.core.name_of(id), tr("They can read and answer reports, and get the dev tag."))),
                Order::Revoke(id) => ("Take the dev role away?", format!("{}\n{id}\n\n{}", self.c.core.name_of(id), tr("They can't read new reports any more. What they have read already stays with them."))),
                Order::Announce(b) => ("Show this to everybody?", format!("{}\n\n{}\n\n{}", b.title, b.text, span(b.from, b.until))),
            };
            theme::section(ui, Some(tr(title)), None, |ui| {
                theme::inset(ui, |ui| {
                    ui.add(egui::Label::new(text).wrap());
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Confirm"), 150.0).clicked() {
                            self.c.confirm(&o);
                        }
                        if theme::pill_button(ui, tr("Cancel"), false).clicked() {
                            self.c.refuse(&o);
                        }
                    });
                });
            });
        }
        let live = self.c.dash_live();
        let hint = if live { "Leave Ghosting open while you use it. It opens the reports for your browser." } else { "Open ghostrelay.link/desk in a browser and log in. The login appears here." };
        theme::section(ui, None, Some(tr(hint)), |ui| {
            theme::inset(ui, |ui| {
                ui.label(RichText::new(tr(if live { "The dashboard is open in a browser" } else { "Nobody is logged in" })).color(muted));
                if live && theme::pill_button(ui, tr("Log it out"), true).clicked() {
                    self.c.end_dash();
                }
            });
        });
    }

    /// What the owner has to say to everybody, over whatever is open.
    pub fn announcement_ui(&mut self, ctx: &egui::Context) {
        let Some(b) = self.c.announcement().cloned() else { return };
        let r = theme::modal(ctx, "announcement", 420.0, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::MEGAPHONE).size(22.0));
                ui.label(RichText::new(tr("From the Ghosting team")).color(theme::of(ui).muted));
            });
            ui.add_space(6.0);
            ui.add(egui::Label::new(strong(&b.title, 20.0)).wrap());
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| ui.add(egui::Label::new(&b.text).wrap().selectable(true)));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                theme::switch(ui, &mut self.form.tickets.hush, tr("Don't show this again"));
                ui.label(tr("Don't show this again"));
            });
            ui.add_space(8.0);
            theme::primary_button(ui, tr("OK"), ui.available_width()).clicked()
        });
        if r.inner || r.should_close() {
            self.c.seen(&b.id, std::mem::take(&mut self.form.tickets.hush));
        }
    }

    /// Title and text of a notification, for each thing that is new.
    pub fn ticket_news(&mut self) -> Vec<(String, String)> {
        use engine::client::News;
        let news = self.c.take_news();
        let new = news.iter().filter(|n| matches!(n, News::Ticket(_))).count();
        let mut out: Vec<_> = news.iter().filter_map(|n| match n {
            News::Answer(_) => Some((tr("Report a problem").into(), tr("Your report has an answer").into())),
            // More than one at a time is only counted.
            News::Ticket(t) if new == 1 => Some((tr("Support inbox").into(), t.lines().next().unwrap_or_default().chars().take(120).collect())),
            News::Ticket(_) => None,
            News::Login => Some((tr("Dashboard").into(), tr("Somebody is logging in. Is it you?").into())),
            News::Order => Some((tr("Dashboard").into(), tr("Waiting for you").into())),
        }).collect();
        if new > 1 {
            out.push((tr("Support inbox").into(), trf("%d new reports", &[&new.to_string()])));
        }
        out
    }
}
