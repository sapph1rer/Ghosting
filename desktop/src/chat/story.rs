//! Stories: the round pictures above the chat list, telling a new one, and looking at them.
use super::*;
use engine::chat::STORIES;

/// How long a picture or a text stays on the screen.
const SHOWN: f32 = 6.0;
const HEARTS: [&str; 6] = ["❤", "😂", "😮", "😢", "👍", "🔥"];

/// The story on the screen.
pub(super) struct Story {
    who: String,
    msg: String,
    /// Seconds it has been looked at.
    spent: f32,
    film: Option<(Video, Option<egui::TextureHandle>)>,
    reply: String,
}

fn paper(i: usize) -> Color32 {
    let c = engine::chat::PAPERS[i];
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn story_size(t: &str) -> f32 {
    match t.chars().count() {
        0..80 => 28.0,
        80..250 => 21.0,
        _ => 16.0,
    }
}

/// `fresh`: a bright ring, a quiet one, or none.
fn ring(g: &egui::Painter, rect: Rect, fresh: Option<bool>, p: &theme::Pal) {
    if let Some(new) = fresh {
        let (w, c) = if new { (2.5, p.strong) } else { (1.5, theme::alpha(p.muted, 90)) };
        g.circle_stroke(rect.center(), rect.width() / 2.0 + 4.0, egui::Stroke::new(w, c));
    }
}

impl Unlocked {
    /// Mine, then everyone who told something in the last day.
    pub(super) fn story_row(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let me = self.c.core.me.clone().unwrap_or_default();
        let all: Vec<(String, bool)> = self.c.core.stories().iter().map(|(who, v)| (who.clone(), v.iter().any(|m| !m.mine && m.state != State::Read))).collect();
        if all.is_empty() && self.c.core.can_see_stories().is_empty() {
            return;
        }
        let mine = all.iter().any(|(who, _)| *who == me);
        let mut open = None;
        egui::ScrollArea::horizontal().id_salt("stories").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let people = std::iter::once((me.clone(), mine.then_some(false))).chain(all.iter().filter(|(who, _)| *who != me).map(|(who, new)| (who.clone(), Some(*new))));
                for (who, fresh) in people {
                    let (rect, r) = ui.allocate_exact_size(vec2(70.0, 80.0), Sense::click());
                    let hot = theme::fade(ui.ctx(), r.id.with("hot"), r.hovered() || r.has_focus(), 0.12);
                    ui.painter().rect_filled(rect, 14.0, theme::alpha(p.text, (16.0 * hot) as u8));
                    let at = Rect::from_center_size(rect.center_top() + vec2(0.0, 32.0), Vec2::splat(46.0));
                    face(ui, &mut self.pictures, &self.c.core, &who, at);
                    ring(ui.painter(), at, fresh, &p);
                    if who == me && !mine {
                        let c = at.right_bottom() - vec2(5.0, 5.0);
                        ui.painter().circle_filled(c, 10.0, p.low);
                        ui.painter().circle_filled(c, 8.5, p.strong);
                        ui.painter().text(c, Align2::CENTER_CENTER, icon::PLUS, FontId::proportional(11.0), p.on_strong);
                    }
                    let name = if who == me { tr("My story").to_string() } else { title(&self.c.core, &who) };
                    let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), FontId::proportional(12.0), p.text);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(64.0);
                    let g = ui.painter().layout_job(job);
                    ui.painter().galley(egui::pos2(rect.center().x - g.size().x / 2.0, rect.bottom() - 17.0), g, p.text);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, trf("Story of %s", &[&name])));
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open = Some((who, fresh.is_some()));
                    }
                }
            });
        });
        ui.add_space(4.0);
        match open {
            Some((who, true)) => self.open_story(&who, false),
            Some(_) => self.dialog = Dialog::NewStory(String::new(), 0),
            None => {}
        }
    }

    /// The first one of theirs I haven't seen; `last`: coming back from the person after.
    fn open_story(&mut self, who: &str, last: bool) {
        self.sound = None;
        let all = self.c.core.stories();
        let v = all.into_iter().find(|(w, _)| w == who).map(|(_, v)| v).unwrap_or_default();
        let m = if last { v.last() } else { v.iter().find(|m| !m.mine && m.state != State::Read).or(v.first()) };
        self.story = m.map(|m| Story { who: who.into(), msg: m.id.clone(), spent: 0.0, film: None, reply: String::new() });
    }

    fn step_story(&mut self, ahead: bool) {
        let Some(s) = &self.story else { return };
        let all: Vec<(String, Vec<String>)> = self.c.core.stories().into_iter().map(|(w, v)| (w, v.iter().map(|m| m.id.clone()).collect())).collect();
        let Some(at) = all.iter().position(|(w, _)| *w == s.who) else { return self.story = None };
        let to = |i: usize| if ahead { i.checked_add(1) } else { i.checked_sub(1) };
        let here = all[at].1.iter().position(|m| *m == s.msg).unwrap_or(0);
        if let Some(m) = to(here).and_then(|i| all[at].1.get(i)) {
            self.story = Some(Story { who: s.who.clone(), msg: m.clone(), spent: 0.0, film: None, reply: String::new() });
        } else if let Some((who, _)) = to(at).and_then(|i| all.get(i)) {
            self.open_story(&who.clone(), !ahead);
        } else if ahead {
            self.story = None;
        }
    }

    pub(super) fn story_ui(&mut self, ctx: &egui::Context) {
        let Some(s) = &self.story else { return };
        let all = self.c.core.stories();
        let Some((ids, at, m)) = all.iter().find(|(w, _)| *w == s.who).and_then(|(_, v)| {
            let at = v.iter().position(|m| m.id == s.msg)?;
            Some((v.len(), at, v[at].clone()))
        }) else {
            self.story = None; // taken back, or its day is over
            return;
        };
        if !m.mine && m.state != State::Read && ctx.input(|i| i.focused) {
            self.c.core.see_story(&m.id, "");
        }
        if m.body.file_state() == FileState::Offered {
            self.c.core.fetch(STORIES, &m.id); // looking at it is asking for it
        }
        let (name, ready) = (title(&self.c.core, &m.sender), m.body.file_state() == FileState::Ready);
        let film = matches!(&m.body, MsgBody::File { name, .. } if media::is_video(name));
        let key = hash((STORIES, &m.id));
        let client = &self.c;
        let photo = (ready && !film && !matches!(m.body, MsgBody::Text(_))).then(|| self.pictures.get(ctx, key, false, || client.content(STORIES, &m.id)).map(|p| p.frames_first())).flatten();
        let Some(s) = &mut self.story else { return };
        if film && ready && s.film.is_none() {
            if let Some(b) = self.c.content(STORIES, &m.id) {
                s.film = Some((Video::open(ctx.clone(), b), None));
            }
        }
        let viewers: Vec<(String, String)> = m.reactions.iter().filter(|_| m.mine).map(|(w, e)| (title(&self.c.core, w), plain(e))).collect();
        let heart = m.reactions.get(self.c.core.me.as_deref().unwrap_or_default()).cloned().unwrap_or_default();
        let (mut close, mut go, mut gone, mut add, mut like, mut send) = (false, None, false, false, None, false);
        let room = ctx.content_rect().size();
        let (h, reply_id) = ((room.y - 250.0).clamp(240.0, 640.0), egui::Id::unique("story_reply"));
        let w = (h * 0.75).max(330.0);
        let mut ended = false;
        let r = theme::modal(ctx, "story", w, |ui| {
            let p = theme::of(ui);
            let part = match &s.film {
                Some((v, _)) => {
                    let v = v.state.lock().unwrap();
                    ended = v.ended || v.error;
                    (v.at / v.total.max(0.1)) as f32
                }
                None => s.spent / SHOWN,
            };
            let (bar, _) = ui.allocate_exact_size(vec2(w, 4.0), Sense::hover());
            let one = (w + 4.0) / ids as f32;
            for i in 0..ids {
                let r = Rect::from_min_size(bar.min + vec2(one * i as f32, 0.0), vec2(one - 4.0, 3.0));
                let done = if i < at { 1.0 } else if i == at { part.clamp(0.0, 1.0) } else { 0.0 };
                ui.painter().rect_filled(r, 1.5, theme::alpha(p.muted, 70));
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * done, 3.0)), 1.5, p.primary);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                avatar(ui, &mut self.pictures, &self.c.core, &m.sender, 34.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_max_width(w - 170.0);
                    ui.add(egui::Label::new(strong(if m.mine { tr("My story") } else { &name }, 15.0)).truncate());
                    ui.label(RichText::new(list_time(m.ts)).size(12.0).color(p.muted));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = theme::icon_button(ui, icon::X, tr("Close")).clicked();
                    if m.mine {
                        gone = theme::icon_button(ui, icon::TRASH, tr("Delete")).clicked();
                        add = theme::icon_button(ui, icon::PLUS, tr("Add to my story")).clicked();
                    }
                });
            });
            ui.add_space(4.0);
            let (rect, page) = ui.allocate_exact_size(vec2(w, h), Sense::click());
            let g = ui.painter().with_clip_rect(rect);
            let whole = |size: Vec2| Rect::from_center_size(rect.center(), size * (rect.width() / size.x).min(rect.height() / size.y));
            if let MsgBody::Text(t) = &m.body {
                g.rect_filled(rect, 18.0, paper(engine::chat::paper(&m.id)));
                let mut job = egui::text::LayoutJob::simple(t.clone(), FontId::proportional(story_size(t)), Color32::WHITE, w - 48.0);
                job.halign = Align::Center;
                let t = g.layout_job(job);
                g.galley(egui::pos2(rect.center().x, rect.center().y - t.size().y / 2.0), t, Color32::WHITE);
            } else {
                g.rect_filled(rect, 18.0, Color32::BLACK);
                if let Some((v, tex)) = &mut s.film {
                    let frame = v.state.lock().unwrap().frame.take();
                    match (frame, &mut *tex) {
                        (Some(f), Some(t)) => t.set(f, Default::default()),
                        (Some(f), None) => *tex = Some(ui.ctx().load_texture("story", f, Default::default())),
                        _ => {}
                    }
                    if let Some(t) = tex {
                        egui::Image::new(&*t).corner_radius(18).paint_at(ui, whole(t.resolution_vec2()));
                    }
                } else if let Some(t) = &photo {
                    egui::Image::new(t).corner_radius(18).paint_at(ui, whole(t.resolution_vec2()));
                } else if m.body.file_state() == FileState::Lost || ready {
                    g.text(rect.center(), Align2::CENTER_CENTER, tr("No longer available"), FontId::proportional(15.0), Color32::WHITE);
                } else {
                    egui::Spinner::new().color(Color32::WHITE).paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(36.0)));
                }
            }
            page.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Next")));
            if page.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = Some(ui.input(|i| i.pointer.interact_pos()).is_none_or(|c| c.x > rect.left() + w / 3.0));
            }
            ui.add_space(8.0);
            if m.mine {
                ui.label(strong(&format!("{}  {}", icon::EYE, trf("Seen by %d", &[&viewers.len().to_string()])), 14.0));
                let names: Vec<String> = viewers.iter().map(|(n, e)| if e.is_empty() { n.clone() } else { format!("{n} {e}") }).collect();
                egui::ScrollArea::vertical().max_height(44.0).show(ui, |ui| ui.add(egui::Label::new(RichText::new(names.join(", ")).size(13.0).color(p.muted)).wrap()));
            } else {
                ui.horizontal(|ui| {
                    for e in HEARTS {
                        let b = egui::Button::new(RichText::new(e).size(22.0)).min_size(Vec2::splat(38.0)).corner_radius(19);
                        if ui.add(b.fill(if plain(&heart) == e { theme::alpha(Color32::WHITE, 60) } else { Color32::TRANSPARENT })).clicked() {
                            like = Some(e);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut s.reply).id(reply_id).hint_text(tr("Reply")).desired_width(w - 60.0).margin(Margin::symmetric(14, 9)));
                    send = theme::icon_button(ui, icon::PAPER_PLANE_RIGHT, tr("Send")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                });
            }
        });
        let writing = ctx.memory(|m| m.has_focus(reply_id)) || !s.reply.is_empty();
        if go.is_none() && !writing {
            go = ctx.input(|i| if i.key_pressed(Key::ArrowRight) { Some(true) } else if i.key_pressed(Key::ArrowLeft) { Some(false) } else { None });
            // The clock runs only while someone looks and there is something to see.
            if ctx.input(|i| i.focused) {
                if s.film.is_none() && ready {
                    let long = if let MsgBody::Text(t) = &m.body { t.chars().count() as f32 * 0.025 } else { 0.0 };
                    s.spent += ctx.input(|i| i.stable_dt).min(0.1) * SHOWN / (SHOWN + long);
                    ended = s.spent >= SHOWN;
                }
                if ended && go.is_none() {
                    go = Some(true);
                }
            }
        }
        ctx.request_repaint();
        if let Some(e) = like {
            self.c.core.see_story(&m.id, e);
        }
        if send && !s.reply.trim().is_empty() {
            let t = std::mem::take(&mut s.reply).trim().to_string();
            self.c.core.send_reply(&m.sender, t, Some(m.id.clone()));
            self.toast(tr("Sent").into());
        }
        if gone || go.is_some() {
            self.step_story(go.unwrap_or(true));
            if gone {
                self.c.core.delete_story(&m.id);
            }
        } else if add {
            (self.story, self.dialog) = (None, Dialog::NewStory(String::new(), 0));
        } else if close || r.should_close() {
            self.story = None;
        }
    }

    /// A few words, or a picture or video instead.
    pub(super) fn new_story(&mut self, ctx: &egui::Context, text: &mut String, on: &mut usize) -> (bool, Option<Dialog>) {
        let (mut close, mut next) = (false, None);
        let (all, seeing) = (self.c.core.can_see_stories(), self.c.core.audience().len());
        let r = theme::modal(ctx, "new_story", 420.0, |ui| {
            let p = theme::of(ui);
            ui.label(strong(tr("New story"), 20.0));
            ui.label(RichText::new(tr("Gone after 24 hours. End-to-end encrypted.")).small().color(p.muted));
            ui.add_space(8.0);
            Frame::new().fill(paper(*on)).corner_radius(18).inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.visuals_mut().override_text_color = Some(Color32::WHITE);
                ui.visuals_mut().text_cursor.stroke.color = Color32::WHITE;
                let hint = RichText::new(tr("What's new?")).color(theme::alpha(Color32::WHITE, 170));
                let edit = egui::TextEdit::multiline(text).char_limit(engine::chat::MAX_STORY_TEXT).font(FontId::proportional(20.0)).hint_text(hint).desired_rows(4).desired_width(f32::INFINITY).align(egui::Align2::CENTER_TOP).frame(Frame::NONE);
                let r = egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| ui.add(edit)).inner;
                if text.is_empty() && ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
            });
            ui.add_space(8.0);
            theme::section(ui, None, None, |ui| {
                let count = if seeing == all.len() { tr("All contacts").to_string() } else { format!("{seeing} / {}", all.len()) };
                if theme::nav_row(ui, icon::USERS, tr("Who can see it"), &count, false, false).clicked() {
                    next = Some(Dialog::StoryPeople { picks: self.c.core.audience().into_iter().collect(), text: std::mem::take(text), on: *on });
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if theme::icon_button(ui, icon::PALETTE, tr("Color")).clicked() {
                    *on = (*on + 1) % engine::chat::PAPERS.len();
                }
                if theme::icon_button(ui, icon::CAMERA, tr("Camera")).clicked() {
                    self.webcam = Some(Webcam { camera: Some(Camera::open(ui.ctx().clone())), live: None, shot: None, looks: 0, failed: false, leaving: None, story: true });
                    close = true;
                }
                if theme::icon_button(ui, icon::IMAGE, tr("Gallery")).clicked() {
                    let kinds: Vec<&str> = media::PICTURES.iter().chain(&media::VIDEOS).copied().collect();
                    if let Some(f) = rfd::FileDialog::new().add_filter(tr("Pictures and videos"), &kinds).pick_file() {
                        let shot = pick_shot(ui.ctx(), &f);
                        self.webcam = Some(Webcam { camera: None, live: None, failed: shot.is_none(), shot, looks: 0, leaving: None, story: true });
                        close = true;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled_ui(!text.trim().is_empty(), |ui| theme::primary_button(ui, tr("Share"), 120.0)).inner.clicked() {
                        match self.c.core.story_text(text, *on) {
                            Ok(()) => {
                                self.toast(tr("Story shared").into());
                                close = true;
                            }
                            Err(e) => self.toast(engine_text(&e)),
                        }
                    }
                    close |= theme::pill_button(ui, tr("Cancel"), false).clicked();
                });
            });
        });
        (close || r.should_close(), next)
    }

    pub(super) fn story_people(&mut self, ctx: &egui::Context, picks: &mut BTreeSet<String>) -> bool {
        let contacts = self.contacts();
        let mut close = false;
        let r = theme::modal(ctx, "story_people", 360.0, |ui| {
            ui.label(strong(tr("Who can see it"), 20.0));
            ui.add_space(8.0);
            self.pick_people(ui, &contacts, picks);
            ui.add_space(8.0);
            if theme::primary_button(ui, tr("Save"), 120.0).clicked() {
                self.c.core.hide_stories_from(contacts.iter().map(|c| c.0.clone()).filter(|c| !picks.contains(c)).collect());
                close = true;
            }
        });
        close || r.should_close()
    }
}
