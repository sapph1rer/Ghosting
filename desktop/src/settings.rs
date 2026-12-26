//! Settings: the categories where the chat list was, and one short page beside them.

use crate::chat::{Dialog, Unlocked};
use crate::i18n::{self, engine_text, tr, trf};
use crate::theme::{self, strong, tile, Look};
use crate::{Prefs, AUTO_LOCK, CLIPBOARD};
use eframe::egui::{self, vec2, Align, Frame, Layout, Margin, RichText};
use egui_phosphor::regular as icon;
use engine::chat::short_id;

#[derive(Clone, Copy)]
pub struct HelloState {
    pub ready: bool,
    pub on: bool,
    pub busy: bool,
    pub lock_off: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Hash)]
pub enum Page {
    #[default]
    Profile,
    Devices,
    General,
    Notifications,
    Privacy,
    Backup,
    Appearance,
    Network,
    Shortcuts,
    Report,
}

/// Where reports of problems go.
const SUPPORT: &str = "orion_you34@proton.me";

#[derive(Default)]
pub struct SettingsForm {
    pub page: Page,
    pub proxy: String,
    pub name: String,
    pub link_code: String,
    pub report: String,
    pub err: String,
    /// Whether Windows starts the app, once asked.
    pub starts: Option<bool>,
}

pub struct Out {
    pub lock: bool,
    pub set_hello: Option<bool>,
}

fn on_off(on: bool) -> &'static str {
    tr(if on { "On" } else { "Off" })
}

/// The theme's own colour, a few ready ones, and a bar for all the rest. True when something was picked.
fn hues(ui: &mut egui::Ui, now: &mut i32, back: bool, chosen: bool) -> bool {
    use theme::{BLACK, GREY, OWN};
    let dark = ui.visuals().dark_mode;
    let mut picked = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        let special = [OWN, GREY, BLACK];
        for h in special.into_iter().take(if back { 3 } else { 2 }).chain((0..360).step_by(30)) {
            let label = match h {
                OWN => tr("From the theme").to_string(),
                GREY => tr(if back && !dark { "White" } else { "Grey" }).into(),
                BLACK => tr("Black").into(),
                _ => format!("{h}°"),
            };
            let color = if h == OWN { theme::of(ui).high } else if back { theme::back_of(h, dark) } else { theme::bubble_of(h, dark) };
            if theme::swatch(ui, &label, chosen && *now == h, color, if h == OWN { icon::SPARKLE } else { "" }) {
                *now = h;
                picked = true;
            }
        }
    });
    let id = egui::Id::unique(("hue", back));
    let mut hue = if (0..360).contains(now) { *now } else { ui.data(|d| d.get_temp(id)).unwrap_or(210) };
    // By night the backgrounds are all nearly black, so the bar shows their day colours.
    if theme::hue_bar(ui, &mut hue, tr("Any colour"), |h| if back { theme::back_of(h, false) } else { theme::bubble_of(h, dark) }).changed() {
        ui.data_mut(|d| d.insert_temp(id, hue));
        *now = hue;
        picked = true;
    }
    picked
}

impl Unlocked {
    pub fn settings_page(&mut self, ui: &mut egui::Ui, prefs: &mut Prefs, hello: HelloState, out: &mut Out) {
        let p = theme::of(ui);
        self.settings_nav(ui, prefs);
        let page = self.form.page;
        egui::CentralPanel::default().frame(Frame::new().fill(p.page)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(page).auto_shrink(false).show(ui, |ui| {
                let width = 560.0_f32.min(ui.available_width() - 48.0);
                ui.horizontal_top(|ui| {
                    ui.add_space((ui.available_width() - width) / 2.0);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        theme::enter(ui, egui::Id::unique(("settings", page)), 0.26, vec2(28.0, 0.0), |ui| {
                            ui.add_space(18.0);
                            ui.horizontal(|ui| {
                                ui.add_space(16.0);
                                ui.label(strong(self.page_title(page), 22.0));
                            });
                            self.page_body(ui, page, prefs, hello, out);
                            ui.add_space(32.0);
                        });
                    });
                });
            });
        });
    }

    fn page_title(&self, page: Page) -> &'static str {
        match page {
            Page::Profile => tr("Profile"),
            Page::Devices => tr("Linked devices"),
            Page::General => tr("General"),
            Page::Notifications => tr("Notifications"),
            Page::Privacy => tr("Privacy and security"),
            Page::Backup => tr("Backup and recovery"),
            Page::Appearance => tr("Appearance"),
            Page::Network => tr("Connection"),
            Page::Shortcuts => tr("Keyboard shortcuts"),
            Page::Report => tr("Report a problem"),
        }
    }

    fn settings_nav(&mut self, ui: &mut egui::Ui, prefs: &Prefs) {
        let p = theme::of(ui);
        let frame = Frame::new().fill(p.low).inner_margin(Margin::symmetric(10, 12));
        egui::Panel::left("settings_nav").exact_size(310.0).resizable(false).show_separator_line(false).frame(frame).show(ui, |ui| {
            self.call_card(ui);
            let (t, from) = (theme::appear(ui.ctx(), egui::Id::unique("settings_nav"), 0.24), theme::mark(ui));
            ui.multiply_opacity(t);
            let me = self.c.core.me.clone().unwrap_or_default();
            let top = ui.cursor().min;
            let corner = egui::Rect::from_min_size(egui::pos2(ui.max_rect().right() - 40.0, top.y), vec2(40.0, 40.0));
            let mut side = ui.new_child(egui::UiBuilder::new().max_rect(corner));
            if theme::icon_button(&mut side, icon::QR_CODE, tr("My QR code")).clicked() {
                self.dialog = Dialog::MyQr;
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(10.0);
                    if crate::chat::avatar(ui, &mut self.pictures, &self.c.core, &me, 84.0).clicked() {
                        self.form.page = Page::Profile;
                    }
                    let name = &self.c.core.profile().name;
                    ui.add(egui::Label::new(strong(if name.is_empty() { tr("Add your name") } else { name }, 19.0)).truncate());
                    ui.label(RichText::new(short_id(&me)).small().color(p.muted));
                });
                ui.add_space(12.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                let devices = self.c.core.devices().len().to_string();
                use egui::ThemePreference as T;
                let look = tr(match prefs.theme {
                    T::System => "System",
                    T::Light => "Light",
                    T::Dark => "Dark",
                });
                for (page, glyph, color, value) in [
                    (Page::Profile, icon::USER, tile::PINK, ""),
                    (Page::Devices, icon::DEVICES, tile::ORANGE, devices.as_str()),
                    (Page::General, icon::DESKTOP, tile::BLUE, ""),
                    (Page::Notifications, icon::BELL, tile::RED, on_off(prefs.notify != crate::Notices::Off)),
                    (Page::Privacy, icon::LOCK_SIMPLE, tile::GREEN, ""),
                    (Page::Backup, icon::KEY, tile::TEAL, ""),
                    (Page::Appearance, icon::PALETTE, tile::VIOLET, look),
                    (Page::Network, icon::HARD_DRIVES, tile::GREY, if self.c.online { tr("Connected") } else { tr("Connecting…") }),
                    (Page::Shortcuts, icon::KEYBOARD, tile::BLUE, ""),
                    (Page::Report, icon::BUG, tile::ORANGE, ""),
                ] {
                    if page == Page::General && !crate::tray::HERE {
                        continue;
                    }
                    if theme::nav_row(ui, (glyph, color), self.page_title(page), value, self.form.page == page, false).clicked() {
                        self.form.page = page;
                        self.form.err.clear();
                        self.form.report.clear();
                    }
                }
                self.update.row(ui, self.c.core.v2.proxy.clone());
                if theme::nav_row(ui, (icon::SIGN_OUT, tile::RED), tr("Sign out"), "", false, false).clicked() {
                    self.dialog = Dialog::SignOut { sure: false };
                }
                ui.add_space(10.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(concat!("Ghosting ", env!("CARGO_PKG_VERSION"))).small().color(p.muted)));
            });
            theme::shift(ui, from, egui::emath::TSTransform::from_translation(vec2(-24.0 * (1.0 - t), 0.0)));
        });
    }

    fn set_profile(&mut self, photo: Option<Vec<u8>>) {
        match self.c.core.set_profile(&self.form.name, photo.as_deref()) {
            Ok(()) => self.toast(tr("Saved").into()),
            Err(e) => self.toast(engine_text(&e)),
        }
    }

    fn page_body(&mut self, ui: &mut egui::Ui, page: Page, prefs: &mut Prefs, hello: HelloState, out: &mut Out) {
        match page {
            Page::Profile => self.profile_page(ui),
            Page::Devices => self.devices_page(ui),
            Page::General => theme::section(ui, None, None, |ui| {
                theme::row(ui, (icon::TRAY, tile::BLUE), tr("Keep running when closed"), tr("Stays online by the clock and tells you of new messages"), 56.0, |ui| {
                    theme::switch(ui, &mut prefs.tray, tr("Keep running when closed"));
                });
                let mut on = *self.form.starts.get_or_insert_with(crate::tray::starts);
                theme::row(ui, (icon::POWER, tile::GREEN), tr("Start with Windows"), "", 56.0, |ui| {
                    if theme::switch(ui, &mut on, tr("Start with Windows")).changed() {
                        if let Err(e) = crate::tray::set_starts(on) {
                            self.toast(e);
                        }
                        self.form.starts = None;
                    }
                });
            }),
            Page::Notifications => theme::section(ui, None, (prefs.notify == crate::Notices::Message).then(|| tr("Windows and anyone near the screen can read them.")), |ui| {
                use crate::Notices as N;
                theme::row(ui, (icon::BELL, tile::RED), tr("Notifications"), "", 0.0, |_| {});
                theme::inset(ui, |ui| theme::segmented(ui, &mut prefs.notify, &[(N::Off, tr("Off").into()), (N::Hidden, tr("Without names").into()), (N::Name, tr("Show who").into()), (N::Message, tr("Show message").into())]));
            }),
            Page::Privacy => self.privacy_page(ui, prefs, hello, out),
            Page::Backup => self.backup_page(ui),
            Page::Appearance => {
                theme::section(ui, None, None, |ui| {
                    theme::row(ui, (icon::PALETTE, tile::VIOLET), tr("Theme"), "", 0.0, |_| {});
                    use egui::ThemePreference as T;
                    theme::inset(ui, |ui| theme::segmented(ui, &mut prefs.theme, &[(T::System, tr("System").into()), (T::Light, tr("Light").into()), (T::Dark, tr("Dark").into())]));
                });
                theme::section(ui, None, None, |ui| {
                    theme::row(ui, (icon::GLOBE, tile::BLUE), tr("Language"), "", 0.0, |_| {});
                    let mut lang = i18n::LANGS.iter().position(|l| *l == prefs.lang).unwrap_or(0);
                    let options: Vec<(usize, String)> = i18n::LANGS.iter().enumerate().map(|(i, l)| (i, i18n::lang_name(l).into())).collect();
                    theme::inset(ui, |ui| theme::segmented(ui, &mut lang, &options));
                    prefs.lang = i18n::LANGS[lang].into();
                });
                self.look_editor(ui, &mut prefs.look, prefs.corner, theme::of(ui).page);
                theme::section(ui, Some(tr("Messages")), None, |ui| {
                    theme::level(ui, tr("Text size"), &mut prefs.text_size, theme::TEXT_SIZES, "");
                    theme::level(ui, tr("Round corners"), &mut prefs.corner, theme::CORNERS, "");
                });
                if (prefs.look, prefs.text_size, prefs.corner) != (Default::default(), theme::TEXT, theme::CORNER) {
                    ui.add_space(14.0);
                    if theme::pill_button(ui, tr("Reset"), false).clicked() {
                        (prefs.look, prefs.text_size, prefs.corner) = (Default::default(), theme::TEXT, theme::CORNER);
                    }
                }
            }
            Page::Network => self.network_page(ui),
            Page::Report => self.report_page(ui),
            Page::Shortcuts => theme::section(ui, None, None, |ui| {
                for (keys, what) in [
                    ("Ctrl + N", tr("New chat")),
                    ("Ctrl + K", tr("Search")),
                    ("Ctrl + ,", tr("Settings")),
                    ("Ctrl + L", tr("Lock")),
                    ("Esc", tr("Close")),
                    ("Enter", tr("Send")),
                    ("Shift + Enter", tr("New line")),
                ] {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.set_height(38.0);
                        ui.label(what);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let p = theme::of(ui);
                            ui.add_space(8.0);
                            Frame::new().fill(p.high).corner_radius(8).inner_margin(Margin::symmetric(9, 4)).show(ui, |ui| ui.label(RichText::new(keys).size(13.0).color(p.muted)));
                        });
                    });
                }
            }),
        }
    }

    /// Everything about how chats look, with a preview on top.
    pub fn look_editor(&mut self, ui: &mut egui::Ui, look: &mut Look, corner: i32, behind: egui::Color32) {
        let dark = ui.visuals().dark_mode;
        let photo = self.wall(ui.ctx(), look.blur);
        ui.add_space(14.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 158.0), egui::Sense::hover());
        let g = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        theme::wallpaper(&g, rect, dark, look, photo.as_ref(), 1.0);
        let skin = look.skin(dark);
        let lines = [(false, true, "Hi! Did you see the new themes? 👻"), (true, false, "Yes, this one looks great"), (true, true, "I'll keep it")];
        let mut y = rect.top() + 12.0;
        for (mine, last, text) in lines {
            let color = if mine { egui::Color32::WHITE } else { theme::of(ui).text };
            let t = g.layout_no_wrap(tr(text).into(), egui::FontId::proportional(theme::message_size().min(18.0)), color);
            let size = t.size() + vec2(24.0, 14.0);
            let x = if mine { rect.right() - 18.0 - size.x } else { rect.left() + 18.0 };
            let r = egui::Rect::from_min_size(egui::pos2(x, y), size);
            g.add(theme::bubble(&g, r, mine, last != mine, last, if mine { skin.mine } else { skin.theirs }, corner as f32));
            g.galley(r.min + vec2(12.0, 7.0), t, color);
            y = r.bottom() + if last { 9.0 } else { 3.0 };
        }
        g.rect_stroke(rect, 18.0, egui::Stroke::new(12.0, behind), egui::StrokeKind::Outside);

        theme::section(ui, Some(tr("Themes")), None, |ui| {
            theme::inset(ui, |ui| ui.horizontal_wrapped(|ui| {
                for (preset, p) in theme::PRESETS.iter().enumerate() {
                    let l = Look { preset, strength: look.strength, blur: look.blur, dim: look.dim, ..Default::default() };
                    if theme::look_card(ui, tr(p.label), *look == l, &l, None) {
                        *look = l;
                    }
                }
            }));
        });
        theme::section(ui, Some(tr("Bubble colour")), None, |ui| {
            theme::inset(ui, |ui| hues(ui, &mut look.bubble, false, true));
        });
        theme::section(ui, Some(tr("Background")), None, |ui| {
            theme::inset(ui, |ui| {
                if hues(ui, &mut look.back, true, !look.photo) {
                    look.photo = false;
                }
            });
            let w = if look.photo { 220.0 } else { 120.0 };
            theme::row(ui, (icon::IMAGE, tile::VIOLET), tr("My own picture"), "", w, |ui| {
                let mut on = look.photo;
                let mut pick = false;
                if theme::switch(ui, &mut on, tr("My own picture")).changed() {
                    pick = on && photo.is_none();
                    look.photo = on && photo.is_some();
                }
                if look.photo {
                    pick |= theme::pill_button(ui, tr("Change"), false).clicked();
                }
                if pick {
                    if let Some(f) = rfd::FileDialog::new().add_filter(tr("Picture"), &crate::media::PICTURES).pick_file() {
                        match std::fs::read(f).ok().and_then(|b| crate::media::wallpaper(&b)) {
                            Some(b) => {
                                self.c.core.set_wallpaper(Some(&b));
                                self.walls = Default::default();
                                look.photo = true;
                            }
                            None => self.toast(tr("Couldn't read the file").into()),
                        }
                    }
                }
            });
            if look.photo {
                theme::row(ui, (icon::DROP_HALF, tile::TEAL), tr("Blur"), "", 56.0, |ui| {
                    theme::switch(ui, &mut look.blur, tr("Blur"));
                });
                theme::level(ui, tr("Darken"), &mut look.dim, 0..=80, "%");
            }
        });
        if !look.photo {
            theme::section(ui, Some(tr("Drawings")), None, |ui| {
                theme::inset(ui, |ui| ui.horizontal_wrapped(|ui| {
                    for &p in theme::Pattern::ALL {
                        if theme::look_card(ui, tr(p.label()), look.drawn() == p, &Look { pattern: Some(p), ..*look }, None) {
                            look.pattern = Some(p);
                        }
                    }
                }));
                if look.drawn() != theme::Pattern::None {
                    theme::level(ui, tr("Strength"), &mut look.strength, 0..=100, "%");
                }
            });
        }
    }

    fn profile_page(&mut self, ui: &mut egui::Ui) {
        let me = self.c.core.me.clone().unwrap_or_default();
        let has_photo = self.c.core.photo_tag(&me).is_some();
        theme::section(ui, None, Some(tr("People you chat with and anyone who adds you can see this.")), |ui| {
            theme::inset(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let mut change = crate::chat::avatar(ui, &mut self.pictures, &self.c.core, &me, 110.0).on_hover_text(tr("Change picture")).clicked();
                    ui.horizontal(|ui| {
                        // Centred by hand: the row's width is known only after it is drawn.
                        let id = egui::Id::unique("photo_buttons");
                        let w = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
                        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                        let start = ui.cursor().left();
                        change |= theme::pill_button(ui, tr("Change picture"), false).clicked();
                        if has_photo && theme::pill_button(ui, tr("Remove picture"), true).clicked() {
                            self.set_profile(None);
                        }
                        let w2 = ui.min_rect().right() - start;
                        if (w2 - w).abs() > 0.5 {
                            ui.data_mut(|d| d.insert_temp(id, w2));
                            ui.ctx().request_repaint();
                        }
                    });
                    if change {
                        if let Some(f) = rfd::FileDialog::new().add_filter(tr("Picture"), &crate::media::PICTURES).pick_file() {
                            match std::fs::read(f).ok().and_then(|b| crate::media::profile_photo(&b)) {
                                Some(p) => self.set_profile(Some(p)),
                                None => self.toast(tr("Couldn't read the file").into()),
                            }
                        }
                    }
                });
                theme::field(ui, &mut self.form.name, tr("Your name"), false, f32::INFINITY);
                let changed = self.form.name.trim() != self.c.core.profile().name;
                if ui.add_enabled_ui(changed, |ui| theme::primary_button(ui, tr("Save"), ui.available_width())).inner.clicked() {
                    let photo = self.c.core.photo(&me);
                    self.set_profile(photo);
                }
            });
        });
        theme::section(ui, None, None, |ui| {
            if theme::nav_row(ui, (icon::QR_CODE, tile::BLUE), tr("My QR code"), &short_id(&me), false, false).clicked() {
                self.dialog = Dialog::MyQr;
            }
        });
    }

    fn devices_page(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let primary = self.c.core.is_primary();
        let note = if primary { tr("Revoke a device you lost: it erases itself when it connects.") } else { tr("Manage devices on your main device.") };
        theme::section(ui, None, Some(note), |ui| {
            for d in self.c.core.devices() {
                let look = if d.name.starts_with("Desktop") { (icon::DESKTOP, tile::BLUE) } else { (icon::DEVICE_MOBILE, tile::GREEN) };
                let sub = if d.this { tr("This device").to_string() } else { short_id(&d.id) };
                theme::row(ui, look, &d.name, &sub, 110.0, |ui| {
                    if primary && !d.this && theme::pill_button(ui, tr("Revoke"), true).clicked() {
                        self.dialog = Dialog::Revoke(d.id.clone());
                    }
                });
            }
        });
        if primary {
            theme::section(ui, Some(tr("Link a new device")), None, |ui| {
                theme::inset(ui, |ui| {
                    theme::field(ui, &mut self.form.link_code, tr("Link code"), false, f32::INFINITY);
                    if !self.form.err.is_empty() {
                        ui.colored_label(p.error, &self.form.err);
                    }
                    let ready = !self.form.link_code.trim().is_empty();
                    if ui.add_enabled_ui(ready, |ui| theme::primary_button(ui, tr("Link"), ui.available_width())).inner.clicked() {
                        self.form.err.clear();
                        self.dialog = Dialog::LinkDevice { history: true };
                    }
                });
            });
        }
    }

    fn privacy_page(&mut self, ui: &mut egui::Ui, prefs: &mut Prefs, hello: HelloState, out: &mut Out) {
        let note = hello.lock_off.then(|| tr("Anyone who can use this Windows account can read your chats."));
        theme::section(ui, Some(tr("App lock")), note, |ui| {
            if cfg!(windows) {
                theme::row(ui, (icon::LOCK_KEY, tile::RED), tr("Lock the app"), "", 56.0, |ui| {
                    let mut on = !hello.lock_off;
                    if theme::switch(ui, &mut on, tr("Lock the app")).changed() {
                        self.dialog = Dialog::Lock { on, pass: String::new(), err: String::new() };
                    }
                });
            }
            if hello.lock_off {
                return;
            }
            let sub = if hello.ready { "Windows Hello" } else { tr("Windows Hello isn't set up on this computer") };
            theme::row(ui, (icon::FINGERPRINT, tile::GREEN), tr("Quick unlock"), sub, 56.0, |ui| {
                let mut on = hello.on;
                ui.add_enabled_ui((hello.ready || hello.on) && !hello.busy, |ui| {
                    if theme::switch(ui, &mut on, tr("Quick unlock")).changed() {
                        out.set_hello = Some(on);
                    }
                });
            });
            theme::row(ui, (icon::LOCK_LAMINATED, tile::VIOLET), tr("Lock when Windows locks"), "", 56.0, |ui| {
                theme::switch(ui, &mut prefs.lock_with_windows, tr("Lock when Windows locks"));
            });
            theme::row(ui, (icon::TIMER, tile::BLUE), tr("Auto-lock"), "", 0.0, |_| {});
            let options: Vec<(u64, String)> =
                AUTO_LOCK.iter().map(|&m| (m, if m == 0 { tr("When minimized").into() } else { trf("%d min", &[&m.to_string()]) })).collect();
            theme::inset(ui, |ui| theme::segmented(ui, &mut prefs.lock_minutes, &options));
        });
        if !hello.lock_off {
            let on = self.c.core.v2.has_duress;
            theme::section(ui, None, Some(tr("Entering it on the lock screen erases this computer's data.")), |ui| {
                theme::row(ui, (icon::SIREN, tile::RED), tr("Emergency password"), on_off(on), 210.0, |ui| {
                    if theme::pill_button(ui, tr(if on { "Change" } else { "Turn on" }), false).clicked() {
                        self.dialog = Dialog::Duress { pass: String::new(), new: String::new(), confirm: String::new(), err: String::new() };
                    }
                    if on && theme::pill_button(ui, tr("Turn off"), true).clicked() {
                        if let Err(e) = self.c.remove_duress() {
                            self.toast(engine_text(&e));
                        }
                    }
                });
            });
        }
        theme::section(ui, Some(tr("Who sees what")), Some(tr("Anyone who has your ID sees your name and picture when they add you.")), |ui| {
            theme::row(ui, (icon::USER, tile::PINK), tr("Show my profile when added"), "", 56.0, |ui| {
                let mut on = !self.c.core.v2.hide_profile;
                if theme::switch(ui, &mut on, tr("Show my profile when added")).changed() {
                    self.c.core.v2.hide_profile = !on;
                    self.c.core.dirty = true;
                }
            });
        });
        theme::section(ui, Some(tr("Privacy")), None, |ui| {
            let ttl = self.c.core.v2.default_ttl;
            let r = theme::nav_row(ui, (icon::TIMER, tile::VIOLET), tr("Timer for new chats"), &i18n::ttl(ttl), false, false);
            egui::Popup::menu(&r).show(|ui| {
                for t in crate::chat::TTL_CHOICES {
                    if ui.selectable_label(t == ttl, i18n::ttl(t)).clicked() {
                        self.c.core.v2.default_ttl = t;
                        self.c.core.dirty = true;
                        ui.close();
                    }
                }
            });
            if theme::nav_row(ui, (icon::PROHIBIT, tile::RED), tr("Blocked people"), &self.c.core.v2.blocked.len().to_string(), false, false).clicked() {
                self.dialog = Dialog::Blocked;
            }
            theme::row(ui, (icon::MONITOR, tile::ORANGE), tr("Block screenshots"), "", 56.0, |ui| {
                theme::switch(ui, &mut prefs.block_capture, tr("Block screenshots"));
            });
            theme::row(ui, (icon::CLIPBOARD, tile::TEAL), tr("Clear clipboard"), "", 0.0, |_| {});
            let options: Vec<(u64, String)> = CLIPBOARD.iter().map(|&s| (s, trf("%d sec", &[&s.to_string()]))).collect();
            theme::inset(ui, |ui| theme::segmented(ui, &mut prefs.clipboard_secs, &options));
        });
    }

    fn backup_page(&mut self, ui: &mut egui::Ui) {
        let made = self.c.has_recovery();
        theme::section(ui, None, Some(tr("12 words that open your data if you forget the password.")), |ui| {
            theme::row(ui, (icon::KEY, tile::TEAL), tr("Recovery phrase"), on_off(made), 210.0, |ui| {
                if theme::pill_button(ui, tr(if made { "New" } else { "Create" }), false).clicked() {
                    self.dialog = Dialog::RecoveryMake { pass: String::new(), err: String::new() };
                }
                if made && theme::pill_button(ui, tr("Turn off"), true).clicked() {
                    if let Err(e) = self.c.remove_recovery() {
                        self.toast(engine_text(&e));
                    }
                }
            });
        });
        if self.c.core.is_primary() {
            let ready = self.c.core.can_backup();
            let note = if ready { tr("Restoring needs your 12 words. Files are not included.") } else { tr("Create a new recovery phrase first.") };
            theme::section(ui, None, Some(note), |ui| {
                theme::row(ui, (icon::FLOPPY_DISK, tile::BLUE), tr("Account backup"), "", 180.0, |ui| {
                    if ui.add_enabled_ui(ready, |ui| theme::pill_button(ui, tr("Save backup…"), false)).inner.clicked() {
                        self.dialog = Dialog::Backup { messages: true };
                    }
                });
            });
        }
    }

    fn report_page(&mut self, ui: &mut egui::Ui) {
        if self.form.report.is_empty() {
            self.form.report = self.c.report(&format!("Ghosting {}, {}", env!("CARGO_PKG_VERSION"), crate::platform::system()));
        }
        theme::section(ui, None, Some(tr("Only what you see here is sent, and only when you send it.")), |ui| {
            theme::inset(ui, |ui| {
                let hint = tr("What went wrong?");
                ui.add(egui::TextEdit::multiline(&mut self.form.report).hint_text(hint).desired_rows(12).desired_width(f32::INFINITY).margin(Margin::symmetric(14, 10)))
            });
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 90.0).max(120.0);
            if theme::primary_button(ui, tr("Write an email"), half).clicked() && !crate::platform::mail(SUPPORT, "Ghosting", &self.form.report) {
                self.toast(tr("No mail app found. Copy it instead.").into());
            }
            if theme::pill_button(ui, tr("Copy"), false).clicked() {
                crate::platform::copy(&format!("{SUPPORT}\n\n{}", self.form.report));
                self.toast(tr("Copied").into());
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new(SUPPORT).small().color(theme::of(ui).muted));
    }

    fn network_page(&mut self, ui: &mut egui::Ui) {
        let mut tor = self.c.uses_tor();
        let state = match (tor, self.c.online, engine::tor::progress()) {
            (false, ..) => String::new(),
            (_, true, _) => tr("Connected through Tor").into(),
            (.., at) => format!("{} {}%", tr("Connecting to Tor…"), at.unwrap_or(0)),
        };
        if tor && !self.c.online {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
        }
        theme::section(ui, None, Some(tr("Hides your IP address from everyone, us included. Messages take a little longer.")), |ui| {
            theme::row(ui, (icon::SPIRAL, tile::VIOLET), tr("Use Tor"), &state, 56.0, |ui| {
                if theme::switch(ui, &mut tor, tr("Use Tor")).changed() {
                    self.form.proxy.clear();
                    if let Err(e) = self.c.set_proxy(tor.then_some(engine::tor::TOR)) {
                        self.toast(engine_text(&e));
                    }
                }
            });
        });
        if tor {
            return;
        }
        theme::section(ui, Some(tr("Proxy")), Some(tr("SOCKS5. If it's down, nothing is sent.")), |ui| {
            theme::inset(ui, |ui| theme::field(ui, &mut self.form.proxy, "127.0.0.1:1080", false, f32::INFINITY));
        });
        ui.add_space(14.0);
        if theme::primary_button(ui, tr("Save"), ui.available_width()).clicked() {
            match self.c.set_proxy(Some(self.form.proxy.as_str())) {
                Ok(()) => self.toast(tr("Saved").into()),
                Err(e) => self.toast(engine_text(&e)),
            }
        }
    }
}
