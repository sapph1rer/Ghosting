//! A photo or video before it is sent: write, draw and stick things on it.

use crate::draw::{self, Face, Line, Mark, Piece, Tool, What, Words, WIDE};
use crate::i18n::tr;
use crate::media::{self, Pictures};
use crate::theme;
use crate::video::Video;
use eframe::egui::{self, pos2, vec2, Color32, Key, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, Vec2};
use egui_phosphor::regular as icon;

const INKS: [u32; 10] = [0xFFFFFF, 0x000000, 0xE5484D, 0xFF8A1F, 0xFFD54A, 0x35B76A, 0x29B6D8, 0x2C6BED, 0x8E5BD9, 0xEB5FA4];

/// Kept free below the photo, so that it doesn't jump when a tool is picked.
const PANEL: f32 = 146.0;

/// What was taken or picked.
pub enum Shot {
    Photo(Box<Editor>),
    /// Goes out as it is. shortcut: a video is in memory twice while it is looked at; share it if 100 MB ever is too much.
    Whole { name: String, bytes: Vec<u8>, still: Option<TextureHandle>, film: Option<Video> },
}

impl Shot {
    /// From the bytes of a file; its name only says what it is.
    pub fn open(ctx: &egui::Context, name: &str, bytes: Vec<u8>) -> Option<Shot> {
        if media::is_video(name) {
            let film = Some(Video::open(ctx.clone(), bytes.clone()));
            return Some(Shot::Whole { name: media::film_name(name), bytes, still: None, film });
        }
        if media::is_gif(name) {
            let still = Some(media::show(ctx, "shot", &bytes, false)?);
            let (name, bytes) = media::clean_image(name, bytes)?;
            return Some(Shot::Whole { name, bytes, still, film: None });
        }
        Some(Shot::Photo(Box::new(Editor::new(ctx, media::open(&bytes)?))))
    }

    pub fn changed(&self) -> bool {
        matches!(self, Shot::Photo(e) if !e.marks.is_empty())
    }

    /// The file to send. Takes a moment.
    pub fn file(self) -> Option<(String, Vec<u8>)> {
        match self {
            Shot::Whole { name, bytes, .. } => Some((name, bytes)),
            Shot::Photo(mut e) => {
                e.tidy();
                let clear = e.photo.pixels().any(|p| p.0[3] < 255);
                draw::onto(&mut e.photo, &mut e.marks)?;
                let img = image::DynamicImage::ImageRgba8(e.photo);
                media::photo(if clear { img } else { img.into_rgb8().into() })
            }
        }
    }
}

enum Grab {
    Move(usize),
    Corner(usize),
    Draw,
}

pub struct Editor {
    photo: image::RgbaImage,
    tex: TextureHandle,
    /// The last is on top.
    marks: Vec<Mark>,
    /// All marks as they look at the size on the screen; `stale`: something changed since.
    over: Option<TextureHandle>,
    stale: bool,
    tool: Option<Tool>,
    ink: Color32,
    width: f32,
    chosen: Option<usize>,
    stickers: bool,
    grab: Option<Grab>,
    /// Where the pointer was, in units.
    last: Pos2,
    /// Put the cursor into the text field.
    write: bool,
}

impl Editor {
    pub fn new(ctx: &egui::Context, photo: image::RgbaImage) -> Self {
        let tex = media::texture(ctx, "shot".into(), &image::imageops::thumbnail(&photo, photo.width().min(1600), (photo.height() as u64 * photo.width().min(1600) as u64 / photo.width() as u64).max(1) as u32));
        Editor { photo, tex, marks: vec![], over: None, stale: false, tool: None, ink: ink(2), width: 10.0, chosen: None, stickers: false, grab: None, last: Pos2::ZERO, write: false }
    }

    fn piece(&mut self, i: usize) -> Option<&mut Piece> {
        match self.marks.get_mut(i) {
            Some(Mark::Piece(p)) => Some(p),
            _ => None,
        }
    }

    /// Text left empty is no mark at all.
    fn tidy(&mut self) {
        self.chosen = None;
        self.marks.retain(|m| !matches!(m, Mark::Piece(Piece { what: What::Words(w), .. }) if w.text.trim().is_empty()));
        self.stale = true;
    }

    fn remove(&mut self, i: usize) {
        (self.chosen, self.grab, self.stale) = (None, None, true);
        self.marks.remove(i);
    }

    fn add(&mut self, what: What) {
        self.tidy();
        (self.tool, self.stickers) = (None, false);
        self.marks.push(Mark::Piece(Piece::new(what, draw::middle(self.photo.width(), self.photo.height()))));
        self.chosen = Some(self.marks.len() - 1);
    }

    fn write_words(&mut self) {
        self.add(What::Words(Words { text: String::new(), face: Face::Rounded, bold: false, filled: false, color: Color32::WHITE, size: 80.0 }));
        self.write = true;
    }

    /// The buttons above the photo, from the right.
    pub fn tools(&mut self, ui: &mut egui::Ui) {
        if theme::icon_toggle(ui, icon::PAINT_BRUSH, tr("Draw"), self.tool.is_some()).clicked() {
            self.tidy();
            self.stickers = false;
            self.tool = if self.tool.is_some() { None } else { Some(Tool::Pen) };
        }
        if theme::icon_toggle(ui, icon::STICKER, tr("Stickers"), self.stickers).clicked() {
            self.tidy();
            self.tool = None;
            self.stickers = !self.stickers;
        }
        if theme::icon_toggle(ui, icon::TEXT_T, tr("Text"), matches!(self.chosen.and_then(|i| self.piece(i)), Some(Piece { what: What::Words(_), .. }))).clicked() {
            self.write_words();
        }
        if !self.marks.is_empty() && theme::icon_button(ui, icon::ARROW_COUNTER_CLOCKWISE, tr("Undo")).clicked() {
            self.remove(self.marks.len() - 1);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, most: Vec2, emoji: &[char], pics: &mut Pictures) {
        let whole = vec2(self.photo.width() as f32, self.photo.height() as f32);
        let size = whole * (most.x / whole.x).min((most.y - PANEL) / whole.y);
        ui.vertical_centered(|ui| {
            let (rect, r) = ui.allocate_exact_size(size, Sense::click_and_drag());
            self.canvas(ui, rect, &r);
        });
        ui.add_space(8.0);
        ui.allocate_ui(vec2(ui.available_width(), PANEL - 8.0), |ui| {
            ui.set_min_height(PANEL - 8.0);
            self.panel(ui, emoji, pics);
        });
    }

    fn canvas(&mut self, ui: &mut egui::Ui, rect: Rect, r: &egui::Response) {
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, tr("Photo")));
        let unit = WIDE / rect.width();
        let units = |p: Pos2| ((p - rect.min) * unit).to_pos2();
        let screen = |p: Pos2| rect.min + p.to_vec2() / unit;
        // The buttons at the corners stay on the photo, where they can be reached.
        let knob = |p: Pos2| rect.shrink(12.0).clamp(screen(p));
        let near = |a: Pos2, b: Pos2| knob(a).distance(b) < 16.0;
        let pointer = ui.input(|i| i.pointer.latest_pos());
        if let Some(at) = pointer.filter(|_| r.is_pointer_button_down_on()) {
            let p = units(at);
            if ui.input(|i| i.pointer.primary_pressed()) {
                self.press(p, |c| near(c, at));
                ui.memory_mut(|m| m.request_focus(r.id));
            } else if p != self.last {
                let (from, area) = (self.last, self.photo.height() as f32 / self.photo.width() as f32 * WIDE);
                match self.grab {
                    Some(Grab::Draw) => {
                        if let Some(Mark::Line(l)) = self.marks.last_mut() {
                            l.to(p);
                        }
                    }
                    Some(Grab::Move(i)) => {
                        if let Some(m) = self.piece(i) {
                            // Its middle stays on the photo, or it could be lost.
                            m.at = (m.at + (p - from)).clamp(Pos2::ZERO, pos2(WIDE, area));
                        }
                    }
                    Some(Grab::Corner(i)) => {
                        if let Some(m) = self.piece(i) {
                            m.pull(from, p);
                        }
                    }
                    None => {}
                }
                self.stale |= self.grab.is_some();
            }
            self.last = p;
        } else {
            self.grab = None;
        }
        // The wheel over a piece: its size, with Shift its angle.
        if let Some(p) = r.hover_pos().map(units).filter(|_| self.tool.is_none()) {
            let over = self.under(p);
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
            if let Some(m) = over.and_then(|i| self.piece(i)).filter(|_| scroll != Vec2::ZERO || zoom != 1.0) {
                m.scale(zoom * (scroll.y / 400.0).exp());
                m.turn += scroll.x / 300.0;
                self.stale = true;
            }
            ui.ctx().set_cursor_icon(if self.grab.is_some() { egui::CursorIcon::Grabbing } else if over.is_some() { egui::CursorIcon::Grab } else { egui::CursorIcon::Default });
        } else if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if let Some(i) = self.chosen.filter(|_| r.has_focus() && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))) {
            self.remove(i);
        }

        let px = (rect.size() * ui.ctx().pixels_per_point()).round();
        let dims = [px.x.max(1.0) as usize, px.y.max(1.0) as usize];
        if std::mem::take(&mut self.stale) || self.over.as_ref().is_some_and(|t| t.resolution() != dims) {
            if let Some(map) = draw::compose(&mut self.marks, dims[0] as u32, dims[1] as u32) {
                let img = egui::ColorImage::from_rgba_premultiplied(dims, map.data());
                match &mut self.over {
                    Some(t) => t.set(img, Default::default()),
                    None => self.over = Some(ui.ctx().load_texture("marks", img, Default::default())),
                }
            }
        }
        egui::Image::new(&self.tex).corner_radius(14).paint_at(ui, rect);
        if let Some(t) = &self.over {
            egui::Image::new(t).corner_radius(14).paint_at(ui, rect);
        }
        if let Some(m) = self.chosen.and_then(|i| self.piece(i)).filter(|m| m.size != Vec2::ZERO) {
            let corners = m.corners();
            let c = corners.map(screen);
            let g = ui.painter();
            for (ink, dash) in [(Color32::from_black_alpha(90), 3.0), (Color32::WHITE, 1.5)] {
                g.extend(egui::Shape::dashed_line(&[c[0], c[1], c[2], c[3], c[0]], Stroke::new(dash, ink), 6.0, 5.0));
            }
            for (at, glyph) in [(knob(corners[1]), icon::X), (knob(corners[2]), icon::ARROWS_OUT_SIMPLE)] {
                g.circle_filled(at, 12.0, Color32::from_black_alpha(60));
                g.circle_filled(at, 11.0, Color32::WHITE);
                g.text(at, egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(14.0), Color32::BLACK);
            }
        }
    }

    fn under(&self, p: Pos2) -> Option<usize> {
        self.marks.iter().rposition(|m| matches!(m, Mark::Piece(m) if m.hit(p)))
    }

    fn press(&mut self, p: Pos2, near: impl Fn(Pos2) -> bool) {
        self.last = p;
        if let Some(tool) = self.tool {
            self.marks.push(Mark::Line(Line { tool, color: self.ink, width: self.width, points: vec![p] }));
            (self.grab, self.stale) = (Some(Grab::Draw), true);
            return;
        }
        if let Some((i, c)) = self.chosen.and_then(|i| Some((i, self.piece(i)?.corners()))) {
            if near(c[1]) {
                return self.remove(i);
            }
            if near(c[2]) {
                self.grab = Some(Grab::Corner(i));
                return;
            }
        }
        let over = self.under(p);
        if over != self.chosen {
            self.tidy(); // removes at most the empty one just left, which nothing can be under
            self.chosen = self.under(p);
        }
        self.grab = self.chosen.map(Grab::Move);
    }

    /// What belongs to the tool in hand.
    fn panel(&mut self, ui: &mut egui::Ui, emoji: &[char], pics: &mut Pictures) {
        let muted = theme::of(ui).muted;
        if self.tool.is_some() {
            ui.horizontal(|ui| {
                for (t, glyph, name) in [(Tool::Pen, icon::PENCIL_SIMPLE, "Pen"), (Tool::Marker, icon::HIGHLIGHTER, "Marker"), (Tool::Line, icon::LINE_SEGMENT, "Straight line")] {
                    if theme::icon_toggle(ui, glyph, tr(name), self.tool == Some(t)).clicked() {
                        self.tool = Some(t);
                    }
                }
                ui.add_space(8.0);
                sizer(ui, &mut self.width, 3.0..=40.0);
            });
            inks(ui, &mut self.ink);
            return;
        }
        if self.stickers {
            let mut got = None;
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    for mood in media::STICKERS {
                        let Some(pic) = pics.get(ui.ctx(), crate::chat::hash(("sticker", mood)), false, || Some(media::sticker_png(mood))) else { continue };
                        let image = egui::Image::new(pic.frame(ui)).fit_to_exact_size(Vec2::splat(46.0));
                        if ui.add(egui::Button::image(image).fill(Color32::TRANSPARENT)).on_hover_text(mood).clicked() {
                            got = Some(What::Sticker(media::sticker_png(mood)));
                        }
                    }
                    for &e in emoji {
                        let b = egui::Button::new(RichText::new(e.to_string()).size(24.0)).fill(Color32::TRANSPARENT).min_size(Vec2::splat(40.0));
                        if ui.add(b).clicked() {
                            got = Some(What::Emoji(e));
                        }
                    }
                });
            });
            if let Some(what) = got {
                self.add(what);
            }
            return;
        }
        let write = std::mem::take(&mut self.write);
        if let Some(Piece { what: What::Words(w), .. }) = self.chosen.and_then(|i| self.piece(i)) {
            let before = w.clone();
            ui.horizontal(|ui| {
                let field = egui::TextEdit::multiline(&mut w.text).hint_text(tr("Text")).desired_rows(1).desired_width(ui.available_width() - 100.0).margin(egui::Margin::symmetric(12, 8));
                let r = egui::ScrollArea::vertical().max_height(38.0).show(ui, |ui| ui.add(field)).inner;
                if write {
                    r.request_focus();
                }
                if theme::icon_toggle(ui, icon::TEXT_B, tr("Bold"), w.bold).clicked() {
                    w.bold = !w.bold;
                }
                if theme::icon_toggle(ui, icon::PAINT_BUCKET, tr("Background"), w.filled).clicked() {
                    w.filled = !w.filled;
                }
            });
            ui.horizontal(|ui| {
                for (f, name) in Face::ALL {
                    if ui.selectable_label(w.face == f, tr(name)).clicked() {
                        w.face = f;
                    }
                }
                ui.add_space(8.0);
                sizer(ui, &mut w.size, 36.0..=220.0);
            });
            inks(ui, &mut w.color);
            self.stale |= *w != before;
            return;
        }
        ui.vertical_centered(|ui| {
            ui.add_space(30.0);
            let hint = if self.marks.is_empty() { "Add text, stickers or drawings with the buttons above" } else { "Drag to move, scroll to resize, Shift + scroll to turn" };
            ui.label(RichText::new(tr(hint)).small().color(muted));
        });
    }
}

fn ink(i: usize) -> Color32 {
    let v = INKS[i];
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn inks(ui: &mut egui::Ui, now: &mut Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for i in 0..INKS.len() {
            if theme::swatch(ui, &format!("{} {}", tr("Color"), i + 1), *now == ink(i), ink(i), "") {
                *now = ink(i);
            }
        }
    });
}

/// How thick or how big.
fn sizer(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
    ui.spacing_mut().slider_width = (ui.available_width() - 16.0).clamp(80.0, 260.0);
    let r = ui.add(egui::Slider::new(value, range).show_value(false).trailing_fill(true));
    r.widget_info(|| egui::WidgetInfo::slider(true, *value as f64, tr("Size")));
}
