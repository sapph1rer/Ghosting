//! A call in a group: a connection with each of the others, and everyone side by side.
use super::ring::{answer_ui, big_face, dock_top, dock_ui, knob, my_film, paint, pill_ui, DOCK, GLASS, GREEN, NIGHT};
use super::*;
use crate::rtc::{Rtc, Studio};
use crate::sound::Tone;
use engine::chat::{portion, LinkStep, Room};

pub(super) struct Table {
    chat: String,
    /// By connection. Before the microphone, so they end first.
    links: HashMap<String, Rtc>,
    pub(super) studio: Option<Studio>,
    pub(super) camera: Option<Camera>,
    /// When a picture from it was last sent.
    sent: Instant,
    /// What the others were last told about my picture: whether there is one, and whether it is a screen.
    pub(super) told: (bool, bool),
    pub(super) muted: bool,
    pub(super) small: bool,
    tone: Option<Tone>,
    /// By account.
    films: HashMap<String, egui::TextureHandle>,
    pub(super) mine: Option<egui::TextureHandle>,
}

impl Table {
    pub(super) fn mute(&mut self, on: bool) {
        self.muted = on;
        if let Some(s) = &self.studio {
            s.mute(on);
        }
    }

    /// The picture of one of the others; a screen first.
    pub(super) fn a_film(&self, r: &Room) -> Option<egui::TextureHandle> {
        self.films.iter().min_by_key(|(who, _)| (r.links.get(*who).is_none_or(|l| !l.their_screen), *who)).map(|(_, t)| t.clone())
    }

    /// The loudest of the others right now.
    pub(super) fn loud(&self) -> f32 {
        self.links.values().map(Rtc::loud).fold(0.0, f32::max)
    }
}

pub(super) fn state_text(r: &Room) -> String {
    match r.live {
        Some(since) => {
            let s = now().saturating_sub(since);
            format!("{}:{:02}", s / 60, s % 60)
        }
        None if r.links.is_empty() => tr("Calling…").into(),
        None => tr("Connecting…").into(),
    }
}

/// Places of one size for `n` people, as large as the shape allows.
fn grid(area: Rect, n: usize) -> Vec<Rect> {
    const GAP: f32 = 12.0;
    let fit = |cols: usize| {
        let rows = n.div_ceil(cols);
        let cell = vec2((area.width() - GAP * (cols - 1) as f32) / cols as f32, (area.height() - GAP * (rows - 1) as f32) / rows as f32);
        // Not too long in either direction: faces are cut off otherwise.
        vec2(cell.x.min(cell.y * 1.8), cell.y.min(cell.x * 1.3))
    };
    let cols = (1..=n).max_by(|a, b| fit(*a).x.min(fit(*a).y * 1.4).total_cmp(&fit(*b).x.min(fit(*b).y * 1.4))).unwrap_or(1);
    let (cell, rows) = (fit(cols), n.div_ceil(cols));
    let high = cell.y * rows as f32 + GAP * (rows - 1) as f32;
    (0..n).map(|i| {
        let row = i / cols;
        // The last row may have fewer; it stands in the middle.
        let here = if row + 1 == rows { n - row * cols } else { cols };
        let wide = cell.x * here as f32 + GAP * (here - 1) as f32;
        let x = area.center().x - wide / 2.0 + (i - row * cols) as f32 * (cell.x + GAP);
        Rect::from_min_size(egui::pos2(x, area.center().y - high / 2.0 + row as f32 * (cell.y + GAP)), cell)
    }).collect()
}

/// The same with somebody's screen as large as possible, and everyone else beside it, or below in a narrow window.
/// Returns that place first.
fn stage(area: Rect, others: usize) -> (Rect, Vec<Rect>) {
    const GAP: f32 = 12.0;
    let wide = area.width() > area.height() * 1.25;
    let room = if wide { area.height() } else { area.width() };
    let cell = ((room - GAP * (others - 1) as f32) / others as f32).min(if wide { 150.0 } else { 120.0 });
    let deep = if wide { (area.width() * 0.2).clamp(120.0, 210.0) } else { (area.height() * 0.2).clamp(80.0, 130.0) };
    let long = cell * others as f32 + GAP * (others - 1) as f32;
    if wide {
        let big = Rect::from_min_max(area.min, egui::pos2(area.right() - deep - GAP, area.bottom()));
        let y = area.center().y - long / 2.0;
        (big, (0..others).map(|i| Rect::from_min_size(egui::pos2(area.right() - deep, y + i as f32 * (cell + GAP)), vec2(deep, cell))).collect())
    } else {
        let big = Rect::from_min_max(area.min, egui::pos2(area.right(), area.bottom() - deep - GAP));
        let x = area.center().x - long / 2.0;
        (big, (0..others).map(|i| Rect::from_min_size(egui::pos2(x + i as f32 * (cell + GAP), area.bottom() - deep), vec2(cell, deep))).collect())
    }
}

/// The middle of a picture, in the shape of `at`.
pub(super) fn middle(size: Vec2, at: Rect) -> Rect {
    let (a, b) = (size.x / size.y, at.width() / at.height());
    let part = if a > b { vec2(b / a, 1.0) } else { vec2(1.0, a / b) };
    Rect::from_center_size(egui::pos2(0.5, 0.5), part)
}

impl Unlocked {
    pub(super) fn start_room(&mut self, id: &str, video: bool) {
        (self.sound, self.rec) = (None, None);
        if let Err(e) = self.c.core.start_room(id, video) {
            self.toast(engine_text(&e));
        }
    }

    /// Also while the window is hidden. Returns the group that just began to ring.
    pub fn tend_room(&mut self, ctx: &egui::Context) -> Option<String> {
        let Some(r) = self.c.core.room.clone() else {
            self.table = None; // closes the microphone and the camera
            self.c.room_setup(); // forgets the connections
            return None;
        };
        let mut new = None;
        if self.table.as_ref().is_none_or(|t| t.chat != r.chat) {
            self.table = Some(Table { chat: r.chat.clone(), links: HashMap::new(), studio: None, camera: None, sent: Instant::now(), told: (r.video, false), muted: false, small: false, tone: None, films: HashMap::new(), mine: None });
            new = r.ringing.then(|| r.chat.clone());
        }
        let table = self.table.as_mut()?;
        // It rings for me; or nobody has come yet.
        let want = if r.ringing { Some(true) } else if r.live.is_none() && r.links.is_empty() { Some(false) } else { None };
        if table.tone.as_ref().map(|t| t.incoming) != want {
            table.tone = want.and_then(Tone::start);
        }
        if r.ringing {
            return new;
        }
        if table.studio.is_none() {
            match Studio::open(ctx.clone()) {
                Ok(s) => table.studio = Some(s),
                Err(e) => {
                    self.c.core.end_room();
                    self.toast(engine_text(&e));
                    return None;
                }
            }
            if r.video {
                table.camera = Some(Camera::open(ctx.clone()));
            }
        }
        table.links.retain(|id, _| r.links.values().any(|l| l.id == *id));
        table.films.retain(|who, _| r.links.get(who).is_some_and(|l| l.their_camera));
        while let Some(s) = self.c.room_setup() {
            let (turn, studio) = (s.setup.turn, table.studio.as_ref().expect("open"));
            let server = libwebrtc::peer_connection_factory::IceServer { urls: turn.urls, username: turn.user, password: turn.pass };
            match Rtc::new(studio, Some(server), &s.setup.key, s.setup.offer, portion(r.links.len(), false).0) {
                Ok(rtc) => drop(table.links.insert(s.link, rtc)),
                Err(_) => self.c.core.room_failed(&s.link),
            }
        }
        let screen = self.share.is_some();
        let (bits, ..) = portion(r.links.len(), screen);
        for (who, l) in &r.links {
            let Some(rtc) = table.links.get_mut(&l.id) else { continue };
            rtc.send(table.studio.as_ref().expect("open"), screen, bits);
            let (sdp, up, failed, frame) = {
                let mut s = rtc.state.lock().unwrap();
                (s.sdp.take(), s.up, s.failed, s.frame.take())
            };
            if let Some(sdp) = sdp {
                self.c.core.room_sdp(&l.id, sdp);
            }
            if let Some(answer) = self.c.core.room.as_mut().and_then(|r| r.links.get_mut(who)).filter(|k| k.out && k.id == l.id).and_then(|k| k.theirs.take()) {
                rtc.answered(&answer);
            }
            if up {
                self.c.core.room_live(&l.id);
            }
            if let Some(f) = frame.filter(|_| l.their_camera) {
                match table.films.get_mut(who) {
                    Some(t) => t.set(f, Default::default()),
                    None => drop(table.films.insert(who.clone(), ctx.load_texture("their_film", f, Default::default()))),
                }
            }
            if failed {
                self.c.core.room_failed(&l.id);
            }
        }
        if let Some(cam) = &table.camera {
            let (frame, error) = {
                let mut s = cam.state.lock().unwrap();
                (s.frame.take(), s.error)
            };
            if let Some(mut f) = frame {
                let (_, side, rate) = portion(r.links.len(), false);
                if f.width() > side {
                    f = image::imageops::thumbnail(&f, side, side * f.height() / f.width());
                }
                if let Some(s) = table.studio.as_ref().filter(|_| table.sent.elapsed().as_millis() as u32 + 8 > 1000 / rate) {
                    table.sent = Instant::now();
                    s.show(f.width(), f.height(), f.as_raw());
                }
                paint(&mut table.mine, ctx, "my_film", egui::ColorImage::from_rgb([f.width() as usize, f.height() as usize], f.as_raw()));
            }
            if error {
                self.camera_off();
                self.toast(tr("No camera found, or another app is using it").into());
            }
        }
        None
    }

    pub(super) fn room_ui(&mut self, ctx: &egui::Context) {
        let (Some(r), Some(table)) = (self.c.core.room.clone(), &mut self.table) else { return };
        let (name, state) = (title(&self.c.core, &r.chat), state_text(&r));
        let whole = ctx.content_rect();
        let (mut end, mut take, mut camera, mut screen) = (false, None, false, false);
        let share = self.share.as_ref();
        // What the others see from me.
        let mine = share.map_or(table.mine.clone(), |s| s.film.clone());
        if !(table.small && !r.ringing) {
            egui::Area::new(egui::Id::unique("room")).order(egui::Order::Foreground).fixed_pos(whole.min).show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(whole.size(), Sense::click_and_drag()); // nothing below gets the clicks
                ui.multiply_opacity(theme::appear(ctx, egui::Id::unique(("room", &r.chat)), 0.25));
                ui.painter().rect_filled(rect, 0.0, NIGHT);
                if r.ringing {
                    let state = trf(if r.video { "%s started a video call" } else { "%s started a call" }, &[&self.c.core.name_of(&r.from)]);
                    big_face(ui, &mut self.pictures, &self.c.core, &r.chat, rect, (&name, &state), true);
                    pill_ui(ui, rect, None);
                    (end, take) = answer_ui(ui, rect, r.video);
                    return;
                }
                if r.links.is_empty() {
                    let state = if r.live.is_some() { tr("Waiting for others…") } else { &state };
                    big_face(ui, &mut self.pictures, &self.c.core, &r.chat, rect, (&name, state), true);
                    if let Some(t) = &mine {
                        my_film(ui, rect, t, share.is_some());
                    }
                    pill_ui(ui, rect, None);
                } else {
                    let area = Rect::from_min_max(rect.min + vec2(20.0, 76.0), egui::pos2(rect.right() - 20.0, dock_top(rect) - 16.0));
                    let me = self.c.core.me.clone().unwrap_or_default();
                    let mut people: Vec<(&String, Option<&engine::chat::Link>)> = r.links.iter().map(|(a, l)| (a, Some(l))).chain([(&me, None)]).collect();
                    // Whoever shows a screen comes first, and large.
                    let on_stage = people.iter().position(|(_, l)| l.is_some_and(|l| l.their_screen));
                    let places = match on_stage {
                        Some(i) => {
                            people[..=i].rotate_right(1);
                            let (big, small) = stage(area, people.len() - 1);
                            [vec![big], small].concat()
                        }
                        None => grid(area, people.len()),
                    };
                    for ((who, l), at) in people.iter().zip(places) {
                        // To its new place when someone comes or goes.
                        let [x, y, w, h] = [at.left(), at.top(), at.width(), at.height()].map(f32::round);
                        let to = |n: usize, v: f32| theme::glide(ctx, egui::Id::unique(("tile", *who, n)), v, 0.25);
                        let at = Rect::from_min_size(egui::pos2(to(0, x), to(1, y)), vec2(to(2, w), to(3, h)));
                        let g = ui.painter().with_clip_rect(rect);
                        g.rect_filled(at, 22, DOCK);
                        let film = if l.is_some() { table.films.get(*who) } else { mine.as_ref() };
                        let whole = l.map_or(share.is_some(), |l| l.their_screen);
                        if let Some(t) = film.filter(|_| whole) {
                            // Nothing of a screen is cut off.
                            let size = t.resolution_vec2();
                            let size = size * (at.width() / size.x).min(at.height() / size.y);
                            egui::Image::new(t).corner_radius(14).paint_at(ui, Rect::from_center_size(at.center(), size));
                        } else if let Some(t) = film {
                            let mut uv = middle(t.resolution_vec2(), at);
                            if l.is_none() {
                                (uv.min.x, uv.max.x) = (uv.max.x, uv.min.x);
                            }
                            egui::Image::new(t).uv(uv).corner_radius(22).paint_at(ui, at);
                        } else {
                            let size = (at.height().min(at.width()) * 0.42).min(120.0);
                            face(ui, &mut self.pictures, &self.c.core, who, Rect::from_center_size(at.center(), Vec2::splat(size)));
                        }
                        let live = l.is_none_or(|l| l.step == LinkStep::Live);
                        let label = if l.is_some() { self.c.core.name_of(who) } else { tr("You").into() };
                        let mut text = if live { label } else { format!("{label} · {}", tr("Connecting…")) };
                        if l.is_none() && table.muted {
                            text = format!("{} {text}", icon::MICROPHONE_SLASH);
                        }
                        let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(13.5), Color32::WHITE);
                        job.wrap = egui::text::TextWrapping::truncate_at_width((at.width() - 44.0).max(20.0));
                        let text = g.layout_job(job);
                        let low = Rect::from_min_size(egui::pos2(at.left() + 10.0, at.bottom() - 10.0 - 28.0), vec2(text.size().x + 24.0, 28.0));
                        g.rect_filled(low, 14, theme::alpha(NIGHT, 170));
                        g.galley(egui::pos2(low.left() + 12.0, low.center().y - text.size().y / 2.0), text, Color32::WHITE);
                    }
                    pill_ui(ui, rect, Some((&name, &state)));
                }
                let (mute, stop);
                [mute, camera, screen, stop] = dock_ui(ui, rect, table.muted, table.camera.is_some(), share.is_some());
                end = stop;
                if mute {
                    table.mute(!table.muted);
                }
                let at = Rect::from_min_size(rect.min + vec2(20.0, 20.0), Vec2::splat(40.0));
                table.small = knob(&mut ui.new_child(egui::UiBuilder::new().max_rect(at)), icon::CARET_DOWN, tr("Minimize"), 40.0, 1.0, (DOCK, Color32::WHITE)).1;
            });
        }
        let on = table.camera.is_some();
        if let Some(video) = take {
            self.c.core.take_room(video);
        } else if camera && on {
            self.camera_off();
        } else if camera {
            self.camera_on(ctx);
        } else if screen {
            self.share_button(ctx);
        } else if end {
            self.c.core.end_room();
        }
    }

    /// Above the messages of a group whose call I'm not in.
    pub(super) fn room_bar(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(k) = self.c.core.room_in(id).filter(|_| self.c.core.room.is_none()) else { return };
        let (video, who) = (k.video, k.who.keys().map(|a| self.c.core.name_of(a)).collect::<Vec<_>>());
        let full = who.len() >= engine::chat::MOST_IN_CALL;
        let mut join = false;
        egui::Panel::top("chat_call").show_separator_line(false).frame(Frame::new().inner_margin(Margin { left: 16, right: 16, top: 0, bottom: 6 })).show(ui, |ui| {
            Frame::new().fill(theme::of(ui).bubble).corner_radius(22).inner_margin(Margin { left: 14, right: 6, top: 5, bottom: 5 }).shadow(float()).show(ui, |ui| ui.horizontal(|ui| {
                ui.set_height(34.0);
                ui.label(RichText::new(if video { icon::VIDEO_CAMERA } else { icon::PHONE }).size(18.0).color(GREEN));
                ui.label(strong(tr("Call"), 14.5));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let fill = if full { GLASS } else { GREEN };
                    let b = egui::Button::new(RichText::new(tr(if full { "Full" } else { "Join" })).color(Color32::WHITE)).fill(fill).corner_radius(17).min_size(vec2(76.0, 34.0));
                    join = ui.add_enabled(!full, b).clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(who.join(", ")).small().color(theme::of(ui).muted)).truncate());
                    });
                });
            }));
        });
        if join {
            self.start_room(id, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_gets_a_place_of_the_same_size() {
        for area in [vec2(1000.0, 560.0), vec2(420.0, 700.0)] {
            let area = Rect::from_min_size(egui::pos2(20.0, 76.0), area);
            for n in 1..=engine::chat::MOST_IN_CALL {
                let v = grid(area, n);
                assert!(v.len() == n && v.iter().all(|r| area.expand(0.5).contains_rect(*r) && (r.size() - v[0].size()).length() < 0.5 && r.width() > 150.0));
                if n > 1 {
                    let (big, small) = stage(area, n - 1);
                    assert!(small.len() == n - 1 && small.iter().chain([&big]).all(|r| area.expand(0.5).contains_rect(*r) && r.width() >= 40.0 && r.height() >= 40.0));
                    assert!(small.iter().all(|r| !r.intersects(big)) && big.area() > area.area() * 0.6, "{n} {big:?}");
                    assert!((1..small.len()).all(|i| !small[i].shrink(1.0).intersects(small[i - 1])));
                }
                assert!((0..n).all(|i| (0..i).all(|j| !v[i].shrink(1.0).intersects(v[j]))));
            }
        }
        // Two next to each other in a wide window, one above the other in a narrow one.
        assert!(grid(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 560.0)), 2)[1].left() > 400.0);
        assert!(grid(Rect::from_min_size(egui::Pos2::ZERO, vec2(420.0, 700.0)), 2)[1].top() > 300.0);
        assert_eq!(middle(vec2(200.0, 100.0), Rect::from_min_size(egui::Pos2::ZERO, vec2(50.0, 50.0))).size(), vec2(0.5, 1.0));
    }
}
