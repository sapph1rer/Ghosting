//! Not losing the account: the reminder above the chats, the page for backups, one written every day, and making another
//! device the main one.
use crate::chat::{day_label, Dialog, Unlocked};
use crate::i18n::{engine_text, tr, trf};
use crate::theme::{self, strong};
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText};
use egui_phosphor::regular as icon;
use engine::chat::{AutoBackup, Remind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Ours, so that no file the user saved themselves is ever deleted.
const PREFIX: &str = "ghosting-auto-";
const END: &str = ".backup";
const KEEP: usize = 3;

/// Today's file in the folder; the oldest of those made before go.
pub fn write(dir: &Path, day: &str, data: &[u8]) -> std::io::Result<PathBuf> {
    let path = dir.join(format!("{PREFIX}{day}{END}"));
    engine::store::write(&path, data)?;
    let ours = |n: &str| n.strip_prefix(PREFIX).and_then(|n| n.strip_suffix(END)).is_some_and(|d| d.len() == 10 && d.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir)?.flatten().filter(|f| f.file_name().to_str().is_some_and(ours)).map(|f| f.path()).collect();
    all.sort();
    let old = all.len().saturating_sub(KEEP);
    all[..old].iter().for_each(|f| drop(std::fs::remove_file(f)));
    Ok(path)
}

impl Unlocked {
    /// Writes the backup of the day when it is time, also while the window is hidden.
    pub fn tend_backup(&mut self) {
        if self.backing_up.is_some_and(|t| t.elapsed() < Duration::from_secs(3600)) {
            return;
        }
        let Some(auto) = self.c.core.backup_due() else { return };
        self.backing_up = Some(Instant::now());
        let Ok(data) = self.c.backup(auto.messages) else { return };
        let day = chrono::Local::now().format("%Y-%m-%d").to_string();
        self.work(move || {
            let r = write(Path::new(&auto.place), &day, &data).map(drop).map_err(|e| e.to_string());
            crate::chat::Done::BackedUp(auto, r)
        });
    }

    /// Try again now, not in an hour.
    fn backup_now(&mut self) {
        self.backing_up = None;
        self.tend_backup();
    }

    /// Above the chats, when there is no backup or only an old one.
    pub fn backup_bar(&mut self, ui: &mut egui::Ui) {
        let Some(r) = self.c.core.backup_reminder() else { return };
        let (title, text) = match r {
            Remind::Never => ("Back up your account", "Lose this device, lose the account"),
            Remind::Old => ("Back up your account", "The last one is over a month old"),
            Remind::Failing => ("Backups stopped", "No new one for a week"),
        };
        let p = theme::of(ui);
        // The whole card opens the page; the cross lies on top of it.
        let id = egui::Id::unique("backup_bar");
        let hot = ui.ctx().read_response(id).is_some_and(|r| r.hovered() || r.has_focus());
        let r = ui.scope_builder(egui::UiBuilder::new().scope_id(id).sense(egui::Sense::click()), |ui| Frame::new().fill(if hot { theme::mix(p.high, p.text, 0.07) } else { p.high }).corner_radius(16).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::SHIELD_WARNING).size(24.0).color(theme::WARN));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::X, tr("Later")).clicked() {
                        self.c.core.remind_later();
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add(egui::Label::new(strong(tr(title), 14.0)).wrap().selectable(false));
                        ui.add(egui::Label::new(RichText::new(tr(text)).small().color(p.muted)).wrap().selectable(false));
                    });
                });
            });
        })).response;
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}. {}", tr(title), tr(text))));
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.settings_open = true;
            self.form.page = crate::settings::Page::Backup;
        }
        ui.add_space(6.0);
    }

    /// For the menu: only when something is wrong.
    pub fn backup_state(&self) -> &'static str {
        match self.c.core.backup_reminder() {
            None => "",
            Some(Remind::Never) => tr("Not backed up"),
            Some(_) => tr("Out of date"),
        }
    }

    /// The account was just made here.
    pub fn show_words(&mut self) {
        self.dialog = Dialog::RecoveryShown { phrase: engine::store::new_phrase(), new: true };
    }

    pub fn backup_page(&mut self, ui: &mut egui::Ui) {
        let made = self.c.has_recovery();
        theme::section(ui, None, Some(tr(if self.c.core.is_primary() { "12 words that reset a forgotten password, open your backups, and sign you in on a new device." } else { "12 words that reset a forgotten password on this device. To sign in on a new one, use those of your main device." })), |ui| {
            theme::row(ui, icon::KEY, tr("Recovery phrase"), tr(if made { "On" } else { "Off" }), 210.0, |ui| {
                if theme::pill_button(ui, tr(if made { "New" } else { "Create" }), false).clicked() {
                    self.dialog = Dialog::RecoveryMake { pass: String::new(), extra: None, err: String::new() };
                }
                if made && theme::pill_button(ui, tr("Turn off"), true).clicked() {
                    if let Err(e) = self.c.remove_recovery() {
                        self.toast(engine_text(&e));
                    }
                }
            });
        });
        if !self.c.core.is_primary() {
            return;
        }
        let ready = self.c.core.can_backup();
        let safe = self.c.core.v2.safe.clone().filter(|s| ready && s.on);
        let note = tr("Your contacts, groups and settings, encrypted here before they go to our server. We can't open the copy or tell whose it is. With messages, whoever gets your words can read them too.");
        theme::section(ui, Some(tr("Sign in with the 12 words")), Some(note), |ui| {
            let (mut on, mut messages) = (safe.is_some(), safe.as_ref().is_some_and(|s| s.messages));
            let state = match &safe {
                None => String::new(),
                Some(s) if s.at == 0 => tr("On its way…").into(),
                Some(s) => trf("Last: %s", &[&day_label(s.at)]),
            };
            let mut changed = false;
            theme::row(ui, icon::CLOUD_ARROW_UP, tr("Keep a copy on the server"), &state, 56.0, |ui| {
                ui.add_enabled_ui(ready, |ui| changed |= theme::switch(ui, &mut on, tr("Keep a copy on the server")).changed());
            });
            theme::row(ui, icon::CHATS, tr("Include my messages"), "", 56.0, |ui| {
                ui.add_enabled_ui(on, |ui| changed |= theme::switch(ui, &mut messages, tr("Include my messages")).changed());
            });
            if changed {
                self.c.set_safe(on, messages);
            }
        });
        let note = if ready { tr("Restoring needs your 12 words. Files are not included.") } else { tr(if made { "Create a new recovery phrase first." } else { "Create a recovery phrase first." }) };
        let last = match self.c.core.v2.backup_at {
            0 => tr("Never backed up").to_string(),
            t => trf("Last: %s", &[&day_label(t)]),
        };
        theme::section(ui, None, Some(note), |ui| {
            theme::row(ui, icon::FLOPPY_DISK, tr("Account backup"), &last, 180.0, |ui| {
                if ui.add_enabled_ui(ready, |ui| theme::pill_button(ui, tr("Save backup…"), false)).inner.clicked() {
                    self.dialog = Dialog::Backup { messages: true };
                }
            });
        });
        let auto = self.c.core.v2.auto_backup.clone();
        let note = tr("The three newest are kept. Choose another disk or a synced folder: a file on this computer is lost with it.");
        theme::section(ui, None, Some(note), |ui| {
            let mut on = auto.is_some();
            let mut choose = false;
            theme::row(ui, icon::CLOCK_COUNTER_CLOCKWISE, tr("Back up every day"), auto.as_ref().map_or("", |a| &a.place), 56.0, |ui| {
                ui.add_enabled_ui(ready || on, |ui| {
                    if theme::switch(ui, &mut on, tr("Back up every day")).changed() {
                        if on {
                            choose = true;
                        } else {
                            self.c.core.set_auto_backup(None);
                        }
                    }
                });
            });
            if let Some(a) = &auto {
                let mut messages = a.messages;
                theme::row(ui, icon::CHATS, tr("Include my messages"), "", 56.0, |ui| {
                    if theme::switch(ui, &mut messages, tr("Include my messages")).changed() {
                        self.c.core.set_auto_backup(Some(AutoBackup { messages, ..a.clone() }));
                        self.backup_now();
                    }
                });
                choose |= theme::nav_row(ui, icon::FOLDER_OPEN, tr("Choose another folder"), "", false, false).clicked();
            }
            if choose {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.c.core.set_auto_backup(Some(AutoBackup { place: dir.display().to_string(), messages: auto.is_none_or(|a| a.messages) }));
                    self.backup_now();
                }
            }
        });
        theme::section(ui, None, Some(tr("Your chats go along, and the new device becomes the main one. This one stays linked.")), |ui| {
            if theme::nav_row(ui, icon::ARROWS_LEFT_RIGHT, tr("Move to a new device"), "", false, false).clicked() {
                self.dialog = Dialog::Main { device: None, code: String::new(), pass: String::new(), err: String::new() };
            }
        });
    }

    /// True when it is over. `device`: one that is linked already, with its name; None: a new one, by its code.
    pub fn main_dialog(&mut self, ctx: &egui::Context, device: &Option<(String, String)>, code: &mut String, pass: &mut String, err: &mut String) -> bool {
        let p = theme::pal(ctx.global_style().visuals.dark_mode);
        let mut close = false;
        let r = theme::modal(ctx, "main_device", 440.0, |ui| {
            let (title, text) = match device {
                Some((_, name)) => (trf("Make %s your main device?", &[name]), tr("Only the main device can link and revoke devices and make backups. This one stays linked.")),
                None => (tr("Move to a new device").into(), tr("Open Ghosting on the new device, choose \"I have an account\", then \"With my other device\", and enter its code here. Keep both open until it says it is done.")),
            };
            ui.add(egui::Label::new(strong(&title, 20.0)).wrap());
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(8.0);
            if device.is_none() {
                theme::field(ui, code, tr("Link code"), false, f32::INFINITY);
            }
            theme::field(ui, pass, tr("Your password"), true, f32::INFINITY);
            if !err.is_empty() {
                ui.colored_label(p.error, err.as_str());
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let ready = !pass.is_empty() && (device.is_some() || !code.trim().is_empty());
                if ui.add_enabled_ui(ready, |ui| theme::primary_button(ui, tr("Continue"), 130.0)).inner.clicked() {
                    let done = match device {
                        Some((id, _)) => self.c.hand_over(pass, id),
                        None => self.c.move_to(pass, code),
                    };
                    match done {
                        Ok(()) => {
                            self.toast(tr("On its way. Keep both devices open.").into());
                            close = true;
                        }
                        Err(e) => *err = engine_text(&e),
                    }
                }
                close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
            });
        });
        close || r.should_close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_daily_backup_keeps_three_and_touches_nothing_else() {
        let dir = std::env::temp_dir().join(format!("ghosting-keep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let others = ["ghosting-2026-01-01.backup", "ghosting-auto-mine.backup", "ghosting-auto-2026-01-01.txt"];
        others.iter().for_each(|n| std::fs::write(dir.join(n), "x").unwrap());
        for day in ["2026-01-02", "2026-01-03", "2026-01-04", "2026-01-05", "2026-01-05"] {
            write(&dir, day, day.as_bytes()).unwrap();
        }
        let has = |n: &str| dir.join(n).exists();
        assert!(others.iter().all(|n| has(n)));
        assert!(!has("ghosting-auto-2026-01-02.backup") && ["03", "04", "05"].iter().all(|d| has(&format!("ghosting-auto-2026-01-{d}.backup"))));
        assert!(write(&dir.join("gone"), "2026-01-06", b"x").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
