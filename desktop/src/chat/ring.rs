//! A call on this computer: ringing, the screen for it, and handing sound and picture to WebRTC.
use super::*;
use crate::rtc::{Rtc, Studio, ALONE};
use crate::sound::Tone;
use engine::chat::{Call, Step};

pub(super) struct Ring {
    id: String,
    /// The connection before the microphone, so it ends first.
    rtc: Option<(Rtc, Studio)>,
    camera: Option<Camera>,
    /// What the other side was last told about my camera.
    told: bool,
    muted: bool,
    /// Shown as a bar on top, with the chats usable below.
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
        Ring { id: c.id.clone(), rtc: None, camera: None, told: c.out && c.video, muted: false, small: false, tone: None, their_film: None, my_film: None, haze: None, used: 0.0 }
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

/// Everything in one bar. Which were pressed: microphone, camera, hang up.
pub(super) fn dock_ui(ui: &mut egui::Ui, rect: Rect, muted: bool, camera: bool) -> [bool; 3] {
    let dock = Rect::from_center_size(egui::pos2(rect.center().x, dock_top(rect) + 36.0), vec2(10.0 + 52.0 + 8.0 + 52.0 + 8.0 + 83.2 + 10.0, 72.0));
    ui.painter().add(float().as_shape(dock, 36));
    ui.painter().rect_filled(dock, 36, DOCK);
    ui.scope_builder(egui::UiBuilder::new().max_rect(dock.shrink(10.0)).layout(Layout::left_to_right(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let look = |on: bool| if on { (Color32::WHITE, NIGHT) } else { (GLASS, Color32::WHITE) };
        [
            knob(ui, if muted { icon::MICROPHONE_SLASH } else { icon::MICROPHONE }, tr(if muted { "Mic on" } else { "Mic off" }), 52.0, 1.0, look(muted)).1,
            knob(ui, if camera { icon::VIDEO_CAMERA } else { icon::VIDEO_CAMERA_SLASH }, tr("Camera"), 52.0, 1.0, look(camera)).1,
            knob(ui, icon::PHONE_DISCONNECT, tr("Hang up"), 52.0, 1.6, (RED, Color32::WHITE)).1,
        ]
    })
    .inner
}

/// My own picture; mirrored, as people know themselves.
pub(super) fn my_film(ui: &mut egui::Ui, rect: Rect, t: &egui::TextureHandle) {
    let size = t.resolution_vec2() * (208.0 / t.resolution_vec2().x);
    // Beside the buttons, or above them where the window is narrow.
    let bottom = if rect.width() > 860.0 { rect.bottom() - 28.0 } else { dock_top(rect) - 16.0 };
    let at = Rect::from_min_size(egui::pos2(rect.right() - 28.0 - size.x, bottom - size.y), size);
    let uv = Rect::from_min_max(egui::pos2(1.0, 0.0), egui::pos2(0.0, 1.0));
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
        if let Some(s) = setup {
            let server = libwebrtc::peer_connection_factory::IceServer { urls: s.turn.urls, username: s.turn.user, password: s.turn.pass };
            match Studio::open(ctx.clone()).and_then(|m| Ok((Rtc::new(&m, Some(server), &s.key, s.offer, ALONE)?, m))) {
                Ok(r) => {
                    r.1.mute(ring.muted);
                    ring.rtc = Some(r);
                }
                Err(e) => {
                    self.c.core.call_failed();
                    self.toast(engine_text(&e));
                    return None;
                }
            }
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
        if let Some((rtc, _)) = &ring.rtc {
            let (sdp, up, failed, frame) = {
                let mut s = rtc.state.lock().unwrap();
                (s.sdp.take(), s.up, s.failed, s.frame.take())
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
                self.c.core.call_failed();
                return None;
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
                if let Some((_, studio)) = &ring.rtc {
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

    fn camera_on(&mut self, ctx: &egui::Context) {
        let Some(r) = &mut self.ring else { return };
        r.camera = Some(Camera::open(ctx.clone()));
        if !std::mem::replace(&mut r.told, true) {
            self.c.core.call_camera(true);
        }
    }

    pub(super) fn camera_off(&mut self) {
        let Some(r) = &mut self.ring else { return };
        (r.camera, r.my_film) = (None, None);
        if std::mem::replace(&mut r.told, false) {
            self.c.core.call_camera(false);
        }
    }

    /// The call made small, in a row of its own above everything: it covers no message and no button.
    pub(super) fn call_bar(&mut self, ui: &mut egui::Ui) {
        let core = &self.c.core;
        let (id, state) = match (&core.room, &core.call) {
            (Some(r), _) if !r.ringing && self.table.as_ref().is_some_and(|t| t.small) => (r.chat.clone(), super::room::state_text(r)),
            (None, Some(c)) if c.step != Step::Ringing && self.ring.as_ref().is_some_and(|r| r.small) => (c.peer.clone(), state_text(c)),
            _ => return,
        };
        let name = title(core, &id);
        let frame = Frame::new().fill(DOCK).inner_margin(Margin::symmetric(16, 0));
        let (open, stop) = egui::Panel::top("call_bar").exact_size(48.0).show_separator_line(false).frame(frame).show(ui, |ui| {
            let row = ui.interact(ui.max_rect().expand2(vec2(16.0, 0.0)), ui.scope_id().with("open"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {name}", tr("Open"))));
            let stop = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let stop = knob(ui, icon::PHONE_DISCONNECT, tr("Hang up"), 34.0, 1.0, (RED, Color32::WHITE)).1;
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (face, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                    chat_face(ui, &mut self.pictures, core, &id, face);
                    let time = RichText::new(state).size(13.5).color(theme::mix(GREEN, Color32::WHITE, 0.35));
                    let room = (ui.available_width() - 110.0).max(40.0);
                    ui.scope(|ui| {
                        ui.set_max_width(room);
                        ui.add(egui::Label::new(RichText::new(name.as_str()).font(theme::semibold(14.5)).color(Color32::WHITE)).truncate().selectable(false));
                    });
                    ui.add(egui::Label::new(time).selectable(false));
                });
                stop
            });
            (row.clicked(), stop.inner)
        }).inner;
        if stop {
            self.c.core.end_call();
            self.c.core.end_room();
        } else if open {
            if let Some(r) = &mut self.ring { r.small = false; }
            if let Some(t) = &mut self.table { t.small = false; }
        }
    }

    pub(super) fn call_ui(&mut self, ctx: &egui::Context) {
        let (Some(c), Some(ring)) = (self.c.core.call.clone(), &mut self.ring) else { return };
        let (name, state) = (title(&self.c.core, &c.peer), state_text(&c));
        let whole = ctx.content_rect();
        let (mut end, mut take, mut camera) = (false, None, false);
        if !(ring.small && c.step != Step::Ringing) {
            egui::Area::new(egui::Id::unique("call")).order(egui::Order::Foreground).fixed_pos(whole.min).show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(whole.size(), Sense::click_and_drag()); // nothing below gets the clicks
                ui.multiply_opacity(theme::appear(ctx, egui::Id::unique(("call", &c.id)), 0.25));
                let g = ui.painter().clone();
                let film = ring.their_film.as_ref().zip(ring.haze.as_ref());
                let ringing = c.step == Step::Ringing;
                // Over a picture the buttons go away until the mouse or a key is used.
                let idle = film.is_some() && ui.input(|i| i.pointer.time_since_last_movement() > 3.0 && i.time - ring.used > 3.0);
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
                    let wait = matches!(c.step, Step::Ringing | Step::Calling(_) | Step::Connecting);
                    big_face(ui, &mut self.pictures, &self.c.core, &c.peer, rect, (&name, &state), wait);
                }
                if let Some(t) = &ring.my_film {
                    my_film(ui, rect, t);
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
                [mute, camera, stop] = dock_ui(ui, rect, ring.muted, ring.camera.is_some());
                end = stop;
                if mute {
                    ring.muted = !ring.muted;
                    if let Some((_, studio)) = &ring.rtc {
                        studio.mute(ring.muted);
                    }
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
        } else if end {
            self.c.core.end_call();
        }
    }
}
