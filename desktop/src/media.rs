//! Pictures: cleaning what we send, showing what we receive, the ghost stickers, emoji and the webcam.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use image::{AnimationDecoder, DynamicImage, ImageDecoder};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub fn is_gif(name: &str) -> bool {
    name.to_lowercase().ends_with(".gif")
}

pub fn is_sticker(name: &str) -> bool {
    name.starts_with("sticker_") && name.ends_with(".png")
}

pub const PICTURES: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];
pub use engine::chat::{is_video, VIDEOS};

fn has_ext(name: &str, list: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| list.contains(&e.to_lowercase().as_str()))
}

pub fn is_picture(name: &str) -> bool {
    has_ext(name, &PICTURES)
}

pub fn is_audio(name: &str) -> bool {
    has_ext(name, &["m4a", "aac", "mp3", "wav", "ogg", "flac"])
}

pub fn is_voice(name: &str) -> bool {
    name.starts_with("voice_") && is_audio(name)
}

/// A square profile photo, small enough to travel inside a message.
pub fn profile_photo(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = decode(bytes)?;
    let side = img.width().min(img.height());
    let img = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side).resize_exact(320, 320, image::imageops::FilterType::Lanczos3).into_rgb8();
    [85, 70, 50, 30].into_iter().find_map(|q| {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q).encode_image(&img).ok()?;
        (out.len() <= engine::chat::MAX_PHOTO).then_some(out)
    })
}

/// The small round picture in a Windows notification. Someone else's photo is drawn anew, so Windows never reads their file.
pub fn toast_face(name: &str, color: egui::Color32, photo: Option<&[u8]>) -> Option<Vec<u8>> {
    if let Some(img) = photo.and_then(decode) {
        let mut out = Cursor::new(Vec::new());
        img.thumbnail(128, 128).write_to(&mut out, image::ImageFormat::Png).ok()?;
        return Some(out.into_inner());
    }
    crate::draw::letter(name, color, 128)?.encode_png().ok()
}

/// A picture for behind the chats.
pub fn wallpaper(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = decode(bytes)?;
    let img = if img.width().max(img.height()) > 1920 { img.thumbnail(1920, 1920) } else { img };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&img.to_rgb8()).ok()?;
    Some(out)
}

/// A picture on the graphics card, `soft`: out of focus.
pub fn show(ctx: &egui::Context, name: &str, bytes: &[u8], soft: bool) -> Option<TextureHandle> {
    let mut img = decode(bytes)?;
    if soft {
        // Down to a few pixels and smoothly back up.
        let small = img.thumbnail(40, 40);
        img = small.resize(480, 480, image::imageops::FilterType::CatmullRom);
    }
    Some(texture(ctx, name.into(), &img.to_rgba8()))
}

/// A neutral file name: the original one can say where or when a picture was taken.
fn photo_name(ext: &str) -> String {
    format!("photo_{}.{ext}", chrono::Local::now().format("%Y%m%d_%H%M%S"))
}

pub fn film_name(name: &str) -> String {
    let ext = name.rsplit_once('.').map_or("mp4".into(), |(_, e)| e.to_lowercase());
    format!("video_{}.{ext}", chrono::Local::now().format("%Y%m%d_%H%M%S"))
}

/// A still picture to draw on, no larger than what is sent.
pub fn open(bytes: &[u8]) -> Option<image::RgbaImage> {
    let img = decode(bytes)?;
    Some(if img.width().max(img.height()) > 2560 { img.thumbnail(2560, 2560) } else { img }.into_rgba8())
}

fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_image_width = Some(12_000);
    l.max_image_height = Some(12_000);
    l.max_alloc = Some(256 << 20);
    l
}

/// Decodes a still picture and turns it the way its EXIF says.
fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().ok()?;
    let turn = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(turn);
    Some(img)
}

fn encode(img: DynamicImage) -> Option<(&'static str, Vec<u8>)> {
    let img = if img.width().max(img.height()) > 2560 { img.thumbnail(2560, 2560) } else { img };
    let mut out = Cursor::new(Vec::new());
    if img.color().has_alpha() {
        img.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(("png", out.into_inner()))
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&img.to_rgb8()).ok()?;
        Some(("jpg", out.into_inner()))
    }
}

/// Re-encodes a picture so EXIF (GPS position, camera, time) never leaves this computer. GIFs keep their
/// bytes so they stay animated. None if it isn't a picture we can read.
pub fn clean_image(name: &str, bytes: Vec<u8>) -> Option<(String, Vec<u8>)> {
    if is_gif(name) {
        return Some((photo_name("gif"), bytes));
    }
    let (ext, out) = encode(decode(&bytes)?)?;
    Some((photo_name(ext), out))
}

/// Small enough for a report, and without EXIF.
pub fn for_report(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = decode(bytes)?;
    [1600, 1200, 900, 600].into_iter().find_map(|side| {
        let small = if img.width().max(img.height()) > side { img.thumbnail(side, side) } else { img.clone() };
        let mut out = Cursor::new(Vec::new());
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&small.to_rgb8()).ok()?;
        Some(out.into_inner()).filter(|b| b.len() <= proto::desk::MAX_PICTURE)
    })
}

pub fn texture(ctx: &egui::Context, name: String, rgba: &image::RgbaImage) -> TextureHandle {
    let img = ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
    ctx.load_texture(name, img, TextureOptions::LINEAR)
}

/// A decoded picture ready to draw; more than one frame for an animated GIF.
pub struct Picture {
    frames: Vec<(TextureHandle, u32)>,
    total_ms: u32,
}

impl Picture {
    /// A picture that doesn't move, or the start of one that does.
    pub fn frames_first(&self) -> TextureHandle {
        self.frames[0].0.clone()
    }

    fn decode(ctx: &egui::Context, key: u64, bytes: &[u8], gif: bool) -> Option<Picture> {
        let mut frames = Vec::new();
        if gif {
            let mut d = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).ok()?;
            d.set_limits(limits()).ok()?;
            // shortcut: the first 120 frames at up to 360px bound the memory of a huge GIF.
            for f in d.into_frames().take(120) {
                let Ok(f) = f else { break };
                let (n, den) = f.delay().numer_denom_ms();
                let img = DynamicImage::ImageRgba8(f.into_buffer());
                let img = if img.width().max(img.height()) > 360 { img.thumbnail(360, 360) } else { img };
                frames.push((texture(ctx, format!("g{key}.{}", frames.len()), &img.into_rgba8()), (n / den.max(1)).max(20)));
            }
        } else {
            let img = decode(bytes)?;
            let img = if img.width().max(img.height()) > 1280 { img.thumbnail(1280, 1280) } else { img };
            frames.push((texture(ctx, format!("p{key}"), &img.into_rgba8()), 0));
        }
        let total_ms = frames.iter().map(|f| f.1).sum();
        (!frames.is_empty()).then_some(Picture { frames, total_ms })
    }

    /// The frame to show now; asks for a repaint when the picture moves.
    pub fn frame(&self, ui: &egui::Ui) -> &TextureHandle {
        if self.frames.len() == 1 {
            return &self.frames[0].0;
        }
        let mut t = (ui.input(|i| i.time) * 1000.0) as u64 % self.total_ms.max(1) as u64;
        for (tex, ms) in &self.frames {
            if t < *ms as u64 {
                ui.ctx().request_repaint_after(Duration::from_millis(*ms as u64 - t));
                return tex;
            }
            t -= *ms as u64;
        }
        &self.frames[0].0
    }
}

/// Decoded pictures by message, dropped when the app locks.
#[derive(Default)]
pub struct Pictures(HashMap<u64, Option<Picture>>, HashMap<u64, Option<std::time::Duration>>);

impl Pictures {
    /// `bytes` runs only the first time `key` is seen.
    pub fn get(&mut self, ctx: &egui::Context, key: u64, gif: bool, bytes: impl FnOnce() -> Option<Vec<u8>>) -> Option<&Picture> {
        // shortcut: decoded on the UI thread the first time it is shown; move to a worker if chats full of photos stutter.
        self.0.entry(key).or_insert_with(|| bytes().and_then(|b| Picture::decode(ctx, key, &b, gif))).as_ref()
    }

    /// How long a voice message is; `find` runs only the first time `key` is seen.
    pub fn length(&mut self, key: u64, find: impl FnOnce() -> Option<std::time::Duration>) -> Option<std::time::Duration> {
        *self.1.entry(key).or_insert_with(find)
    }
}

// ---------- stickers: drawn from tools/stickers/sheet.png, the phone has the same files ----------

pub const STICKERS: [&str; 6] = ["boo", "wink", "love", "laugh", "sad", "surprised"];

pub fn sticker_png(mood: &str) -> Vec<u8> {
    match mood {
        "wink" => &include_bytes!("../../assets/stickers/wink.png")[..],
        "love" => include_bytes!("../../assets/stickers/love.png"),
        "laugh" => include_bytes!("../../assets/stickers/laugh.png"),
        "sad" => include_bytes!("../../assets/stickers/sad.png"),
        "surprised" => include_bytes!("../../assets/stickers/surprised.png"),
        _ => include_bytes!("../../assets/stickers/boo.png"),
    }
    .to_vec()
}

// ---------- emoji ----------

/// Shown in the picker if the fonts on this computer can draw them.
pub const EMOJI: &str = "😀😃😄😁😆😅🤣😂🙂🙃😉😊😇🥰😍🤩😘😗😚😋😛😜🤪😝🤑🤗🤭🤫🤔🤐🤨😐😑😶😏😒🙄😬🤥😌😔😪🤤😴😷🤒🤕🤢🤮🤧🥵🥶🥴😵🤯🤠🥳😎🤓🧐😕😟🙁😮😯😲😳🥺😦😧😨😰😥😢😭😱😖😣😞😓😩😫🥱😤😡😠🤬😈👿💀💩🤡👻👽👾🤖😺😸😹😻😼😽🙀😿😾\
👋🤚🖐✋🖖👌🤏✌🤞🤟🤘🤙👈👉👆👇☝👍👎✊👊🤛🤜👏🙌👐🤲🤝🙏✍💪👀👂👃🧠👄💋\
💘💝💖💗💓💞💕💟❣💔❤🧡💛💚💙💜🤎🖤🤍💯💢💥💫💦💨💬💭💤\
🐶🐱🐭🐹🐰🦊🐻🐼🐨🐯🦁🐮🐷🐸🐵🐔🐧🐦🐤🦆🦅🦉🐺🐗🐴🦄🐝🐛🦋🐌🐞🐢🐍🐙🦑🦀🐠🐟🐬🐳🦈🐊🌵🎄🌲🌳🌴🌱🌿🍀🌸🌺🌻🌞🌝🌚🌙⭐🌟✨⚡🔥🌈☁❄⛄🌊\
🍏🍎🍐🍊🍋🍌🍉🍇🍓🍈🍒🍑🥭🍍🥥🥝🍅🥑🌽🥕🍞🧀🍗🍖🌭🍔🍟🍕🥪🌮🌯🍜🍝🍣🍤🍚🍙🍦🍩🍪🎂🍰🍫🍬🍭☕🍵🍶🍺🍻🥂🍷🍸🍹\
⚽🏀🏈⚾🎾🏐🏓🏸🥊🎮🎲🎯🎳🎸🎹🎤🎧🎬🎨🏆🥇🎉🎊🎈🎁🚗🚕🚌🚓🚑🚒🚲🛵✈🚀🚁⛵🏠🏢🏫🏥🏰🗼⛰🏖🏝📱💻⌨🖥🖨📷📹🔒🔓🔑💡📌📎✂📝📚💰💳📦⏰⌛✅❌❓❗➕➖✔🔔🔕";

// ---------- webcam ----------

#[derive(Default)]
pub struct CameraState {
    /// Latest frame, upright RGB. Photos live only in memory.
    pub frame: Option<image::RgbImage>,
    pub error: bool,
}

pub struct Camera {
    pub state: Arc<Mutex<CameraState>>,
    stop: Arc<AtomicBool>,
}

impl Camera {
    pub fn open(ctx: egui::Context) -> Self {
        let state = Arc::new(Mutex::new(CameraState::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (s, quit) = (state.clone(), stop.clone());
        std::thread::spawn(move || {
            if capture(&s, &quit, &ctx).is_none() {
                s.lock().unwrap().error = true;
                ctx.request_repaint();
            }
        });
        Camera { state, stop }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn capture(state: &Mutex<CameraState>, stop: &AtomicBool, ctx: &egui::Context) -> Option<()> {
    use nokhwa::pixel_format::RgbFormat;
    use nokhwa::utils::{CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType};
    // For trying things out without filming anyone.
    #[cfg(debug_assertions)]
    if std::env::var_os("GHOSTING_FAKE_CALL").is_some() {
        for n in 0u32.. {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            state.lock().unwrap().frame = Some(image::RgbImage::from_fn(640, 480, |x, y| image::Rgb([(x / 3) as u8, (y / 2) as u8, if (x + n * 8) % 640 < 60 { 255 } else { 90 }])));
            ctx.request_repaint();
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        return Some(());
    }
    let format = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
    let mut cam = nokhwa::Camera::new(CameraIndex::Index(0), format).ok()?;
    cam.open_stream().ok()?;
    let mut bad = 0;
    while !stop.load(Ordering::Relaxed) {
        let f = cam.frame().ok()?;
        let (w, h) = (f.resolution().width(), f.resolution().height());
        let rgb = match f.source_frame_format() {
            FrameFormat::MJPEG => image::load_from_memory(f.buffer()).ok().map(|i| i.into_rgb8()),
            FrameFormat::YUYV => nokhwa::utils::yuyv422_to_rgb(f.buffer(), false).ok().and_then(|v| image::RgbImage::from_raw(w, h, v)),
            FrameFormat::RAWRGB => image::RgbImage::from_raw(w, h, f.buffer().to_vec()),
            FrameFormat::NV12 => {
                let mut out = vec![0; (w * h * 3) as usize];
                nokhwa::utils::buf_nv12_to_rgb(f.resolution(), f.buffer(), &mut out, false).ok().and_then(|()| image::RgbImage::from_raw(w, h, out))
            }
            _ => None,
        };
        match rgb {
            Some(rgb) => {
                state.lock().unwrap().frame = Some(rgb);
                ctx.request_repaint();
                bad = 0;
            }
            None => bad += 1,
        }
        if bad > 30 {
            return None;
        }
    }
    let _ = cam.stop_stream();
    Some(())
}

/// A picture ready to send.
pub fn photo(img: DynamicImage) -> Option<(String, Vec<u8>)> {
    let (ext, bytes) = encode(img)?;
    Some((photo_name(ext), bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stickers_render_and_cleaning_drops_metadata() {
        for mood in STICKERS {
            assert!(decode(&sticker_png(mood)).is_some(), "{mood}");
        }
        // A JPEG with an EXIF block comes out without it, under a neutral name.
        let mut jpeg = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(4, 4).write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
        let mut bytes = jpeg.into_inner();
        bytes.splice(2..2, [&[0xFF, 0xE1, 0x00, 0x10][..], b"Exif\0\0SECRETGPS"].concat().into_iter().take(18));
        let (name, out) = clean_image("home_address.jpg", bytes).unwrap();
        assert!(name.starts_with("photo_") && name.ends_with(".jpg"));
        assert!(!out.windows(6).any(|w| w == b"SECRET"));
        assert!(clean_image("x.png", b"not a picture".to_vec()).is_none());
        // The worst there is: noise.
        let mut n = 1u32;
        let noise = image::RgbImage::from_fn(2000, 1500, |_, _| { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); image::Rgb([(n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8]) });
        let mut png = Cursor::new(Vec::new());
        noise.write_to(&mut png, image::ImageFormat::Png).unwrap();
        assert!(decode(&for_report(png.get_ref()).unwrap()).is_some());
    }
}
