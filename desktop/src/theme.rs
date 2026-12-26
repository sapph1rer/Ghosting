//! The phone's look on a computer: the same palette, cards with settings rows, switches and pill buttons.

use eframe::egui::{
    self, vec2, Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2,
};

use std::sync::atomic::{AtomicU32, Ordering};

/// What the chosen look sets for the whole app: the strong colour by day (also the accent then), the strong colour
/// and the accent by night, then the text size of messages.
static DRESS: [AtomicU32; 4] = [AtomicU32::new(CHARCOAL), AtomicU32::new(GHOST), AtomicU32::new(GHOST), AtomicU32::new(TEXT as u32)];

/// The two of the logo: grey is dark by day, and light by night.
const CHARCOAL: u32 = 0x2B2F35;
const GHOST: u32 = 0xD2D4D6;

pub const TEXT: i32 = 15;
pub const CORNER: i32 = 17;
pub const TEXT_SIZES: std::ops::RangeInclusive<i32> = 12..=26;
pub const CORNERS: std::ops::RangeInclusive<i32> = 0..=24;

fn worn(i: usize) -> u32 {
    DRESS[i].load(Ordering::Relaxed)
}

pub fn message_size() -> f32 {
    worn(3) as f32
}

/// Put on the look everything shares.
pub fn dress(ctx: &egui::Context, look: &Look, text: i32) {
    let (day, night) = (look.skin(false), look.skin(true));
    let n = |c: Color32| u32::from_be_bytes([0, c.r(), c.g(), c.b()]);
    let new = [n(day.strong), n(night.strong), n(night.accent), text as u32];
    for (at, v) in DRESS.iter().zip(new) {
        at.store(v, Ordering::Relaxed);
    }
    visuals(ctx);
}
/// Badge of a muted chat.
pub const QUIET: Color32 = Color32::from_rgb(0x6B, 0x70, 0x76);
pub const GREEN: Color32 = Color32::from_rgb(0x2E, 0x9E, 0x5B);
pub const WARN: Color32 = Color32::from_rgb(230, 160, 60);

#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Color32,
    /// List panel, picker
    pub low: Color32,
    /// Rail
    pub mid: Color32,
    /// Fields, chips
    pub high: Color32,
    /// Behind the cards of settings and chat info
    pub page: Color32,
    pub card: Color32,
    /// Incoming bubbles and what floats over the wallpaper
    pub bubble: Color32,
    /// Filled buttons, badges, whatever is chosen; `on_strong` is for what stands on it.
    pub strong: Color32,
    pub on_strong: Color32,
    pub primary: Color32,
    pub on_primary: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub outline: Color32,
    pub error: Color32,
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn pal(dark: bool) -> Pal {
    if dark {
        Pal {
            bg: rgb(0x17191C),
            low: rgb(0x17191C),
            mid: rgb(0x0F1012),
            high: rgb(0x2B2E33),
            page: rgb(0x111214),
            card: rgb(0x202327),
            bubble: rgb(0x26292E),
            strong: rgb(worn(1)),
            on_strong: on(rgb(worn(1))),
            primary: rgb(worn(2)),
            on_primary: rgb(0x111214),
            text: rgb(0xF1F2F3),
            muted: rgb(0x9DA2A8),
            outline: rgb(0x82878E),
            error: rgb(0xFFB4AB),
        }
    } else {
        Pal {
            bg: rgb(0xFFFFFF),
            low: rgb(0xFFFFFF),
            mid: rgb(0xEBECEE),
            high: rgb(0xEBECEE),
            page: rgb(0xF2F3F4),
            card: rgb(0xFFFFFF),
            bubble: rgb(0xFFFFFF),
            strong: rgb(worn(0)),
            on_strong: on(rgb(worn(0))),
            primary: rgb(worn(0)),
            on_primary: rgb(0xFFFFFF),
            text: rgb(0x15171A),
            muted: rgb(0x666A70),
            outline: rgb(0x7E8288),
            error: rgb(0xBA1A1A),
        }
    }
}

/// What can be read on this colour.
pub fn on(c: Color32) -> Color32 {
    if luminance(c) > 0.3 { rgb(0x111214) } else { Color32::WHITE }
}

pub fn of(ui: &Ui) -> Pal {
    pal(ui.visuals().dark_mode)
}

/// `c` at opacity `a`, premultiplied the way egui blends.
pub fn alpha(c: Color32, a: u8) -> Color32 {
    let m = |x: u8| (x as u16 * a as u16 / 255) as u8;
    Color32::from_rgba_premultiplied(m(c.r()), m(c.g()), m(c.b()), a)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn strong(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(semibold(size))
}

/// Segoe UI with Mitr for Thai and Segoe UI Emoji (outlines only) for emoji; Phosphor icons.
pub fn setup(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut load = |file: &str| -> Option<String> {
        let bytes = std::fs::read(format!("C:\\Windows\\Fonts\\{file}")).ok()?;
        fonts.font_data.insert(file.into(), egui::FontData::from_owned(bytes).into());
        Some(file.to_string())
    };
    let ui_font = load("segoeui.ttf");
    let bold = load("seguisb.ttf").or_else(|| load("segoeuib.ttf"));
    let emoji = load("seguiemj.ttf");
    let mut thai = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), egui::FontData::from_static(bytes).into());
        name.to_string()
    };
    let mitr = thai("mitr", include_bytes!("../../assets/fonts/mitr_regular.ttf"));
    let mitr_bold = thai("mitr_bold", include_bytes!("../../assets/fonts/mitr_medium.ttf"));
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let base = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut prop: Vec<String> = ui_font.into_iter().chain(base.clone()).chain([mitr.clone()]).chain(emoji.clone()).collect();
    prop.dedup();
    fonts.families.insert(FontFamily::Proportional, prop.clone());
    let semi: Vec<String> = bold.into_iter().chain([mitr_bold]).chain(prop).collect();
    fonts.families.insert(FontFamily::Name("semibold".into()), semi);
    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    mono.extend([mitr].into_iter().chain(emoji));
    ctx.set_fonts(fonts);
    visuals(ctx);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 7.0);
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.animation_time = 0.2;
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.5));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.5));
        s.interaction.selectable_labels = false;
    });
}

fn visuals(ctx: &egui::Context) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let dark = theme == egui::Theme::Dark;
        let p = pal(dark);
        let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = p.bg;
        v.window_fill = if dark { p.high } else { p.card };
        v.extreme_bg_color = p.high;
        v.faint_bg_color = p.low;
        v.override_text_color = Some(p.text);
        v.weak_text_color = Some(p.muted);
        v.selection.bg_fill = alpha(p.strong, 110);
        v.selection.stroke = Stroke::new(1.0, p.primary);
        v.hyperlink_color = p.primary;
        v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 22, spread: 0, color: Color32::from_black_alpha(if dark { 110 } else { 45 }) };
        v.window_stroke = Stroke::NONE;
        v.window_corner_radius = CornerRadius::same(24);
        v.menu_corner_radius = CornerRadius::same(14);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(12);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, alpha(p.outline, 50));
        v.widgets.inactive.weak_bg_fill = p.high;
        v.widgets.inactive.bg_fill = mix(p.high, p.text, 0.22);
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.weak_bg_fill = alpha(p.text, 30);
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.weak_bg_fill = alpha(p.text, 46);
        v.widgets.open.weak_bg_fill = p.high;
        ctx.set_visuals_of(theme, v);
    }
}

// ---------- motion ----------

use eframe::egui::emath::{easing::cubic_out, TSTransform};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Off when Windows is told not to animate: everything is simply where it belongs.
pub static MOTION: AtomicBool = AtomicBool::new(true);

fn time(secs: f32) -> f32 {
    if MOTION.load(Relaxed) { secs } else { 0.0 }
}

/// Goes a little past the end and comes back, like the phone's springs.
pub fn spring(t: f32) -> f32 {
    let u = t - 1.0;
    1.0 + u * u * (2.6 * u + 1.6)
}

/// 0 to 1 while `on`, eased both ways.
pub fn fade(ctx: &egui::Context, id: egui::Id, on: bool, secs: f32) -> f32 {
    ctx.animate_bool_with_time_and_easing(id, on, time(secs), cubic_out)
}

/// The same with a spring: for sizes, not for colours.
pub fn bounce(ctx: &egui::Context, id: egui::Id, on: bool, secs: f32) -> f32 {
    ctx.animate_bool_with_time_and_easing(id, on, time(secs), spring).max(0.0)
}

/// Seconds since something was first drawn, up to `most`; starts over if it was away for a frame.
fn since(ctx: &egui::Context, id: egui::Id, most: f32) -> f32 {
    if !MOTION.load(Relaxed) {
        return most;
    }
    let (time, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let start = ctx.data_mut(|d| {
        let e = d.get_temp_mut_or(id.with("appear"), (time, frame));
        if frame > e.1 + 1 {
            e.0 = time;
        }
        e.1 = frame;
        e.0
    });
    let t = (time - start) as f32;
    if t < most {
        ctx.request_repaint();
    }
    t.clamp(0.0, most)
}

/// 0 to 1 from the moment something is first drawn.
pub fn appear(ctx: &egui::Context, id: egui::Id, secs: f32) -> f32 {
    cubic_out(since(ctx, id, secs) / secs)
}

/// The same with a spring, `wait` seconds later.
pub fn pop(ctx: &egui::Context, id: egui::Id, secs: f32, wait: f32) -> f32 {
    spring(((since(ctx, id, secs + wait) - wait) / secs).clamp(0.0, 1.0)).max(0.0)
}

/// Follows `to` like something with weight: starts and stops softly, and changes its mind without a jerk.
pub fn glide(ctx: &egui::Context, id: egui::Id, to: f32, secs: f32) -> f32 {
    if !MOTION.load(Relaxed) {
        return to;
    }
    let (dt, frame) = (ctx.input(|i| i.stable_dt).min(0.05), ctx.cumulative_frame_nr());
    let (x, v) = ctx.data_mut(|d| {
        let e = d.get_temp_mut_or(id.with("glide"), (to, 0.0_f32, frame));
        if frame > e.2 + 1 {
            *e = (to, 0.0, frame);
        } else if frame > e.2 {
            (e.0, e.1) = follow(e.0, e.1, to, 6.0 / secs, dt);
            e.2 = frame;
        }
        (e.0, e.1)
    });
    if x != to || v != 0.0 {
        ctx.request_repaint();
    }
    x
}

/// One step of a critically damped spring: where it is and how fast it goes.
fn follow(x: f32, v: f32, to: f32, w: f32, dt: f32) -> (f32, f32) {
    let (d, e) = (x - to, (-w * dt).exp());
    let c = v + w * d;
    let (nd, nv) = ((d + c * dt) * e, (v - w * c * dt) * e);
    if nd.abs() < 0.1 && nv.abs() < 4.0 { (to, 0.0) } else { (to + nd, nv) }
}

/// Where the drawing of `ui` is now; give it to `shift` to move what came after.
pub fn mark(ui: &Ui) -> usize {
    ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or(0, |l| l.next_idx().0))
}

/// Move what was drawn since `from`. Only the picture: clicks stay where things belong, and nothing leaves its frame.
pub fn shift(ui: &Ui, from: usize, t: TSTransform) {
    if t == TSTransform::IDENTITY {
        return;
    }
    let clip = ui.clip_rect();
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(ui.layer_id());
        for i in from..list.next_idx().0 {
            list.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                s.transform(t);
                s.clip_rect = s.clip_rect.intersect(clip);
            });
        }
    });
}

/// Bigger or smaller around a point.
pub fn scaled(at: Pos2, by: f32) -> TSTransform {
    TSTransform::new(at.to_vec2() * (1.0 - by), by)
}

/// Draw `add` fading in while it slides into place from `from`.
pub fn enter<R>(ui: &mut Ui, id: egui::Id, secs: f32, from: Vec2, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = appear(ui.ctx(), id, secs);
    let at = mark(ui);
    let r = ui.scope(|ui| {
        ui.multiply_opacity(t);
        add(ui)
    });
    shift(ui, at, TSTransform::from_translation(from * (1.0 - t)));
    r.inner
}

/// Draw `add` opening from nothing to its full height.
pub fn unfold<R>(ui: &mut Ui, id: egui::Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = appear(ui.ctx(), id, 0.2);
    let full: f32 = ui.data(|d| d.get_temp(id.with("height"))).unwrap_or(44.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), full * t), Sense::hover());
    let mut inside = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(rect.min, vec2(rect.width(), full))));
    inside.shrink_clip_rect(rect.expand2(vec2(8.0, 0.0)));
    inside.multiply_opacity(t);
    let r = add(&mut inside);
    let now = inside.min_rect().height();
    if (now - full).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id.with("height"), now));
        ui.ctx().request_repaint();
    }
    r
}

/// An icon at any size without a new set of letters for each one.
pub fn glyph(g: &egui::Painter, at: Pos2, icon: &str, size: f32, by: f32, color: Color32) {
    let galley = g.layout_no_wrap(icon.to_owned(), FontId::proportional(size), color);
    let mut shape = egui::Shape::galley(at - galley.size() / 2.0, galley, color);
    shape.transform(scaled(at, by));
    g.add(shape);
}

/// What a dialog looked like, for the moment after it closed.
#[derive(Clone)]
struct Leaving {
    id: egui::Id,
    frame: u64,
    time: f64,
    shapes: Vec<egui::epaint::ClippedShape>,
}

fn leaving() -> egui::Id {
    egui::Id::unique("leaving")
}

/// Closed dialogs fade away instead of vanishing. Once a frame, after the dialogs.
pub fn farewell(ctx: &egui::Context) {
    const SECS: f64 = 0.14;
    let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let mut all: Vec<Leaving> = ctx.data_mut(|d| d.remove_temp(leaving())).unwrap_or_default();
    all.retain(|l| l.frame == frame || (MOTION.load(Relaxed) && now - l.time < SECS));
    for l in all.iter().filter(|l| l.frame < frame) {
        let t = 1.0 - ((now - l.time) / SECS) as f32;
        let g = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, l.id.with("leaving")));
        for s in &l.shapes {
            let mut shape = s.shape.clone();
            egui::epaint::shape_transform::adjust_colors(&mut shape, move |c| *c = c.gamma_multiply(t));
            g.with_clip_rect(s.clip_rect).add(shape);
        }
        ctx.request_repaint();
    }
    if !all.is_empty() {
        ctx.data_mut(|d| d.insert_temp(leaving(), all));
    }
}

/// The app was locked: nothing of what was open stays behind.
pub fn forget_dialogs(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_temp::<Vec<Leaving>>(leaving()));
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

/// A dialog that fades and rises into place. The frame is ours, not egui's default window.
pub fn modal<R>(ctx: &egui::Context, name: &'static str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> egui::ModalResponse<R> {
    let p = pal(ctx.global_style().visuals.dark_mode);
    let id = egui::Id::unique(name);
    let t = appear(ctx, id, 0.18);
    let frame = Frame::new()
        .fill(if ctx.global_style().visuals.dark_mode { p.card } else { p.bg })
        .corner_radius(24)
        .inner_margin(Margin::same(24))
        .stroke(Stroke::new(1.0, alpha(p.outline, 40)))
        .shadow(egui::Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(90) });
    let area = egui::Modal::default_area(id).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO);
    let r = egui::Modal::new(id).area(area).frame(frame).backdrop_color(Color32::from_black_alpha((130.0 * t) as u8)).show(ctx, |ui| {
        ui.multiply_opacity(t);
        ui.set_width(width);
        add(ui)
    });
    let (whole, layer) = (ctx.content_rect(), r.response.layer_id);
    let grow = scaled(whole.center(), 0.92 + 0.08 * pop(ctx, id, 0.26, 0.0));
    let (time, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let shapes: Vec<_> = ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        // The first is the shade behind it, which stays as big as the window.
        for i in if grow == TSTransform::IDENTITY { 0..0 } else { 1..list.next_idx().0 } {
            list.mutate_shape(egui::layers::ShapeIdx(i), |s| s.transform(grow));
        }
        // A view-once photo is gone when it is closed, not a moment later.
        if name == "once" { vec![] } else { list.all_entries().cloned().collect() }
    });
    ctx.data_mut(|d| {
        let all = d.get_temp_mut_or_default::<Vec<Leaving>>(leaving());
        all.retain(|l| l.id != id);
        if !shapes.is_empty() {
            all.push(Leaving { id, frame, time, shapes });
        }
    });
    r
}

// ---------- widgets ----------

/// Beside the name of somebody the owner of Ghosting vouches for.
pub fn dev_tag(ui: &mut Ui) {
    let p = of(ui);
    let r = Frame::new().fill(p.primary).corner_radius(6).inner_margin(Margin::symmetric(5, 0)).show(ui, |ui| ui.label(RichText::new("dev").size(11.0).color(p.on_primary)));
    r.response.on_hover_text(crate::i18n::tr("On the Ghosting team, confirmed by its owner"));
}

/// A round 40px button holding a Phosphor icon.
pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str) -> Response {
    icon_toggle(ui, icon, tip, false)
}

pub fn icon_toggle(ui: &mut Ui, icon: &str, tip: &str, on: bool) -> Response {
    let p = of(ui);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    let hot = fade(ui.ctx(), resp.id.with("hot"), resp.hovered() || resp.has_focus(), 0.12);
    let sel = fade(ui.ctx(), resp.id.with("on"), on, 0.18);
    let down = fade(ui.ctx(), resp.id.with("down"), resp.is_pointer_button_down_on(), 0.08);
    let r = 20.0 - 2.0 * down;
    let chosen = bounce(ui.ctx(), resp.id.with("chosen"), on, 0.32);
    ui.painter().circle_filled(rect.center(), r * (0.8 + 0.2 * hot), alpha(p.text, (24.0 * hot * (1.0 - sel)) as u8));
    ui.painter().circle_filled(rect.center(), r * (0.7 + 0.3 * chosen), alpha(p.strong, (60.0 * sel) as u8));
    let color = mix(mix(p.muted, p.text, hot), p.primary, sel);
    glyph(ui.painter(), rect.center(), icon, 21.0, (1.0 + 0.06 * hot + 0.08 * chosen) * (1.0 - 0.16 * down), color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip)
}

/// Shared by the solid and the soft pill: eased hover, a slight press, focus ring.
fn pill(ui: &mut Ui, text: &str, font: FontId, min: Vec2, color: Color32, fill: Color32, hover: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = vec2((galley.size().x + 32.0).max(min.x), min.y);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hot = fade(ui.ctx(), resp.id.with("hot"), resp.hovered(), 0.12);
    let down = fade(ui.ctx(), resp.id.with("down"), resp.is_pointer_button_down_on(), 0.07);
    let r = rect.shrink(down * 1.5);
    ui.painter().rect_filled(r, r.height() / 2.0, mix(fill, hover, hot));
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), rect.height() / 2.0 + 2.0, Stroke::new(2.0, of(ui).primary), StrokeKind::Outside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn primary_button(ui: &mut Ui, text: &str, width: f32) -> Response {
    let p = of(ui);
    pill(ui, text, semibold(14.5), vec2(width, 42.0), p.on_strong, p.strong, mix(p.strong, Color32::WHITE, 0.14))
}

pub fn pill_button(ui: &mut Ui, text: &str, danger: bool) -> Response {
    let p = of(ui);
    let color = if danger { p.error } else { p.primary };
    pill(ui, text, semibold(14.0), vec2(72.0, 36.0), color, alpha(color, 26), alpha(color, 52))
}

/// A rounded single-line field like the phone's.
pub fn field(ui: &mut Ui, text: &mut String, hint: &str, password: bool, width: f32) -> Response {
    ui.add(
        egui::TextEdit::singleline(text)
            .password(password)
            .hint_text(hint)
            .desired_width(width)
            .margin(Margin::symmetric(14, 10)),
    )
}

pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let p = of(ui);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(48.0, 28.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, label));
    let t = fade(ui.ctx(), resp.id, *on, 0.18);
    ui.painter().rect_filled(rect, 14.0, mix(p.high, p.primary, t));
    if t < 1.0 || resp.has_focus() {
        ui.painter().rect_stroke(rect, 14.0, Stroke::new(1.5, mix(p.outline, p.primary, t)), StrokeKind::Inside);
    }
    let (go, down) = (bounce(ui.ctx(), resp.id.with("go"), *on, 0.3), fade(ui.ctx(), resp.id.with("down"), resp.is_pointer_button_down_on(), 0.1));
    let x = rect.left() + 14.0 + 20.0 * go;
    ui.painter().circle_filled(Pos2::new(x, rect.center().y), 7.0 + 3.0 * t + 1.5 * down, mix(p.outline, p.on_primary, t));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A card with a short title above and at most one line below.
pub fn section(ui: &mut Ui, title: Option<&str>, note: Option<&str>, add: impl FnOnce(&mut Ui)) {
    let p = of(ui);
    ui.add_space(14.0);
    let line = |ui: &mut Ui, t: RichText| {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.add(egui::Label::new(t).wrap());
        });
    };
    if let Some(t) = title {
        line(ui, strong(t, 13.0).color(p.primary));
        ui.add_space(2.0);
    }
    Frame::new().fill(p.card).corner_radius(18).inner_margin(Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 2.0;
        add(ui);
    });
    if let Some(t) = note {
        ui.add_space(2.0);
        line(ui, RichText::new(t).small().color(p.muted));
    }
}

/// Anything in a card that is not a row.
pub fn inset<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        add(ui)
    })
    .inner
}

fn row_text(ui: &Ui, rect: Rect, title: &str, sub: &str, color: Color32, right: f32) {
    let p = of(ui);
    let left = rect.left() + 56.0;
    let put = |t: &str, font: FontId, c: Color32, y: f32| {
        let mut job = egui::text::LayoutJob::simple_singleline(t.into(), font, c);
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - left - 10.0).max(20.0));
        let g = ui.painter().layout_job(job);
        ui.painter().galley(Pos2::new(left, y - g.size().y / 2.0), g, c);
    };
    let y = rect.center().y;
    put(title, FontId::proportional(15.0), color, if sub.is_empty() { y } else { y - 9.0 });
    if !sub.is_empty() {
        put(sub, FontId::proportional(12.5), p.muted, y + 10.0);
    }
}

/// One line of settings with a control `trailing_w` wide on the right.
pub fn row(ui: &mut Ui, glyph: &str, title: &str, sub: &str, trailing_w: f32, trailing: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::hover());
    ui.painter().text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::CENTER_CENTER, glyph, FontId::proportional(21.0), of(ui).muted);
    row_text(ui, rect, title, sub, of(ui).text, rect.right() - trailing_w - 10.0);
    let r = Rect::from_min_max(Pos2::new(rect.right() - trailing_w - 10.0, rect.top()), rect.right_bottom() - vec2(10.0, 0.0));
    trailing(&mut ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::right_to_left(Align::Center))));
}

/// One line you can press: the icon, the name, and on the right what it is set to.
pub fn nav_row(ui: &mut Ui, glyph: &str, title: &str, value: &str, on: bool, danger: bool) -> Response {
    let p = of(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    let hot = fade(ui.ctx(), resp.id.with("hot"), resp.hovered() || resp.has_focus(), 0.12);
    let sel = fade(ui.ctx(), resp.id.with("on"), on, 0.16);
    ui.painter().rect_filled(rect, 14.0, alpha(p.text, (16.0 * hot * (1.0 - sel)) as u8));
    ui.painter().rect_filled(rect, 14.0, alpha(of(ui).strong, (if ui.visuals().dark_mode { 70.0 } else { 34.0 } * sel) as u8));
    let (at, down) = (mark(ui), fade(ui.ctx(), resp.id.with("down"), resp.is_pointer_button_down_on(), 0.08));
    ui.painter().text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::CENTER_CENTER, glyph, FontId::proportional(21.0), if danger { p.error } else { mix(p.muted, p.text, sel.max(hot)) });
    shift(ui, at, scaled(rect.left_center() + vec2(26.0, 0.0), 1.0 + 0.07 * hot - 0.14 * down));
    let mut right = rect.right() - 12.0;
    if !value.is_empty() {
        let mut job = egui::text::LayoutJob::simple_singleline(value.into(), FontId::proportional(13.5), p.primary);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() * 0.4);
        let g = ui.painter().layout_job(job);
        right -= g.size().x;
        ui.painter().galley(Pos2::new(right, rect.center().y - g.size().y / 2.0), g, p.primary);
    }
    row_text(ui, rect, title, "", if danger { p.error } else { p.text }, right);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{title} {value}")));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A square button with its name below the icon.
pub fn quick(ui: &mut Ui, glyph: &str, label: &str, on: bool, width: f32) -> Response {
    let p = of(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 58.0), Sense::click());
    let hot = fade(ui.ctx(), resp.id.with("hot"), resp.hovered() || resp.has_focus(), 0.12);
    let down = fade(ui.ctx(), resp.id.with("down"), resp.is_pointer_button_down_on(), 0.07);
    let sel = fade(ui.ctx(), resp.id.with("on"), on, 0.16);
    let r = rect.shrink(1.5 * down);
    ui.painter().rect_filled(r, 16.0, mix(mix(p.card, p.primary, 0.08 * hot), p.primary, 0.2 * sel));
    ui.painter().text(r.center_top() + vec2(0.0, 21.0), egui::Align2::CENTER_CENTER, glyph, FontId::proportional(21.0), p.primary);
    let mut job = egui::text::LayoutJob::simple_singleline(label.into(), FontId::proportional(12.0), p.primary);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width - 8.0);
    let g = ui.painter().layout_job(job);
    ui.painter().galley(r.center_top() + vec2(-g.size().x / 2.0, 43.0 - g.size().y / 2.0), g, p.primary);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A folder of the chat list, with how many chats in it have something new.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, String)]) {
    let p = of(ui);
    let font = FontId::proportional(14.0);
    let widths: Vec<f32> = options.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.clone(), font.clone(), p.text).size().x + 18.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0;
    // Fill the row evenly when there is room, like the phone; keep each label whole when there isn't.
    let extra = ((ui.available_width().min(600.0) - total) / options.len() as f32).max(0.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(total + extra * options.len() as f32, 40.0), Sense::hover());
    ui.painter().rect_filled(rect, 20.0, p.high);
    let mut x = rect.left() + 4.0;
    let cells: Vec<Rect> = widths
        .iter()
        .map(|w| {
            let r = Rect::from_min_size(Pos2::new(x, rect.top() + 4.0), vec2(w + extra, 32.0));
            x = r.right();
            r
        })
        .collect();
    if let Some(i) = options.iter().position(|(v, _)| *v == *value) {
        if ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<usize>(resp.id), i)) != i {
            ui.scroll_to_rect(cells[i], None);
        }
        let move_to = |k: &str, to: f32| glide(ui.ctx(), resp.id.with(k), to, 0.24);
        let thumb = Rect::from_x_y_ranges(move_to("l", cells[i].left() - rect.left()) + rect.left()..=move_to("r", cells[i].right() - rect.left()) + rect.left(), cells[i].y_range());
        ui.painter().rect_filled(thumb, 16.0, mix(p.high, p.primary, 0.22));
    }
    for (i, (v, label)) in options.iter().enumerate() {
        let r = ui.interact(cells[i], resp.id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.clicked() {
            *value = *v;
        }
        let on = fade(ui.ctx(), r.id.with("on"), *value == *v, 0.16);
        if r.has_focus() {
            ui.painter().rect_stroke(cells[i], 16.0, Stroke::new(2.0, p.primary), StrokeKind::Outside);
        }
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, *value == *v, label));
        ui.painter().text(cells[i].center(), egui::Align2::CENTER_CENTER, label, font.clone(), mix(p.muted, p.primary, on));
    }
    ui.add_space(6.0);
}

/// Two related colours per person, always the same ones.
const AVATARS: [u32; 10] = [0x2C5FD0, 0x6A45C4, 0xBF4377, 0xCB5230, 0xA8700F, 0x3A8E48, 0x1E857B, 0x2478A8, 0x566478, 0x9345A8];

pub fn face(painter: &egui::Painter, rect: Rect, name: &str, group: bool) {
    let size = rect.width();
    painter.circle_filled(rect.center(), size / 2.0, rgb(color_of(name)));
    let text = if group {
        egui_phosphor::regular::USERS.to_string()
    } else {
        name.chars().next().unwrap_or('?').to_uppercase().to_string()
    };
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, semibold(size * 0.44), Color32::WHITE);
}

/// What can still be looked at once or twice stands out in this.
pub const ONCE: Color32 = rgb(0xC63BC9);

/// Half a ring, half dots, and how many looks are left inside; none left: a tick.
pub fn look_ring(g: &egui::Painter, c: Pos2, r: f32, left: u8, color: Color32) {
    let w = r * 0.18;
    let at = |deg: f32| c + Vec2::angled(deg.to_radians()) * (r - w / 2.0);
    g.add(egui::Shape::line((0..=36).map(|i| at(90.0 + 5.0 * i as f32)).collect(), Stroke::new(w, color)));
    for end in [90.0, 270.0] {
        g.circle_filled(at(end), w / 2.0, color);
    }
    for deg in [-60.0, -30.0, 0.0, 30.0, 60.0] {
        g.circle_filled(at(deg), w * 0.6, color);
    }
    let (text, font) = if left > 0 { (left.to_string(), semibold(r)) } else { (egui_phosphor::regular::CHECK.to_string(), FontId::proportional(r)) };
    g.text(c, egui::Align2::CENTER_CENTER, text, font, color);
}

/// How often what is about to be sent can be looked at: 0 as often as they like, 1 or 2. A click goes to the next.
pub fn looks_button(ui: &mut Ui, looks: &mut u8, tip: &str) {
    let p = of(ui);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::click());
    if resp.clicked() {
        *looks = (*looks + 1) % 3;
    }
    let hot = fade(ui.ctx(), resp.id.with("hot"), resp.hovered() || resp.has_focus(), 0.12);
    let on = fade(ui.ctx(), resp.id.with("on"), *looks > 0, 0.18);
    let down = fade(ui.ctx(), resp.id.with("down"), resp.is_pointer_button_down_on(), 0.08);
    ui.painter().circle_filled(rect.center(), 21.0 - down, mix(mix(p.high, p.text, 0.08 * hot), ONCE, 0.16 * on));
    look_ring(ui.painter(), rect.center(), 14.0 - down, (*looks).max(1), mix(p.muted, ONCE, on));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
}

/// The outline as a fan with a soft edge.
fn soft_fan(m: &mut egui::Mesh, half: f32, center: Pos2, edge: &[(Pos2, Vec2)], closed: bool, color: Color32) {
    let base = m.vertices.len() as u32;
    m.colored_vertex(center, color);
    for (at, normal) in edge {
        m.colored_vertex(*at - *normal * half, color);
        m.colored_vertex(*at + *normal * half, Color32::TRANSPARENT);
    }
    let n = edge.len() as u32;
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b) = (base + 1 + 2 * i, base + 1 + 2 * ((i + 1) % n));
        m.add_triangle(base, a, b);
        m.add_triangle(a, a + 1, b);
        m.add_triangle(b, a + 1, b + 1);
    }
}

/// A chat bubble. `first`/`last` of a run get round corners, the last one a tail on the side of whoever wrote it.
pub fn bubble(g: &egui::Painter, r: Rect, mine: bool, first: bool, last: bool, color: Color32, corner: f32) -> egui::Shape {
    use std::f32::consts::{FRAC_PI_2, PI};
    let big = corner.min(r.height() / 2.0);
    let (above, below) = (if first { big } else { big.min(5.0) }, if last { 0.0 } else { big.min(5.0) });
    let [nw, ne, se, sw] = if mine { [big, above, below, big] } else { [above, big, big, below] };
    let mut edge = Vec::with_capacity(36);
    for (c, rad, from) in [
        (r.left_top() + vec2(nw, nw), nw, PI),
        (r.right_top() + vec2(-ne, ne), ne, -FRAC_PI_2),
        (r.right_bottom() - vec2(se, se), se, 0.0),
        (r.left_bottom() + vec2(sw, -sw), sw, FRAC_PI_2),
    ] {
        for k in 0..=8 {
            let dir = Vec2::angled(from + k as f32 / 8.0 * FRAC_PI_2);
            edge.push((c + rad * dir, dir));
        }
    }
    let half = 0.5 / g.ctx().pixels_per_point();
    let mut m = egui::Mesh::default();
    soft_fan(&mut m, half, r.center(), &edge, true, color);
    if last {
        let (corner, out) = if mine { (r.right_bottom(), 1.0) } else { (r.left_bottom(), -1.0) };
        let tall = 14.0_f32.min(r.height() / 2.0);
        let mut edge = vec![(corner - vec2(0.0, tall), vec2(out, 0.0))];
        for k in 1..=8 {
            // Bends outwards as it goes down.
            let t = k as f32 / 8.0;
            edge.push((corner + vec2(out * 7.0 * t * t * t, -tall * (1.0 - t)), vec2(out, -1.2 * t).normalized()));
        }
        edge.push((corner + vec2(out * 7.0, 0.0), vec2(0.0, 1.0)));
        edge.push((corner - vec2(out * 4.0, 0.0), vec2(0.0, 1.0)));
        soft_fan(&mut m, half, corner - vec2(out * 4.0, 2.0), &edge, false, color);
    }
    m.into()
}

/// Little drawings behind the messages. The names are what the phone writes too.
macro_rules! patterns {
    ($($id:ident $label:literal [$($icon:ident)*])*) => {
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum Pattern { $($id),* }
        impl Pattern {
            pub const ALL: &'static [Pattern] = &[$(Pattern::$id),*];
            pub fn label(self) -> &'static str { match self { $(Pattern::$id => $label),* } }
            fn icons(self) -> &'static [&'static str] { match self { $(Pattern::$id => &[$(egui_phosphor::regular::$icon),*]),* } }
        }
    };
}

patterns! {
    None "None" []
    Ghosting "Ghosting" [LOCK_SIMPLE SMILEY STAR CHAT_CIRCLE KEY HEART PAW_PRINT CLOUD MUSIC_NOTE ROCKET COFFEE MOON CAMERA]
    Nature "Nature" [LEAF TREE FLOWER SUN DROP TREE_EVERGREEN FLOWER_LOTUS PLANT CLOUD]
    Space "Space" [ROCKET MOON STAR PLANET SPARKLE GLOBE_HEMISPHERE_WEST MOON_STARS SHOOTING_STAR]
    Love "Love" [HEART CAKE GIFT FLOWER SMILEY HAND_HEART CONFETTI]
    Food "Food" [COFFEE PIZZA ICE_CREAM HAMBURGER BOWL_FOOD COOKIE BREAD POPCORN]
    Travel "Travel" [AIRPLANE_TILT SUITCASE MAP_TRIFOLD TRAIN CAMERA COMPASS PERSON_SIMPLE_HIKE BICYCLE MOUNTAINS]
    Sea "Sea" [SAILBOAT UMBRELLA DROP ANCHOR WAVES FISH SUN SWIMMING_POOL]
    Music "Music" [MUSIC_NOTE HEADPHONES PIANO_KEYS MICROPHONE VINYL_RECORD WAVEFORM RADIO]
    Games "Games" [GAME_CONTROLLER PUZZLE_PIECE DICE_FIVE SOCCER_BALL TROPHY ROBOT SWORD BASKETBALL]
    Animals "Animals" [PAW_PRINT RABBIT BIRD BUG BUTTERFLY FISH CAT DOG]
    School "School" [FLASK CALCULATOR BOOK_OPEN PENCIL_SIMPLE LIGHTBULB GRADUATION_CAP MICROSCOPE BRAIN]
}

/// Ready-made looks: the background and my bubbles, by day and by night. The phone has the same ones.
pub struct Preset {
    pub label: &'static str,
    back: u32,
    night: u32,
    mine: u32,
    mine_night: u32,
    pattern: Pattern,
}

const fn preset(label: &'static str, back: u32, night: u32, mine: u32, mine_night: u32, pattern: Pattern) -> Preset {
    Preset { label, back, night, mine, mine_night, pattern }
}

pub const PRESETS: [Preset; 12] = [
    preset("Classic", 0xE2E4E7, 0x0E0F11, CHARCOAL, 0x4A4F56, Pattern::Ghosting),
    preset("Mint", 0xD2EBDD, 0x11201A, 0x1C7C50, 0x27664A, Pattern::Nature),
    preset("Lavender", 0xE3DCF6, 0x1B1828, 0x6A4FD0, 0x54459E, Pattern::Space),
    preset("Rose", 0xF9DDE5, 0x25161C, 0xC23A6B, 0x8E3556, Pattern::Love),
    preset("Peach", 0xFCE3D1, 0x251A12, 0xB4550F, 0x86482A, Pattern::Food),
    preset("Sand", 0xEFE6D2, 0x201C14, 0x836419, 0x695627, Pattern::Travel),
    preset("Ocean", 0xCBE8EE, 0x0F2025, 0x0E7486, 0x1D5F6E, Pattern::Sea),
    preset("Lemon", 0xF6F1C6, 0x21200F, 0x756A0A, 0x5F5920, Pattern::Music),
    preset("Cherry", 0xF7D9D6, 0x251413, 0xBF3B32, 0x8B3631, Pattern::Animals),
    preset("Midnight", 0xDFE3FA, 0x0D0F1E, 0x4A5CD0, 0x38459B, Pattern::Space),
    preset("Blue", 0xD5E4F1, 0x131C26, 0x1B78CC, 0x2B5F92, Pattern::Games),
    preset("Plain", 0xFFFFFF, 0x111214, CHARCOAL, 0x4A4F56, Pattern::None),
];

/// Besides a hue (0 to 359): the theme's own colour, grey (white behind the messages), black.
pub const OWN: i32 = -1;
pub const GREY: i32 = 360;
pub const BLACK: i32 = 361;

fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(f(0.0), f(8.0), f(4.0))
}

fn luminance(c: Color32) -> f32 {
    let c = egui::Rgba::from(c);
    0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A bubble in this hue, just dark enough for white text.
pub fn bubble_of(hue: i32, dark: bool) -> Color32 {
    let s = if hue >= GREY { 0.1 } else if dark { 0.45 } else { 0.68 };
    let mut l = if dark { 0.38 } else { 0.52 };
    while contrast(hsl((hue % 360) as f32, s, l), Color32::WHITE) < if dark { 6.5 } else { 4.6 } {
        l -= 0.01;
    }
    hsl((hue % 360) as f32, s, l)
}

pub fn back_of(hue: i32, dark: bool) -> Color32 {
    match hue {
        GREY if dark => rgb(0x1D1F23),
        GREY => Color32::WHITE,
        BLACK => Color32::BLACK,
        _ if dark => hsl(hue as f32, 0.3, 0.1),
        _ => hsl(hue as f32, 0.55, 0.9),
    }
}

/// The colours a look comes down to. `on(strong)` can be read on `strong`; `mine` carries white text; `accent` is for text and icons on the page.
#[derive(Clone, Copy)]
pub struct Skin {
    pub back: Color32,
    ink: Color32,
    pub strong: Color32,
    pub mine: Color32,
    pub theirs: Color32,
    pub accent: Color32,
}

/// How chats look. Kept as text: the common one in the preferences, one chat's own inside the encrypted profile.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub preset: usize,
    pub bubble: i32,
    pub back: i32,
    pub pattern: Option<Pattern>,
    pub strength: i32,
    pub photo: bool,
    pub blur: bool,
    pub dim: i32,
}

impl Default for Look {
    fn default() -> Self {
        Look { preset: 0, bubble: OWN, back: OWN, pattern: None, strength: 50, photo: false, blur: false, dim: 20 }
    }
}

impl Look {
    pub fn drawn(&self) -> Pattern {
        self.pattern.unwrap_or(PRESETS[self.preset].pattern)
    }

    pub fn encode(&self) -> String {
        let pattern = self.pattern.map_or(String::new(), |p| p.label().to_uppercase());
        format!("{},{},{},{pattern},{},{},{},{}", PRESETS[self.preset].label.to_uppercase(), self.bubble, self.back, self.strength, self.photo as u8, self.blur as u8, self.dim)
    }

    pub fn parse(s: &str) -> Option<Look> {
        let p: Vec<&str> = s.split(',').collect();
        let preset = PRESETS.iter().position(|x| x.label.to_uppercase() == p[0])?;
        let n = |i: usize, or: i32, max: i32| p.get(i).and_then(|v| v.parse().ok()).filter(|v| (or.min(0)..=max).contains(v)).unwrap_or(or);
        Some(Look {
            preset,
            bubble: n(1, OWN, GREY),
            back: n(2, OWN, BLACK),
            pattern: Pattern::ALL.iter().copied().find(|x| Some(x.label().to_uppercase().as_str()) == p.get(3).copied()),
            strength: n(4, 50, 100),
            photo: n(5, 0, 1) == 1,
            blur: n(6, 0, 1) == 1,
            dim: n(7, 20, 80),
        })
    }

    pub fn skin(&self, dark: bool) -> Skin {
        let own = &PRESETS[self.preset];
        let strong = if self.bubble == OWN { rgb(own.mine) } else { bubble_of(self.bubble, false) };
        let mine = match (dark, self.bubble) {
            (false, _) => strong,
            (true, OWN) => rgb(own.mine_night),
            (true, hue) => bubble_of(hue, true),
        };
        let back = if self.back != OWN { back_of(self.back, dark) } else { rgb(if dark { own.night } else { own.back }) };
        let theirs = if dark {
            mix(if self.photo { rgb(0x17191C) } else { back }, Color32::WHITE, 0.13)
        } else if !self.photo && luminance(back) > 0.93 {
            rgb(0xEBECEE)
        } else {
            Color32::WHITE
        };
        // Dark grey would not be seen on a dark page.
        let grey = strong.r().abs_diff(strong.b()) < 25 && strong.r().abs_diff(strong.g()) < 25;
        let strong = if dark && grey { rgb(GHOST) } else { strong };
        let ink = mix(mine, if luminance(back) < 0.2 { Color32::WHITE } else { Color32::BLACK }, 0.35);
        Skin { back, ink, strong, mine, theirs, accent: if dark && !grey { mix(strong, Color32::WHITE, 0.5) } else { strong } }
    }
}

/// The chat background: one colour with small drawings on it, or my own picture.
pub fn wallpaper(g: &egui::Painter, r: Rect, dark: bool, look: &Look, photo: Option<&egui::TextureHandle>, scale: f32) {
    let skin = look.skin(dark);
    let g = g.with_clip_rect(r.intersect(g.clip_rect()));
    g.rect_filled(r, 0.0, skin.back);
    if let Some(t) = photo.filter(|_| look.photo) {
        // Fills the window; what doesn't fit is cut off evenly.
        let size = t.resolution_vec2();
        let shown = r.size() / (size * (r.width() / size.x).max(r.height() / size.y));
        g.image(t.id(), r, Rect::from_center_size(Pos2::new(0.5, 0.5), shown), Color32::WHITE);
        g.rect_filled(r, 0.0, Color32::from_black_alpha((look.dim * 255 / 100) as u8));
        return;
    }
    let icons = look.drawn().icons();
    if icons.is_empty() || look.strength == 0 {
        return;
    }
    let ink = alpha(skin.ink, (look.strength as f32 * 2.55 * if dark { 0.26 } else { 0.34 }) as u8);
    let drawn: Vec<_> = icons.iter().map(|t| g.layout_no_wrap(t.to_string(), FontId::proportional(25.0 * scale), ink)).collect();
    let step = 52.0 * scale;
    let (rows, cols) = ((r.height() / step) as i32 + 2, (r.width() / step) as i32 + 2);
    let mut n = 0;
    for row in 0..rows {
        for col in -1..cols {
            // Every other row is shifted, and nothing stands quite straight.
            let nudge = vec2((n * 7 % 11 - 5) as f32, (n * 5 % 13 - 6) as f32) * scale;
            let at = r.min + vec2(col as f32 * step + (row % 2) as f32 * step / 2.0, row as f32 * step) + nudge;
            let glyph = drawn[(n * 5 + row) as usize % drawn.len()].clone();
            g.add(egui::epaint::TextShape::new(at, glyph, ink).with_angle_and_anchor(((n * 47 % 60) - 30) as f32 * 0.0175, egui::Align2::CENTER_CENTER));
            n += 1;
        }
    }
}

/// A small label that stays readable on the wallpaper.
pub fn floating_label(ui: &mut Ui, text: &str) {
    let g = ui.painter().layout_no_wrap(text.into(), semibold(12.5), Color32::WHITE);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let back = if ui.visuals().dark_mode { alpha(rgb(0x2B2E33), 200) } else { alpha(rgb(0x5A5E64), 175) };
    ui.painter().rect_filled(Rect::from_center_size(row.center(), g.size() + vec2(24.0, 8.0)), 13.0, back);
    ui.painter().galley(row.center() - g.size() / 2.0, g, Color32::WHITE);
}

/// The colour a person's name has in groups: that of their picture.
pub fn name_color(name: &str, dark: bool) -> Color32 {
    let c = rgb(color_of(name));
    if dark { mix(c, Color32::WHITE, 0.45) } else { c }
}

pub fn face_color(name: &str) -> Color32 {
    rgb(color_of(name))
}

fn color_of(name: &str) -> u32 {
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    AVATARS[h as usize % AVATARS.len()]
}

pub fn qr(ui: &mut Ui, data: &str, size: f32) {
    let Ok(code) = qrcode::QrCode::new(data) else { return };
    let w = code.width();
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 14.0, Color32::WHITE);
    let cell = (size - 20.0) / w as f32;
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark {
            let min = rect.min + vec2(10.0 + (i % w) as f32 * cell, 10.0 + (i / w) as f32 * cell);
            p.rect_filled(Rect::from_min_size(min, Vec2::splat(cell + 0.4)), 0.0, Color32::BLACK);
        }
    }
}

/// A title bar for a page or side panel, with a close/back button.
pub fn header(ui: &mut Ui, title: &str, close_icon: &str, close_tip: &str) -> bool {
    let mut closed = false;
    ui.horizontal(|ui| {
        closed = icon_button(ui, close_icon, close_tip).clicked();
        ui.label(strong(title, 20.0));
    });
    closed
}

/// A tiny chat to pick by how it looks.
pub fn look_card(ui: &mut Ui, label: &str, on: bool, look: &Look, photo: Option<&egui::TextureHandle>) -> bool {
    let p = of(ui);
    let dark = ui.visuals().dark_mode;
    let (rect, r) = ui.allocate_exact_size(vec2(80.0, 118.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hot = fade(ui.ctx(), r.id.with("hot"), r.hovered() || r.has_focus(), 0.12);
        let sel = fade(ui.ctx(), r.id.with("on"), on, 0.16);
        let card = Rect::from_min_size(rect.min, vec2(80.0, 96.0)).shrink(3.0);
        let g = ui.painter().with_clip_rect(card.intersect(ui.clip_rect()));
        wallpaper(&g, card, dark, look, photo, 0.5);
        let skin = look.skin(dark);
        for (y, w, mine) in [(12.0, 38.0, false), (36.0, 40.0, true), (60.0, 28.0, false)] {
            let x = if mine { card.right() - 9.0 - w } else { card.left() + 9.0 };
            g.rect_filled(Rect::from_min_size(Pos2::new(x, card.top() + y), vec2(w, 15.0)), 7.5, if mine { skin.mine } else { skin.theirs });
        }
        // The corners are square under this ring, so it covers them in the card's own colour first.
        ui.painter().rect_stroke(card, 14.0, Stroke::new(6.0, p.card), StrokeKind::Outside);
        ui.painter().rect_stroke(card, 12.0, Stroke::new(2.0, mix(mix(p.card, p.outline, 0.3 + 0.4 * hot), p.primary, sel)), StrokeKind::Outside);
        let mut job = egui::text::LayoutJob::simple_singleline(label.into(), FontId::proportional(12.0), mix(p.text, p.primary, sel));
        job.wrap = egui::text::TextWrapping::truncate_at_width(78.0);
        let t = ui.painter().layout_job(job);
        ui.painter().galley(Pos2::new(rect.center().x - t.size().x / 2.0, rect.bottom() - 18.0), t, p.text);
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A round colour to pick.
pub fn swatch(ui: &mut Ui, label: &str, on: bool, color: Color32, glyph: &str) -> bool {
    let p = of(ui);
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    let sel = fade(ui.ctx(), r.id.with("on"), on, 0.16);
    let g = ui.painter();
    g.circle(rect.center(), 14.0 + if r.hovered() { 1.0 } else { 0.0 }, color, Stroke::new(1.0, alpha(p.outline, 90)));
    g.circle_stroke(rect.center(), 17.5, Stroke::new(2.5 * sel.max(r.has_focus() as u8 as f32 * 0.5), p.primary));
    g.text(rect.center(), egui::Align2::CENTER_CENTER, glyph, FontId::proportional(16.0), p.muted);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label).clicked()
}

/// Every hue in one line, to drag along.
pub fn hue_bar(ui: &mut Ui, hue: &mut i32, label: &str, color: impl Fn(i32) -> Color32) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click_and_drag());
    let bar = rect.shrink2(vec2(12.0, 7.0));
    if let Some(at) = r.interact_pointer_pos() {
        *hue = (((at.x - bar.left()) / bar.width()).clamp(0.0, 1.0) * 359.0) as i32;
        r.mark_changed();
    }
    if r.has_focus() {
        let step = ui.input(|i| i.key_pressed(egui::Key::ArrowRight) as i32 - i.key_pressed(egui::Key::ArrowLeft) as i32) * 5;
        if step != 0 {
            *hue = ((*hue).clamp(0, 359) + step).clamp(0, 359);
            r.mark_changed();
        }
    }
    let now = (*hue).clamp(0, 359);
    let mut m = egui::Mesh::default();
    for i in 0..=36 {
        let (x, c) = (bar.left() + bar.width() * i as f32 / 36.0, color((i * 10).min(359)));
        m.colored_vertex(Pos2::new(x, bar.top()), c);
        m.colored_vertex(Pos2::new(x, bar.bottom()), c);
        if i > 0 {
            let k = i as u32 * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    ui.painter().circle_filled(bar.left_center(), 7.0, color(0));
    ui.painter().circle_filled(bar.right_center(), 7.0, color(359));
    ui.painter().add(m);
    let c = Pos2::new(bar.left() + bar.width() * now as f32 / 359.0, bar.center().y);
    ui.painter().circle(c, 11.0, color(now), Stroke::new(3.0, Color32::WHITE));
    ui.painter().circle_stroke(c, 13.0, Stroke::new(1.0, Color32::from_black_alpha(60)));
    r.widget_info(|| egui::WidgetInfo::slider(true, now as f64, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A slider with its name and value above.
pub fn level(ui: &mut Ui, label: &str, value: &mut i32, range: std::ops::RangeInclusive<i32>, unit: &str) -> Response {
    inset(ui, |ui| {
        let p = of(ui);
        ui.horizontal(|ui| {
            ui.label(label);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(format!("{value}{unit}")).color(p.primary)));
        });
        ui.spacing_mut().slider_width = ui.available_width();
        let r = ui.add(egui::Slider::new(value, range).show_value(false).trailing_fill(true));
        r.widget_info(|| egui::WidgetInfo::slider(true, *value as f64, label));
        r
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_are_written_like_the_phone_and_stay_readable() {
        let l = Look { preset: 2, bubble: 120, back: BLACK, pattern: Some(Pattern::Sea), strength: 70, photo: true, blur: true, dim: 35 };
        assert_eq!(l.encode(), "LAVENDER,120,361,SEA,70,1,1,35");
        assert_eq!(Look::parse(&l.encode()), Some(l));
        assert_eq!(Look::parse(&Look::default().encode()), Some(Look::default()));
        assert_eq!(Look::parse("MINT,999,-7,?,x"), Some(Look { preset: 1, ..Default::default() }));
        assert_eq!(Look::parse(""), None);
        for dark in [false, true] {
            let looks = (0..PRESETS.len()).map(|preset| Look { preset, ..Default::default() });
            for l in looks.chain((0..=GREY).map(|h| Look { bubble: h, back: h, ..Default::default() })) {
                let s = l.skin(dark);
                assert!(contrast(s.mine, Color32::WHITE) >= 4.5 && contrast(s.strong, on(s.strong)) >= 4.5, "{l:?}");
                assert!(contrast(s.theirs, pal(dark).text) >= 7.0, "{l:?}");
                assert!(contrast(s.accent, pal(dark).card) >= 4.5 && (l.bubble != OWN || contrast(s.strong, pal(dark).card) >= 2.4), "{l:?} {dark}");
            }
        }
    }
}

#[cfg(test)]
mod thai {
    use super::*;

    /// Carets, selections and links count letters: every letter has one place, also sara am, which is drawn as two.
    #[test]
    fn every_letter_has_one_place_and_no_row_begins_with_a_vowel() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let text = "กำลังทำน้ำปั่น ที่นี่ค่ำแล้วเธอกำลังซ้ำเติมใครอยู่ไำาด https://a.b น้ำ 😀 Hi ญู ฐุ ป้ำ";
            for size in [13.0, 15.0, 22.0] {
                let one = ui.painter().layout_no_wrap(text.into(), FontId::proportional(size), Color32::WHITE);
                assert_eq!(one.rows[0].glyphs.len(), text.chars().count());
                let x = |i: usize| one.pos_from_cursor(egui::text::CCursor::new(i)).left();
                let at = text.chars().position(|c| c == 'ล').unwrap();
                assert!(x(1) < x(2) && x(2) <= x(at) && x(at) < x(at + 1), "the caret goes on after sara am");
                assert!((x(text.chars().count()) - one.rect.right()).abs() < 1.5, "the last caret is at the end");
                for i in 0..text.chars().count() {
                    assert!(x(i) <= x(i + 1), "back from {} to {} at letter {i}", x(i), x(i + 1));
                }
                for wide in [60.0, 90.0, 140.0] {
                    let g = ui.painter().layout(text.into(), FontId::proportional(size), Color32::WHITE, wide);
                    assert_eq!(g.rows.iter().map(|r| r.glyphs.len()).sum::<usize>(), text.chars().count());
                    for r in &g.rows[1..] {
                        assert!(!"ะาำิีึืุู่้๊๋็์".contains(r.glyphs[0].chr), "{}", r.text());
                    }
                }
            }
        });
        out.textures_delta.clear();
    }
}

#[cfg(test)]
mod motion {
    use super::*;

    #[test]
    fn springs_end_where_they_should() {
        assert!(spring(0.0).abs() < 1e-6 && spring(1.0) == 1.0 && spring(0.7) > 1.0);
        // The same place whether the screen is fast or slow, never past it, and then at rest.
        let run = |dt: f32, secs: f32| (0..(secs / dt).round() as u32).fold((0.0, 0.0), |(x, v), _| follow(x, v, 100.0, 25.0, dt));
        assert!((run(1.0 / 240.0, 0.1).0 - run(1.0 / 30.0, 0.1).0).abs() < 0.5);
        assert!(run(1.0 / 60.0, 0.15).0 < 100.0);
        assert_eq!(run(1.0 / 60.0, 1.0), (100.0, 0.0));
    }
}
