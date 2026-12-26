//! Words, stickers and lines on a photo. What is on the screen and what is sent are drawn by the same code,
//! only at another size.

use eframe::egui::{pos2, vec2, Color32, Pos2, Vec2};
use tiny_skia::{FilterQuality, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

/// Everything is measured as if the photo were this wide.
pub const WIDE: f32 = 1000.0;
/// No drawn text or sticker gets more pixels than this across.
const MOST: f32 = 4096.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Pen,
    Marker,
    Line,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Face {
    Rounded,
    Clean,
    Classic,
    Typewriter,
    Handwriting,
}

impl Face {
    /// Names are the phone's.
    pub const ALL: [(Face, &'static str); 5] =
        [(Face::Rounded, "Rounded"), (Face::Clean, "Clean"), (Face::Classic, "Classic"), (Face::Typewriter, "Typewriter"), (Face::Handwriting, "Handwriting")];
}

#[derive(Clone, PartialEq)]
pub struct Words {
    pub text: String,
    pub face: Face,
    pub bold: bool,
    /// On a plate of its colour.
    pub filled: bool,
    pub color: Color32,
    pub size: f32,
}

pub enum What {
    Words(Words),
    Emoji(char),
    /// A PNG.
    Sticker(Vec<u8>),
}

/// Something that can be moved, turned and resized.
pub struct Piece {
    pub what: What,
    pub at: Pos2,
    /// Radians.
    pub turn: f32,
    pub zoom: f32,
    /// Drawn already: at how many pixels per unit, and what of.
    ready: Option<(f32, Option<Words>, Pixmap)>,
    /// In units, before `zoom`.
    pub size: Vec2,
}

impl Piece {
    pub fn new(what: What, at: Pos2) -> Self {
        Piece { what, at, turn: 0.0, zoom: 1.0, ready: None, size: Vec2::ZERO }
    }

    /// `p` seen from the middle of the piece, as if it weren't turned.
    fn inside(&self, p: Pos2) -> Vec2 {
        eframe::egui::emath::Rot2::from_angle(-self.turn) * (p - self.at)
    }

    pub fn hit(&self, p: Pos2) -> bool {
        let (d, half) = (self.inside(p), self.size * self.zoom / 2.0 + Vec2::splat(12.0));
        d.x.abs() <= half.x && d.y.abs() <= half.y
    }

    /// From the top left, clockwise.
    pub fn corners(&self) -> [Pos2; 4] {
        let half = self.size * self.zoom / 2.0 + Vec2::splat(8.0);
        let turn = eframe::egui::emath::Rot2::from_angle(self.turn);
        [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)].map(|c| self.at + turn * (c * half))
    }

    /// Dragged by a corner: `from` and `to` are where the pointer was and is.
    pub fn pull(&mut self, from: Pos2, to: Pos2) {
        let (a, b) = (from - self.at, to - self.at);
        if a.length() > 1.0 && b.length() > 1.0 {
            self.scale(b.length() / a.length());
            self.turn += b.angle() - a.angle();
        }
    }

    pub fn scale(&mut self, by: f32) {
        self.zoom = (self.zoom * by).clamp(0.2, 6.0);
    }

    fn draw(&mut self, on: &mut Pixmap, k: f32) {
        let words = if let What::Words(w) = &self.what { Some(w) } else { None };
        // Drawn anew at every size: stretched letters would be blurred.
        let mut scale = k * self.zoom;
        if self.size.max_elem() > 0.0 {
            scale = scale.min(MOST / self.size.max_elem());
        }
        if self.ready.as_ref().is_none_or(|(s, w, _)| *s != scale || w.as_ref() != words) {
            let drawn = match &self.what {
                What::Words(w) => words::draw(w, scale),
                What::Emoji(e) => words::emoji(*e, scale),
                What::Sticker(png) => sticker(png, scale),
            };
            self.ready = drawn.map(|(size, map)| {
                self.size = size;
                (scale, words.cloned(), map)
            });
        }
        let Some((_, _, map)) = &self.ready else {
            self.size = Vec2::ZERO;
            return;
        };
        let grow = self.size.x * self.zoom * k / map.width() as f32;
        let to = Transform::from_translate(-(map.width() as f32) / 2.0, -(map.height() as f32) / 2.0)
            .post_scale(grow, grow)
            .post_rotate(self.turn.to_degrees())
            .post_translate(self.at.x * k, self.at.y * k);
        on.draw_pixmap(0, 0, map.as_ref(), &PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() }, to, None);
    }
}

fn sticker(png: &[u8], scale: f32) -> Option<(Vec2, Pixmap)> {
    let from = Pixmap::decode_png(png).ok()?;
    let size = vec2(300.0, 300.0 * from.height() as f32 / from.width() as f32);
    let (w, h) = ((size.x * scale).round().max(1.0) as u32, (size.y * scale).round().max(1.0) as u32);
    let img = image::RgbaImage::from_raw(from.width(), from.height(), from.take())?;
    let small = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
    Some((size, Pixmap::from_vec(small.into_raw(), tiny_skia::IntSize::from_wh(w, h)?)?))
}

pub struct Line {
    pub tool: Tool,
    pub color: Color32,
    pub width: f32,
    pub points: Vec<Pos2>,
}

impl Line {
    pub fn to(&mut self, p: Pos2) {
        if self.tool == Tool::Line && self.points.len() > 1 {
            self.points[1] = p;
        } else if self.points.last() != Some(&p) {
            self.points.push(p);
        }
    }

    fn draw(&self, on: &mut Pixmap, k: f32) {
        let mut path = PathBuilder::new();
        let Some(first) = self.points.first() else { return };
        path.move_to(first.x, first.y);
        // Through the middle between two points, so corners turn into curves.
        for w in self.points.windows(2) {
            let mid = w[0] + (w[1] - w[0]) / 2.0;
            path.quad_to(w[0].x, w[0].y, mid.x, mid.y);
        }
        let last = self.points[self.points.len() - 1];
        path.line_to(last.x, last.y + if self.points.len() == 1 { 0.1 } else { 0.0 });
        let Some(path) = path.finish() else { return };
        let marker = self.tool == Tool::Marker;
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color_rgba8(self.color.r(), self.color.g(), self.color.b(), if marker { 115 } else { 255 });
        let stroke = Stroke { width: if marker { self.width * 3.0 } else { self.width }, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        on.stroke_path(&path, &paint, &stroke, Transform::from_scale(k, k), None);
    }
}

pub enum Mark {
    Line(Line),
    Piece(Piece),
}

/// All of it on something see-through, `w` by `h` pixels.
pub fn compose(marks: &mut [Mark], w: u32, h: u32) -> Option<Pixmap> {
    let mut map = Pixmap::new(w, h)?;
    let k = w as f32 / WIDE;
    for m in marks {
        match m {
            Mark::Line(l) => l.draw(&mut map, k),
            Mark::Piece(p) => p.draw(&mut map, k),
        }
    }
    Some(map)
}

/// The photo with everything on it, in its own pixels.
pub fn onto(photo: &mut image::RgbaImage, marks: &mut [Mark]) -> Option<()> {
    if marks.is_empty() {
        return Some(());
    }
    let map = compose(marks, photo.width(), photo.height())?;
    let plain = map.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    let top = image::RgbaImage::from_raw(photo.width(), photo.height(), plain.collect())?;
    image::imageops::overlay(photo, &top, 0, 0);
    Some(())
}

/// The middle of the photo.
pub fn middle(w: u32, h: u32) -> Pos2 {
    pos2(WIDE / 2.0, WIDE / 2.0 * h as f32 / w as f32)
}

/// A round picture for someone without a photo: the first letter on their colour.
pub fn letter(name: &str, color: Color32, side: u32) -> Option<Pixmap> {
    let mut map = Pixmap::new(side, side)?;
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    paint.set_color_rgba8(color.r(), color.g(), color.b(), 255);
    let half = side as f32 / 2.0;
    map.fill_path(&PathBuilder::from_circle(half, half, half)?, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
    let text = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    let w = Words { text, face: Face::Clean, bold: true, filled: false, color: Color32::WHITE, size: side as f32 * 0.46 };
    if let Some((_, t)) = words::draw(&w, 1.0) {
        let at = |a: u32, b: u32| (a as i32 - b as i32) / 2;
        map.draw_pixmap(at(side, t.width()), at(side, t.height()), t.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    Some(map)
}

pub use words::done;

/// Windows draws the letters: egui can't put them into a picture.
#[cfg(windows)]
mod words {
    use super::{Face, Words};
    use eframe::egui::{vec2, Color32, Vec2};
    use tiny_skia::Pixmap;
    use windows::core::{w, Result, HSTRING, PCWSTR};
    use windows::Win32::Graphics::Direct2D::Common::*;
    use windows::Win32::Graphics::Direct2D::*;
    use windows::Win32::Graphics::DirectWrite::*;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoIncrementMTAUsage, CLSCTX_INPROC_SERVER};

    struct Kit {
        write: IDWriteFactory5,
        d2d: ID2D1Factory,
        wic: IWICImagingFactory,
        /// Mitr, which only the app has.
        ours: IDWriteFontCollection1,
    }

    thread_local!(static KIT: std::cell::RefCell<Option<Kit>> = std::cell::RefCell::new(kit().ok()));

    /// Before the program ends: by the time Windows takes a thread's things away itself, Direct2D crashes over them.
    pub fn done() {
        KIT.set(None);
    }

    fn kit() -> Result<Kit> {
        // SAFETY: plain COM calls; the font bytes are part of the program and never go away.
        unsafe {
            // Also on a thread that hasn't set up COM.
            let _ = CoIncrementMTAUsage();
            let write: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let loader = write.CreateInMemoryFontFileLoader()?;
            write.RegisterFontFileLoader(&loader)?;
            let set = write.CreateFontSetBuilder()?;
            for font in [&include_bytes!("../../assets/fonts/mitr_regular.ttf")[..], include_bytes!("../../assets/fonts/mitr_medium.ttf")] {
                set.AddFontFile(&loader.CreateInMemoryFontFileReference(&write, font.as_ptr().cast(), font.len() as u32, None)?)?;
            }
            let ours = write.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?;
            Ok(Kit { ours, write, d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? })
        }
    }

    fn color(c: Color32, a: f32) -> D2D1_COLOR_F {
        let [r, g, b, _] = c.to_array().map(|v| v as f32 / 255.0);
        D2D1_COLOR_F { r, g, b, a }
    }

    /// Its size in units, and the picture with `scale` pixels per unit.
    pub fn draw(w: &Words, scale: f32) -> Option<(Vec2, Pixmap)> {
        let family = match w.face {
            Face::Rounded => w!("Mitr"),
            Face::Clean => w!("Segoe UI"),
            Face::Classic => w!("Georgia"),
            Face::Typewriter => w!("Courier New"),
            Face::Handwriting => w!("Segoe Print"),
        };
        let ink = if !w.filled { w.color } else if super::bright(w.color) { Color32::BLACK } else { Color32::WHITE };
        let plate = w.filled.then_some(w.color);
        KIT.with_borrow(|k| paint(k.as_ref()?, &w.text, family, w.face == Face::Rounded, w.bold, w.size, ink, plate, !w.filled, scale).ok())
    }

    pub fn emoji(e: char, scale: f32) -> Option<(Vec2, Pixmap)> {
        KIT.with_borrow(|k| paint(k.as_ref()?, &format!("{e}\u{FE0F}"), w!("Segoe UI Emoji"), false, false, 230.0, Color32::BLACK, None, false, scale).ok())
    }

    #[allow(clippy::too_many_arguments)]
    fn paint(k: &Kit, text: &str, family: PCWSTR, ours: bool, bold: bool, size: f32, ink: Color32, plate: Option<Color32>, shadow: bool, scale: f32) -> Result<(Vec2, Pixmap)> {
        let text = HSTRING::from(text);
        let px = size * scale;
        let (side, top) = (px * 0.3, px * 0.15);
        let weight = if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let wrong = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
        // SAFETY: every pointer given here is to a local that outlives the call.
        unsafe {
            let own: Option<IDWriteFontCollection> = ours.then(|| windows::core::Interface::cast(&k.ours)).transpose()?;
            let format = k.write.CreateTextFormat(family, own.as_ref(), weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px, w!(""))?;
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            k.write.CreateTextLayout(&text, &format, super::WIDE * 0.9 * scale, 1e6)?.GetMetrics(&mut m)?;
            let (wide, high) = ((m.widthIncludingTrailingWhitespace + 2.0 * side).ceil() + 2.0, (m.height + 2.0 * top).ceil());
            let map = k.wic.CreateBitmap(wide as u32, high as u32, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let on = k.d2d.CreateWicBitmapRenderTarget(&map, &D2D1_RENDER_TARGET_PROPERTIES { dpiX: 96.0, dpiY: 96.0, ..Default::default() })?;
            on.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let whole = D2D_RECT_F { left: 0.0, top: 0.0, right: wide, bottom: high };
            on.BeginDraw();
            on.Clear(Some(&D2D1_COLOR_F::default()));
            if let Some(c) = plate {
                let round = px * 0.35;
                on.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: whole, radiusX: round, radiusY: round }, &on.CreateSolidColorBrush(&color(c, 1.0), None)?);
            }
            let put = |dx: f32, dy: f32, c: D2D1_COLOR_F| -> Result<()> {
                let at = D2D_RECT_F { left: side + dx, top: top + dy, right: wide - side + dx, bottom: high + dy };
                on.DrawText(&text, &format, &at, &on.CreateSolidColorBrush(&c, None)?, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL);
                Ok(())
            };
            if shadow {
                for i in 0..12 {
                    let a = i as f32 * std::f32::consts::TAU / 12.0;
                    let r = px * if i % 2 == 0 { 0.03 } else { 0.06 };
                    put(a.cos() * r, a.sin() * r + px * 0.03, color(Color32::BLACK, 0.05))?;
                }
            }
            put(0.0, 0.0, color(ink, 1.0))?;
            on.EndDraw(None, None)?;
            let mut data = vec![0; wide as usize * high as usize * 4];
            map.CopyPixels(std::ptr::null(), wide as u32 * 4, &mut data)?;
            for p in data.chunks_exact_mut(4) {
                p.swap(0, 2);
            }
            let map = tiny_skia::IntSize::from_wh(wide as u32, high as u32).and_then(|s| Pixmap::from_vec(data, s)).ok_or_else(wrong)?;
            Ok((vec2(wide, high) / scale, map))
        }
    }
}

// shortcut: only Windows writes words and emoji on a photo; elsewhere there are lines and the app's own stickers.
#[cfg(not(windows))]
mod words {
    use eframe::egui::Vec2;
    pub fn done() {}
    pub fn draw(_: &super::Words, _: f32) -> Option<(Vec2, tiny_skia::Pixmap)> {
        None
    }
    pub fn emoji(_: char, _: f32) -> Option<(Vec2, tiny_skia::Pixmap)> {
        None
    }
}

pub fn bright(c: Color32) -> bool {
    0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32 > 150.0
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn what_is_drawn_lands_on_the_photo() {
        let words = |text: &str, filled| What::Words(Words { text: text.into(), face: Face::Rounded, bold: false, filled, color: Color32::from_rgb(229, 72, 77), size: 80.0 });
        let mut photo = image::RgbaImage::from_pixel(2000, 1000, image::Rgba([10, 20, 30, 255]));
        let mut marks = vec![
            Mark::Piece(Piece::new(words("สวัสดี ที่นี่", true), pos2(500.0, 100.0))),
            Mark::Piece(Piece::new(What::Emoji('😀'), pos2(200.0, 300.0))),
            Mark::Piece(Piece::new(What::Sticker(crate::media::sticker_png("laugh")), pos2(800.0, 300.0))),
            Mark::Line(Line { tool: Tool::Pen, color: Color32::from_rgb(0, 255, 0), width: 10.0, points: vec![pos2(10.0, 480.0), pos2(400.0, 480.0)] }),
        ];
        onto(&mut photo, &mut marks).unwrap();
        let at = |x: u32, y: u32| photo.get_pixel(x, y).0;
        assert_eq!(at(1990, 5), [10, 20, 30, 255], "untouched");
        assert_eq!(at(400, 960), [0, 255, 0, 255], "the line, twice as large");
        assert!(photo.pixels().any(|p| p.0 == [229, 72, 77, 255]), "the plate");
        assert!((300..500).any(|x| at(x, 600)[0] > 200 && at(x, 600)[2] < 120), "a yellow face, not a black one");
        let Mark::Piece(p) = &mut marks[0] else { unreachable!() };
        assert!(p.size.x > 200.0 && p.size.y > 80.0 && p.hit(p.at) && !p.hit(p.at + vec2(0.0, p.size.y)));
        // By a corner: half as far from the middle and a quarter turn on.
        p.pull(p.at + vec2(100.0, 0.0), p.at + vec2(0.0, 50.0));
        assert!((p.zoom - 0.5).abs() < 0.01 && (p.turn - std::f32::consts::FRAC_PI_2).abs() < 0.01);
        assert!(p.hit(p.at + vec2(0.0, p.size.x * 0.24)) && !p.hit(p.at + vec2(p.size.x * 0.24, 0.0)));
        // Nothing written: nothing to draw, and no crash.
        assert!(compose(&mut [Mark::Piece(Piece::new(words("", false), pos2(1.0, 1.0)))], 10, 10).is_some());
        if let Ok(to) = std::env::var("DRAWN") {
            photo.save(to).unwrap();
        }
    }
}
