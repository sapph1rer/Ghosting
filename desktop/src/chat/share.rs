//! Choosing what of this screen the others in a call get to see, and showing it to them.
use super::ring::NIGHT;
use super::*;
use crate::screen::{self, Share, Source};
use engine::chat::portion;
use std::sync::{atomic::Ordering, Arc, Mutex};

pub(super) struct Shown {
    share: Share,
    /// What the others see.
    pub(super) film: Option<egui::TextureHandle>,
}

/// The dialog with everything that can be shown.
pub(super) struct Picker {
    /// None: still looking.
    all: Arc<Mutex<Option<Vec<(Source, Option<egui::ColorImage>)>>>>,
    films: HashMap<usize, egui::TextureHandle>,
}

impl Picker {
    fn open(ctx: egui::Context) -> Self {
        let all: Arc<Mutex<Option<Vec<_>>>> = Default::default();
        let to = all.clone();
        std::thread::spawn(move || {
            *to.lock().unwrap() = Some(screen::sources().into_iter().map(|s| (s, None)).collect());
            ctx.request_repaint();
            // One after the other: a program that doesn't answer keeps only those after it waiting.
            for i in 0.. {
                let Some(s) = to.lock().unwrap().as_ref().and_then(|v| v.get(i)).map(|(s, _)| s.clone()) else { break };
                let img = screen::look(&s);
                if Arc::strong_count(&to) == 1 {
                    break; // closed meanwhile
                }
                if let Some(e) = to.lock().unwrap().as_mut().and_then(|v| v.get_mut(i)) {
                    e.1 = img;
                }
                ctx.request_repaint();
            }
        });
        Picker { all, films: HashMap::new() }
    }
}

impl Unlocked {
    pub fn sharing(&self) -> bool {
        self.share.is_some()
    }

    /// The button for it: asks what to show, or ends it.
    pub(super) fn share_button(&mut self, ctx: &egui::Context) {
        if self.sharing() {
            self.share_screen(ctx, None);
        } else if self.studio().is_some() {
            self.pick = Some(Picker::open(ctx.clone()));
        }
    }

    fn studio(&self) -> Option<&crate::rtc::Studio> {
        self.ring.as_ref().and_then(|r| r.studio.as_ref()).or(self.table.as_ref().and_then(|t| t.studio.as_ref()))
    }

    /// In place of the camera; it doesn't come back by itself. None: nothing any more.
    fn share_screen(&mut self, ctx: &egui::Context, what: Option<Source>) {
        self.share = what.and_then(|s| Some(Shown { share: Share::start(s, self.studio()?.screen.clone(), ctx.clone()), film: None }));
        if self.sharing() {
            self.camera_off();
        }
        self.tell_film();
    }

    /// Also while the window is hidden.
    pub fn tend_share(&mut self, ctx: &egui::Context) {
        if !self.calling() || self.studio().is_none() {
            (self.share, self.pick) = (None, None);
        }
        let others = self.c.core.room.as_ref().map_or(1, |r| r.links.len());
        let Some(s) = &mut self.share else { return };
        let (_, side, rate) = portion(others, true);
        s.share.size.store(side, Ordering::Relaxed);
        s.share.rate.store(rate, Ordering::Relaxed);
        let (frame, over) = {
            let mut s = s.share.state.lock().unwrap();
            (s.frame.take(), s.over)
        };
        if let Some(f) = frame {
            super::ring::paint(&mut s.film, ctx, "my_screen", f);
        }
        if over {
            self.share_screen(ctx, None);
            self.toast(tr("You're no longer sharing: the window was closed").into());
        }
    }

    pub(super) fn share_ui(&mut self, ctx: &egui::Context) {
        let Some(pick) = &mut self.pick else { return };
        let whole = ctx.content_rect();
        let (mut what, mut close) = (None, false);
        let r = theme::modal(ctx, "share", (whole.width() - 96.0).clamp(260.0, 720.0), |ui| {
            let p = theme::of(ui);
            ui.label(strong(tr("Share your screen"), 20.0));
            ui.label(RichText::new(tr("Everyone in the call sees what you choose")).small().color(p.muted));
            ui.add_space(8.0);
            let all = pick.all.lock().unwrap();
            egui::ScrollArea::vertical().max_height((whole.height() - 240.0).clamp(160.0, 520.0)).auto_shrink([false, true]).show(ui, |ui| {
                let Some(all) = all.as_ref() else {
                    ui.centered_and_justified(|ui| ui.spinner());
                    return;
                };
                let cols = if ui.available_width() > 560.0 { 3 } else { 2 };
                let wide = (ui.available_width() - 14.0 - 12.0 * (cols - 1) as f32) / cols as f32;
                for window in [false, true] {
                    let some: Vec<(usize, &(Source, Option<egui::ColorImage>))> = all.iter().enumerate().filter(|(_, (s, _))| s.window == window).collect();
                    if some.is_empty() {
                        continue;
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(tr(if window { "Windows" } else { "Screens" })).small().color(p.muted));
                    for row in some.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            for (i, (s, img)) in row {
                                let title = if window { s.title.clone() } else { trf("Screen %s", &[&(i + 1).to_string()]) };
                                let film = wide * 9.0 / 16.0;
                                let (at, r) = ui.allocate_exact_size(vec2(wide, film + 28.0), Sense::click());
                                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &title));
                                let hot = theme::fade(ui.ctx(), r.id, r.hovered() || r.has_focus(), 0.12);
                                let pic = Rect::from_min_size(at.min, vec2(wide, film));
                                ui.painter().rect_filled(pic, 14, NIGHT);
                                if let Some(img) = img {
                                    let t = pick.films.entry(*i).or_insert_with(|| ui.ctx().load_texture("source", img.clone(), Default::default()));
                                    let size = t.resolution_vec2();
                                    egui::Image::new(&*t).corner_radius(8).paint_at(ui, Rect::from_center_size(pic.center(), size * ((wide - 8.0) / size.x).min((film - 8.0) / size.y)));
                                } else {
                                    theme::glyph(ui.painter(), pic.center(), if window { icon::APP_WINDOW } else { icon::MONITOR }, 30.0, 1.0, Color32::from_white_alpha(90));
                                }
                                ui.painter().rect_stroke(pic, 14, egui::Stroke::new(1.0 + hot, theme::mix(theme::alpha(p.outline, 70), p.strong, hot)), egui::StrokeKind::Inside);
                                let mut job = egui::text::LayoutJob::simple_singleline(title.clone(), FontId::proportional(13.0), p.text);
                                job.wrap = egui::text::TextWrapping::truncate_at_width(wide - 8.0);
                                let text = ui.painter().layout_job(job);
                                ui.painter().galley(egui::pos2(at.center().x - text.size().x / 2.0, pic.bottom() + 5.0), text, p.text);
                                if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(title).clicked() {
                                    what = Some(s.clone());
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }
                }
            });
            ui.add_space(10.0);
            close = theme::pill_button(ui, tr("Cancel"), false).clicked();
        });
        if what.is_some() {
            self.share_screen(ctx, what);
            self.pick = None;
        } else if close || r.should_close() {
            self.pick = None;
        }
    }
}
