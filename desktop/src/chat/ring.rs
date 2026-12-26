//! A call on this computer: ringing, the screen for it, and handing sound and picture to WebRTC.
use super::*;
use crate::rtc::{Rtc, Studio, ALONE};
use crate::sound::Tone;
use engine::chat::{portion, Call, Step};

/// Without a connection for so long a new one is made. It may come back by itself, but by then a new one is as fast.
const DOWN: std::time::Duration = std::time::Duration::from_secs(5);

pub(super) struct Ring {
    id: String,
    /// The connection before the microphone, so it ends first. None: it broke, and the next one isn't there yet.
    rtc: Option<Rtc>,
    pub(super) studio: Option<Studio>,
    /// Which connection of the call that is, or the next one.
    round: u32,
    camera: Option<Camera>,
    /// What the other side was last told about my picture: whether there is one, and whether it is a screen.
    told: (bool, bool),
    muted: bool,
    /// Shown as a card below the list, while the chats are used.
    small: bool,
    tone: Option<Tone>,
    their_film: Option<egui::TextureHandle>,
    my_film: Option<egui::TextureHandle>,
    /// Behind their picture; see `haze`.
    haze: Option<egui::TextureHandle>,
    /// When a key or a button was last pressed.
    used: f64,
}

impl Ring {
    fn new(c: &Call) -> Self {
        Ring { id: c.id.clone(), rtc: None, studio: None, round: c.round, camera: None, told: (c.out && c.video, false), muted: false, small: false, tone: None, their_film: None, my_film: None, haze: None, used: 0.0 }
    }

    fn mute(&mut self, on: bool) {
        self.muted = on;
        if let Some(studio) = &self.studio {
            studio.mute(on);
        }
    }
}

pub(super) fn paint(tex: &mut Option<egui::TextureHandle>, ctx: &egui::Context, name: &str, img: egui::ColorImage) {
    match tex {
        Some(t) => t.set(img, Default::default()),
        None => *tex = Some(ctx.load_texture(name, img, Default::default())),
    }
}

fn state_text(c: &Call) -> String {
    match c.step {
        _ if c.lost.is_some() => tr("Reconnecting…").into(),
        Step::Ringing if c.video => tr("Incoming video call").into(),
        Step::Ringing => tr("Incoming call").into(),
        Step::Calling(false) => tr("Calling…").into(),
        Step::Calling(true) => tr("Ringing…").into(),
        Step::Connecting => tr("Connecting…").into(),
        Step::Live(since) => {
            let s = now().saturating_sub(since);
            format!("{}:{:02}", s / 60, s % 60)
        }
    }
}

/// A few colours of the picture. Stretched over the whole window they are a soft copy of it, behind what it leaves empty.
fn haze(img: &egui::ColorImage) -> egui::ColorImage {
    let ([w, h], [cols, rows]) = (img.resolution(), [12, 8]);
    let cell = |x: usize, y: usize| {
        let mut sum = [0u32; 3];
        for i in 0..64 {
            let at = img.pixels()[((y * 8 + i / 8) * h / (rows * 8)) * w + (x * 8 + i % 8) * w / (cols * 8)];
            sum[0] += at.r() as u32;
            sum[1] += at.g() as u32;
            sum[2] += at.b() as u32;
        }
        Color32::from_rgb((sum[0] / 64 * 2 / 5) as u8, (sum[1] / 64 * 2 / 5) as u8, (sum[2] / 64 * 2 / 5) as u8)
    };
    egui::ColorImage::new([cols, rows], (0..rows * cols).map(|i| cell(i % cols, i / cols)).collect())
}

/// A round button of the call screen, `wide` times as wide as it is high. Returns where it is and whether it was clicked.
pub(super) fn knob(ui: &mut egui::Ui, glyph: &str, label: &str, high: f32, wide: f32, (fill, ink): (Color32, Color32)) -> (Rect, bool) {
    let (rect, r) = ui.allocate_exact_size(vec2(high * wide, high), Sense::click());
    let hot = theme::fade(ui.ctx(), r.id.with("hot"), r.hovered() || r.has_focus(), 0.12);
    let down = theme::fade(ui.ctx(), r.id.with("down"), r.is_pointer_button_down_on(), 0.07);
    let at = rect.expand(1.5 * hot - 2.5 * down);
    ui.painter().rect_filled(at, at.height() / 2.0, theme::mix(fill, Color32::WHITE, 0.14 * hot));
    if r.has_focus() {
        ui.painter().rect_stroke(at.expand(3.0), at.height() / 2.0 + 3.0, egui::Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Outside);
    }
    theme::glyph(ui.painter(), rect.center(), glyph, high * 0.44, 1.0, ink);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    (rect, r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label).clicked())
}

pub(super) const NIGHT: Color32 = Color32::from_rgb(0x12, 0x14, 0x16);
pub(super) const DOCK: Color32 = Color32::from_rgb(0x1E, 0x21, 0x25);
pub(super) const RED: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
pub(super) const GREEN: Color32 = Color32::from_rgb(0x2F, 0xA8, 0x5C);

pub(super) const GLASS: Color32 = Color32::from_rgb(0x34, 0x38, 0x3E);

/// Whoever it is about, with rings around the face, which breathe while one waits.
pub(super) fn big_face(ui: &mut egui::Ui, pics: &mut Pictures, core: &Core, id: &str, rect: Rect, (name, state): (&str, &str), wait: bool) {
    let g = ui.painter().clone();
    let at = Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + (rect.height() * 0.36).max(190.0)), Vec2::splat(136.0));
    let time = ui.input(|i| i.time) as f32;
    for i in 0..3 {
        let breath = if wait { (time * 2.2 - i as f32 * 0.7).sin() * 0.5 + 0.5 } else { 0.0 };
        g.circle_filled(at.center(), 68.0 + 24.0 * (i + 1) as f32 + 7.0 * breath, Color32::from_white_alpha(7 + (6.0 * breath) as u8));
    }
    if wait {
        ui.ctx().request_repaint();
    }
    chat_face(ui, pics, core, id, at);
    g.text(at.center_bottom() + vec2(0.0, 104.0), Align2::CENTER_CENTER, name, theme::semibold(28.0), Color32::WHITE);
    g.text(at.center_bottom() + vec2(0.0, 138.0), Align2::CENTER_CENTER, state, FontId::proportional(16.0), Color32::from_white_alpha(170));
}

/// While it rings for me: (no, yes with or without the camera).
pub(super) fn answer_ui(ui: &mut egui::Ui, rect: Rect, video: bool) -> (bool, Option<bool>) {
    let g = ui.painter().clone();
    let mut place = |x: f32, glyph: &str, label: &str, fill: Color32| {
        let at = Rect::from_center_size(egui::pos2(rect.center().x + x, rect.bottom() - 104.0), Vec2::splat(72.0));
        if fill == GREEN {
            let t = (ui.input(|i| i.time) as f32 * 0.8).fract();
            g.circle_filled(at.center(), 36.0 + 20.0 * t, theme::alpha(GREEN, (110.0 * (1.0 - t)) as u8));
        }
        g.text(at.center_bottom() + vec2(0.0, 22.0), Align2::CENTER_CENTER, label, FontId::proportional(14.0), Color32::from_white_alpha(210));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(at));
        knob(&mut ui, glyph, label, 72.0, 1.0, (fill, Color32::WHITE)).1
    };
    let mut take = None;
    let end = place(if video { -130.0 } else { -84.0 }, icon::PHONE_DISCONNECT, tr("Decline"), RED);
    if video && place(0.0, icon::VIDEO_CAMERA_SLASH, tr("No camera"), GLASS) {
        take = Some(false);
    }
    if place(if video { 130.0 } else { 84.0 }, if video { icon::VIDEO_CAMERA } else { icon::PHONE }, tr("Answer"), GREEN) {
        take = Some(video);
    }
    (end, take)
}

/// Above: who it is, over a picture, or that nobody listens in.
pub(super) fn pill_ui(ui: &egui::Ui, rect: Rect, who: Option<(&str, &str)>) {
    let g = ui.painter();
    let lock = format!("{}  {}", icon::LOCK_SIMPLE, tr("End-to-end encrypted"));
    let lock = g.layout_no_wrap(lock, FontId::proportional(12.5), Color32::from_white_alpha(170));
    let who = who.map(|(name, state)| (g.layout_no_wrap(name.into(), theme::semibold(15.5), Color32::WHITE), g.layout_no_wrap(state.into(), FontId::proportional(14.5), Color32::from_white_alpha(190))));
    let wide = who.as_ref().map_or(lock.size().x, |(n, s)| n.size().x + 12.0 + s.size().x) + 36.0;
    let pill = Rect::from_center_size(rect.center_top() + vec2(0.0, 40.0), vec2(wide, 40.0));
    g.rect_filled(pill, 20, theme::alpha(DOCK, 225));
    if let Some((n, s)) = who {
        let x = pill.left() + 18.0 + n.size().x + 12.0;
        g.galley(egui::pos2(pill.left() + 18.0, pill.center().y - n.size().y / 2.0), n, Color32::WHITE);
        g.galley(egui::pos2(x, pill.center().y - s.size().y / 2.0), s, Color32::WHITE);
    } else {
        g.galley(pill.center() - lock.size() / 2.0, lock, Color32::WHITE);
    }
}

/// Where the bar with the buttons begins.
pub(super) fn dock_top(rect: Rect) -> f32 {
    rect.bottom() - 28.0 - 72.0
}

/// Everything in one bar. Which were pressed: microphone, camera, screen, hang up.
pub(super) fn dock_ui(ui: &mut egui::Ui, rect: Rect, muted: bool, camera: bool, screen: bool) -> [bool; 4] {
    let dock = Rect::from_center_size(egui::pos2(rect.center().x, dock_top(rect) + 36.0), vec2(10.0 + 3.0 * (52.0 + 8.0) + 83.2 + 10.0, 72.0));
    ui.painter().add(float().as_shape(dock, 36));
    ui.painter().rect_filled(dock, 36, DOCK);
    ui.scope_builder(egui::UiBuilder::new().max_rect(dock.shrink(10.0)).layout(Layout::left_to_right(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let look = |on: bool| if on { (Color32::WHITE, NIGHT) } else { (GLASS, Color32::WHITE) };
        [
            knob(ui, if muted { icon::MICROPHONE_SLASH } else { icon::MICROPHONE }, tr(if muted { "Mic on" } else { "Mic off" }), 52.0, 1.0, look(muted)).1,
            knob(ui, if camera { icon::VIDEO_CAMERA } else { icon::VIDEO_CAMERA_SLASH }, tr("Camera"), 52.0, 1.0, look(camera)).1,
            knob(ui, icon::MONITOR_ARROW_UP, tr(if screen { "Stop sharing" } else { "Share your screen" }), 52.0, 1.0, look(screen)).1,
            knob(ui, icon::PHONE_DISCONNECT, tr("Hang up"), 52.0, 1.6, (RED, Color32::WHITE)).1,
        ]
    })
    .inner
}

/// My own picture; a face is mirrored, as people know themselves.
pub(super) fn my_film(ui: &mut egui::Ui, rect: Rect, t: &egui::TextureHandle, screen: bool) {
    let size = t.resolution_vec2() * (208.0 / t.resolution_vec2().x);
    // Beside the buttons, or above them where the window is narrow.
    let bottom = if rect.width() > 860.0 { rect.bottom() - 28.0 } else { dock_top(rect) - 16.0 };
    let at = Rect::from_min_size(egui::pos2(rect.right() - 28.0 - size.x, bottom - size.y), size);
    let (left, right) = if screen { (0.0, 1.0) } else { (1.0, 0.0) };
    let uv = Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(right, 1.0));
    egui::Image::new(t).uv(uv).corner_radius(18).paint_at(ui, at);
    ui.painter().rect_stroke(at, 18, egui::Stroke::new(1.5, Color32::from_white_alpha(60)), egui::StrokeKind::Inside);
}

impl Unlocked {
    pub fn calling(&self) -> bool {
        self.c.core.busy()
    }

    pub(super) fn start_call(&mut self, id: &str, video: bool) {
        (self.sound, self.rec) = (None, None);
        if let Err(e) = self.c.core.start_call(id, video) {
            self.toast(engine_text(&e));
        }
    }

    /// Also while the window is hidden. Returns who just began to ring.
    pub fn tend_call(&mut self, ctx: &egui::Context) -> Option<String> {
        let Some(c) = self.c.core.call.clone() else {
            self.ring = None; // closes the microphone and the camera
            return None;
        };
        let mut new = None;
        if self.ring.as_ref().is_none_or(|r| r.id != c.id) {
            let ring = Ring::new(&c);
            new = (c.step == Step::Ringing).then(|| c.peer.clone());
            self.ring = Some(ring);
            if c.out && c.video {
                self.camera_on(ctx);
            }
        }
        let setup = self.c.call_setup();
        let ring = self.ring.as_mut()?;
        if std::mem::replace(&mut ring.round, c.round) != c.round {
            ring.rtc = None;
        }
        if let Some(s) = setup {
            let server = libwebrtc::peer_connection_factory::IceServer { urls: s.turn.urls, username: s.turn.user, password: s.turn.pass };
            let open = || -> Result<(), String> {
                if ring.studio.is_none() {
                    ring.studio = Some(Studio::open(ctx.clone())?);
                    ring.mute(ring.muted);
                }
                ring.rtc = Some(Rtc::new(ring.studio.as_ref().expect("just opened"), Some(server), &s.key, s.offer, ALONE)?);
                Ok(())
            };
            match open() {
                Ok(()) => {}
                Err(e) => {
                    self.c.core.call_failed();
                    self.toast(engine_text(&e));
                    return None;
                }
            }
        }
        let screen = self.share.is_some();
        if let (Some(rtc), Some(studio)) = (&mut ring.rtc, &ring.studio) {
            rtc.send(studio, screen, if screen { portion(1, true).0 } else { ALONE });
        }
        // It rings for me; or I hear that it rings there.
        let want = match c.step {
            Step::Ringing => Some(true),
            Step::Calling(true) => Some(false),
            _ => None,
        };
        if ring.tone.as_ref().map(|t| t.incoming) != want {
            ring.tone = want.and_then(Tone::start);
        }
        if let Some(rtc) = &ring.rtc {
            let (sdp, up, failed, frame, down) = {
                let mut s = rtc.state.lock().unwrap();
                (s.sdp.take(), s.up, s.failed, s.frame.take(), s.down)
            };
            if let Some(sdp) = sdp {
                self.c.core.call_sdp(sdp);
            }
            if let Some(answer) = self.c.core.call.as_mut().filter(|c| c.out).and_then(|c| c.theirs.take()) {
                rtc.answered(&answer);
            }
            if up {
                self.c.core.call_live();
            }
            if let Some(f) = frame {
                paint(&mut ring.haze, ctx, "haze", haze(&f));
                paint(&mut ring.their_film, ctx, "their_film", f);
            }
            if failed {
                ring.rtc = None;
                self.c.call_failed();
                return None;
            }
            if down.is_some_and(|t| t.elapsed() > DOWN) && self.c.call_lost() {
                ring.rtc = None;
            }
        }
        if !c.their_camera {
            ring.their_film = None;
        }
        if let Some(cam) = &ring.camera {
            let (frame, error) = {
                let mut s = cam.state.lock().unwrap();
                (s.frame.take(), s.error)
            };
            if let Some(mut f) = frame {
                if f.width() > 1280 {
                    f = image::imageops::thumbnail(&f, 1280, 1280 * f.height() / f.width());
                }
                if let Some(studio) = &ring.studio {
                    studio.show(f.width(), f.height(), f.as_raw());
                }
                paint(&mut ring.my_film, ctx, "my_film", egui::ColorImage::from_rgb([f.width() as usize, f.height() as usize], f.as_raw()));
            }
            if error {
                self.camera_off();
                self.toast(tr("No camera found, or another app is using it").into());
            }
        }
        new
    }

    pub(super) fn camera_on(&mut self, ctx: &egui::Context) {
        self.share = None; // one or the other
        if let Some(r) = &mut self.ring {
            r.camera = Some(Camera::open(ctx.clone()));
        } else if let Some(t) = &mut self.table {
            t.camera = Some(Camera::open(ctx.clone()));
        }
        self.tell_film();
    }

    pub(super) fn camera_off(&mut self) {
        if let Some(r) = &mut self.ring {
            (r.camera, r.my_film) = (None, None);
        }
        if let Some(t) = &mut self.table {
            (t.camera, t.mine) = (None, None);
        }
        self.tell_film();
    }

    /// The others show my picture only when they know of it.
    pub(super) fn tell_film(&mut self) {
        let screen = self.share.is_some();
        if let Some(r) = &mut self.ring {
            let now = (r.camera.is_some() || screen, screen);
            if std::mem::replace(&mut r.told, now) != now {
                self.c.core.call_camera(now.0, now.1);
            }
        }
        if let Some(t) = &mut self.table {
            let now = (t.camera.is_some() || screen, screen);
            if std::mem::replace(&mut t.told, now) != now {
                self.c.core.room_camera(now.0, now.1);
            }
        }
    }

    /// The call made small: a card below the list, where it covers no message. A click opens the call.
    pub(crate) fn call_card(&mut self, ui: &mut egui::Ui) {
        let core = &self.c.core;
        let (id, state, live, film, muted, loud) = match (&core.room, &core.call, &self.table, &self.ring) {
            (Some(r), _, Some(t), _) if t.small && !r.ringing => (r.chat.clone(), super::room::state_text(r), r.live.is_some(), t.a_film(r), t.muted, t.loud()),
            (None, Some(c), _, Some(r)) if r.small && c.step != Step::Ringing => {
                let loud = r.rtc.as_ref().map_or(0.0, |rtc| rtc.loud());
                (c.peer.clone(), state_text(c), matches!(c.step, Step::Live(_)) && c.lost.is_none(), r.their_film.clone(), r.muted, loud)
            }
            _ => return,
        };
        let name = title(core, &id);
        let ctx = ui.ctx().clone();
        let come = egui::Id::unique(("call_card", &id));
        let frame = Frame::new().fill(DOCK).corner_radius(20).stroke(egui::Stroke::new(1.0, Color32::from_white_alpha(20))).inner_margin(10).outer_margin(Margin { top: 10, ..Default::default() });
        let screen = self.share.is_some();
        let (open, mute, unshare, stop) = egui::Panel::bottom("call_card").resizable(false).show_separator_line(false).frame(frame).show(ui, |ui| {
            ui.multiply_opacity(theme::appear(&ctx, come, 0.25));
            let film = film.map(|t| (vec2(ui.available_width(), ui.available_width() * 9.0 / 16.0), t));
            let high = 48.0 + film.as_ref().map_or(0.0, |(size, _)| size.y + 10.0);
            // First, so that the buttons on it get their own clicks.
            let all = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), high));
            let open = ui.interact(all, ui.scope_id().with("open"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            open.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {name}", tr("Open"))));
            if let Some((size, t)) = &film {
                let (at, _) = ui.allocate_exact_size(*size, Sense::hover());
                egui::Image::new(t).uv(super::room::middle(t.resolution_vec2(), at)).corner_radius(12).paint_at(ui, at);
                ui.add_space(10.0 - ui.spacing().item_spacing.y);
            }
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
            let at = Rect::from_center_size(row.left_center() + vec2(24.0, 0.0), Vec2::splat(36.0));
            // The rings grow with the voice, and breathe until someone is there.
            let wave = if live { ctx.animate_value_with_time(come.with("loud"), (loud * 2.0).sqrt().min(1.0), 0.1) } else { (ui.input(|i| i.time) as f32 * 2.8).sin() * 0.3 + 0.4 };
            if film.is_none() {
                ctx.request_repaint_after(std::time::Duration::from_millis(if live { 60 } else { 16 }));
                ui.painter().circle_filled(at.center(), 20.0 + 7.0 * wave, theme::alpha(GREEN, 50));
                ui.painter().circle_filled(at.center(), 19.0 + 3.5 * wave, theme::alpha(GREEN, 90));
            }
            chat_face(ui, &mut self.pictures, &self.c.core, &id, at);
            let g = ui.painter();
            let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), theme::semibold(14.5), Color32::WHITE);
            job.wrap = egui::text::TextWrapping::truncate_at_width((row.width() - 58.0 - if screen { 132.0 } else { 88.0 }).max(20.0));
            let text = g.layout_job(job);
            g.galley(egui::pos2(row.left() + 56.0, row.center().y - 1.0 - text.size().y), text, Color32::WHITE);
            let ink = if live { theme::mix(GREEN, Color32::WHITE, 0.35) } else { Color32::from_white_alpha(170) };
            g.text(row.left_center() + vec2(56.0, 2.0), Align2::LEFT_TOP, &state, FontId::proportional(13.0), ink);
            let side = Rect::from_min_max(egui::pos2(row.right() - if screen { 124.0 } else { 80.0 }, row.top()), row.max);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(side).layout(Layout::left_to_right(Align::Center)));
            ui.spacing_mut().item_spacing.x = 8.0;
            let look = if muted { (Color32::WHITE, NIGHT) } else { (GLASS, Color32::WHITE) };
            let mute = knob(&mut ui, if muted { icon::MICROPHONE_SLASH } else { icon::MICROPHONE }, tr(if muted { "Mic on" } else { "Mic off" }), 36.0, 1.0, look).1;
            let unshare = screen && knob(&mut ui, icon::MONITOR_ARROW_UP, tr("Stop sharing"), 36.0, 1.0, (Color32::WHITE, NIGHT)).1;
            let stop = knob(&mut ui, icon::PHONE_DISCONNECT, tr("Hang up"), 36.0, 1.0, (RED, Color32::WHITE)).1;
            (open.clicked(), mute, unshare, stop)
        }).inner;
        if stop {
            self.c.core.end_call();
            self.c.core.end_room();
        } else if unshare {
            self.share_button(&ctx);
        } else if mute {
            if let Some(t) = self.table.as_mut().filter(|_| self.c.core.room.is_some()) {
                t.mute(!muted);
            } else if let Some(r) = &mut self.ring {
                r.mute(!muted);
            }
        } else if open {
            if let Some(r) = &mut self.ring {
                r.small = false;
            }
            if let Some(t) = &mut self.table {
                t.small = false;
            }
        }
    }

    pub(super) fn call_ui(&mut self, ctx: &egui::Context) {
        let (Some(c), Some(ring)) = (self.c.core.call.clone(), &mut self.ring) else { return };
        let (name, state) = (title(&self.c.core, &c.peer), state_text(&c));
        let whole = ctx.content_rect();
        let (mut end, mut take, mut camera, mut screen) = (false, None, false, false);
        if !(ring.small && c.step != Step::Ringing) {
            egui::Area::new(egui::Id::unique("call")).order(egui::Order::Foreground).fixed_pos(whole.min).show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(whole.size(), Sense::click_and_drag()); // nothing below gets the clicks
                ui.multiply_opacity(theme::appear(ctx, egui::Id::unique(("call", &c.id)), 0.25));
                let g = ui.painter().clone();
                let film = ring.their_film.as_ref().zip(ring.haze.as_ref());
                let ringing = c.step == Step::Ringing;
                // Over a picture the buttons go away until the mouse or a key is used.
                let idle = film.is_some() && c.lost.is_none() && ui.input(|i| i.pointer.time_since_last_movement() > 3.0 && i.time - ring.used > 3.0);
                if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::PointerButton { .. }))) {
                    ring.used = ui.input(|i| i.time);
                }
                let shown = theme::fade(ctx, egui::Id::unique("call_buttons"), !idle, 0.25);
                g.rect_filled(rect, 0.0, NIGHT);
                if let Some((t, haze)) = film {
                    egui::Image::new(haze).paint_at(ui, rect);
                    let size = t.resolution_vec2();
                    egui::Image::new(t).paint_at(ui, Rect::from_center_size(rect.center(), size * (rect.width() / size.x).min(rect.height() / size.y)));
                } else {
                    let wait = c.lost.is_some() || !matches!(c.step, Step::Live(_));
                    big_face(ui, &mut self.pictures, &self.c.core, &c.peer, rect, (&name, &state), wait);
                }
                let share = self.share.as_ref();
                if let Some(t) = share.map_or(ring.my_film.as_ref(), |s| s.film.as_ref()) {
                    my_film(ui, rect, t, share.is_some());
                }
                if shown < 0.02 {
                    return;
                }
                ui.multiply_opacity(shown);
                pill_ui(ui, rect, film.map(|_| (name.as_str(), state.as_str())));
                if ringing {
                    (end, take) = answer_ui(ui, rect, c.video);
                    return;
                }
                let (mute, stop);
                [mute, camera, screen, stop] = dock_ui(ui, rect, ring.muted, ring.camera.is_some(), share.is_some());
                end = stop;
                if mute {
                    ring.mute(!ring.muted);
                }
                let r = Rect::from_min_size(rect.min + vec2(20.0, 20.0), Vec2::splat(40.0));
                ring.small = knob(&mut ui.new_child(egui::UiBuilder::new().max_rect(r)), icon::CARET_DOWN, tr("Minimize"), 40.0, 1.0, (DOCK, Color32::WHITE)).1;
            });
        }
        if let Some(video) = take {
            self.c.core.take_call();
            if video {
                self.camera_on(ctx);
            }
        } else if camera {
            if self.ring.as_ref().is_some_and(|r| r.camera.is_some()) {
                self.camera_off();
            } else {
                self.camera_on(ctx);
            }
        } else if screen {
            self.share_button(ctx);
        } else if end {
            self.c.core.end_call();
        }
    }
}
