//! Showing this screen, or one window of it, in a call. The pictures go straight into the call and are kept nowhere.
use eframe::egui::{ColorImage, Context};
use libwebrtc::desktop_capturer::{CaptureError, CaptureSource, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions, DesktopFrame};
use libwebrtc::video_frame::{NV12Buffer, VideoFrame, VideoRotation};
use libwebrtc::video_source::native::NativeVideoSource;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Something that can be shown.
#[derive(Clone)]
pub struct Source {
    what: CaptureSource,
    pub window: bool,
    pub title: String,
}

#[derive(Default)]
pub struct State {
    /// What the others see, small.
    pub frame: Option<ColorImage>,
    /// The window was closed, or Windows doesn't allow it.
    pub over: bool,
}

/// Goes on for as long as this lives.
pub struct Share {
    pub state: Arc<Mutex<State>>,
    /// The longest side of what is sent, and how many a second.
    pub size: Arc<AtomicU32>,
    pub rate: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
}

fn capturer(window: bool) -> Option<DesktopCapturer> {
    let mut o = DesktopCapturerOptions::new(if window { DesktopCaptureSourceType::Window } else { DesktopCaptureSourceType::Screen });
    o.set_include_cursor(true);
    DesktopCapturer::new(o)
}

/// Every screen, then every window but ours.
pub fn sources() -> Vec<Source> {
    let mut out = Vec::new();
    for window in [false, true] {
        let all = capturer(window).map(|c| c.get_source_list()).unwrap_or_default();
        out.extend(all.into_iter().map(|what| Source { window, title: what.title(), what }).filter(|s| !window || !s.title.trim().is_empty() && !hidden(s)));
    }
    out
}

/// Windows keeps some windows around that nobody sees, like those of sleeping apps.
#[cfg(windows)]
fn hidden(s: &Source) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    let mut cloaked = 0u32;
    // SAFETY: `cloaked` is as large as we say, and lives longer than the call.
    let r = unsafe { DwmGetWindowAttribute(hwnd(s), DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4) };
    r.is_ok() && cloaked != 0
}

/// The thread and the process a window belongs to: none once it is closed.
#[cfg(windows)]
fn owner(s: &Source) -> Option<(u32, u32)> {
    let mut process = 0;
    // SAFETY: `process` lives longer than the call; a number that is no window's gives 0.
    let thread = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd(s), Some(&mut process)) };
    (s.window && thread != 0).then_some((thread, process))
}

#[cfg(windows)]
fn hwnd(s: &Source) -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(s.what.id() as usize as *mut _)
}

/// How it looks right now, small, for choosing. Without Windows' frame around it, which capturing would bring.
#[cfg(windows)]
pub fn look(s: &Source) -> Option<ColorImage> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsHungAppWindow};
    /// Not in the headers: also what a window draws with the graphics card.
    const FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
    // SAFETY: everything that is made here is let go of here, in the opposite order; the sizes are those of the buffers.
    unsafe {
        let (x, y, w, h) = if s.window {
            let mut r = RECT::default();
            GetWindowRect(hwnd(s), &mut r).ok()?;
            (0, 0, r.right - r.left, r.bottom - r.top)
        } else {
            // The library numbers screens the way this function does.
            let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            EnumDisplayDevicesW(PCWSTR::null(), s.what.id() as u32, &mut d, 0).ok().ok()?;
            let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            EnumDisplaySettingsW(PCWSTR(d.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m).ok().ok()?;
            let at = m.Anonymous1.Anonymous2.dmPosition;
            (at.x, at.y, m.dmPelsWidth as i32, m.dmPelsHeight as i32)
        };
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) || s.window && IsHungAppWindow(hwnd(s)).as_bool() {
            return None;
        }
        let (tw, th) = fit(w as u32, h as u32, 416);
        let screen = GetDC(None);
        let (big, small) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
        let (b, s_) = (CreateCompatibleBitmap(screen, if s.window { w } else { 1 }, if s.window { h } else { 1 }), CreateCompatibleBitmap(screen, tw as i32, th as i32));
        let (b0, s0) = (SelectObject(big, b.into()), SelectObject(small, s_.into()));
        SetStretchBltMode(small, HALFTONE);
        let from = if s.window { big } else { screen };
        let ok = (!s.window || PrintWindow(hwnd(s), big, FULL_CONTENT).as_bool()) && StretchBlt(small, 0, 0, tw as i32, th as i32, Some(from), x, y, w, h, SRCCOPY).as_bool();
        SelectObject(small, s0);
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: tw as i32, biHeight: -(th as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; (tw * th * 4) as usize];
        let got = ok && GetDIBits(small, s_, 0, th, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) == th as i32;
        SelectObject(big, b0);
        let _ = (DeleteObject(b.into()), DeleteObject(s_.into()), DeleteDC(big), DeleteDC(small), ReleaseDC(None, screen));
        // All black: it doesn't let itself be looked at.
        (got && px.chunks(4).any(|p| p[..3] != [0; 3])).then(|| ColorImage::new([tw as usize, th as usize], px.chunks(4).map(|p| eframe::egui::Color32::from_rgb(p[2], p[1], p[0])).collect()))
    }
}

#[cfg(not(windows))]
fn owner(_: &Source) -> Option<(u32, u32)> {
    None
}

#[cfg(not(windows))]
fn hidden(_: &Source) -> bool {
    false
}

#[cfg(not(windows))]
pub fn look(_: &Source) -> Option<ColorImage> {
    None
}

impl Share {
    pub fn start(source: Source, to: NativeVideoSource, ctx: Context) -> Share {
        let s = Share { state: Default::default(), size: Arc::new(AtomicU32::new(1920)), rate: Arc::new(AtomicU32::new(15)), stop: Default::default() };
        let (state, size, rate, stop) = (s.state.clone(), s.size.clone(), s.rate.clone(), s.stop.clone());
        std::thread::spawn(move || {
            let owner = owner(&source);
            if let Some(mut c) = capturer(source.window).filter(|_| !source.window || owner.is_some()) {
                let shown = source.clone();
                let gone = Arc::new(AtomicBool::new(false));
                let (g, s, x) = (gone.clone(), state.clone(), ctx.clone());
                let mut looked: Option<Instant> = None;
                c.start_capture(Some(source.what), move |r| match r {
                    Ok(f) => {
                        let look = looked.is_none_or(|t| t.elapsed() > Duration::from_millis(500));
                        if let Some(img) = send(&f, &to, size.load(Ordering::Relaxed), look) {
                            looked = Some(Instant::now());
                            s.lock().unwrap().frame = Some(img);
                            x.request_repaint();
                        }
                    }
                    // Nothing new to show, or minimized: the others keep the last picture.
                    Err(CaptureError::Temporary) => {}
                    Err(CaptureError::Permanent) => g.store(true, Ordering::Relaxed),
                });
                // The library says nothing when a window closes, and Windows gives its number to another one some day.
                while !stop.load(Ordering::Relaxed) && !gone.load(Ordering::Relaxed) && self::owner(&shown) == owner {
                    let next = Instant::now() + Duration::from_millis(1000 / rate.load(Ordering::Relaxed).max(1) as u64);
                    c.capture_frame();
                    std::thread::sleep(next.saturating_duration_since(Instant::now()));
                }
            }
            state.lock().unwrap().over = true;
            ctx.request_repaint();
        });
        s
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// `w` and `h` made smaller, so that the longer is at most `most`. The encoder wants even sides.
fn fit(w: u32, h: u32, most: u32) -> (u32, u32) {
    let long = w.max(h).max(1);
    let by = |v: u32| ((v as u64 * most.min(long) as u64 / long as u64) as u32).max(2) & !1;
    (by(w), by(h))
}

/// Returns a small copy if one is wanted.
fn send(f: &DesktopFrame, to: &NativeVideoSource, most: u32, small: bool) -> Option<ColorImage> {
    let (w, h, stride, data) = (f.width().max(0) as u32 & !1, f.height().max(0) as u32 & !1, f.stride(), f.data());
    if w < 2 || h < 2 || stride < w * 4 || data.len() < (stride * h) as usize {
        return None;
    }
    let mut b = NV12Buffer::new(w, h);
    let (sy, suv) = b.strides();
    let (y, uv) = b.data_mut();
    libwebrtc::native::yuv_helper::argb_to_nv12(data, stride, y, sy, uv, suv, w as i32, h as i32);
    let (tw, th) = fit(w, h, most);
    if (tw, th) != (w, h) {
        b = b.scale(tw as i32, th as i32);
    }
    to.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, b));
    small.then(|| {
        let (tw, th) = fit(w, h, 416);
        let at = |x: u32, y: u32| ((y * h / th) * stride + (x * w / tw) * 4) as usize;
        ColorImage::new([tw as usize, th as usize], (0..tw * th).map(|i| {
            let p = &data[at(i % tw, i / tw)..];
            eframe::egui::Color32::from_rgb(p[2], p[1], p[0])
        }).collect())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use libwebrtc::video_source::VideoResolution;

    #[test]
    fn pictures_get_smaller_but_keep_their_shape() {
        assert_eq!(fit(3840, 2160, 1920), (1920, 1080));
        assert_eq!(fit(1080, 1920, 1280), (720, 1280));
        assert_eq!(fit(801, 600, 1920), (800, 600));
        assert_eq!(fit(4000, 1, 1280), (1280, 2));
    }

    /// Looks at numbers only, never at what is on the screen.
    #[test]
    #[ignore = "captures the real screen"]
    fn the_real_screen_is_captured() {
        let run = tokio::runtime::Runtime::new().unwrap();
        let _in = run.enter();
        let all = sources();
        for s in &all {
            println!("window {} id {:x} display {} title {}", s.window, s.what.id(), s.what.display_id(), if s.window { s.title.chars().count().to_string() } else { format!("{:?}", s.title) });
        }
        let to = NativeVideoSource::new(VideoResolution { width: 1280, height: 720 }, true);
        // A window can only be tried with one that is called so: nobody else's is looked at.
        let some: Vec<&Source> = all.iter().filter(|s| !s.window || s.title == "ghosting-probe").collect();
        let looks: Vec<Option<ColorImage>> = some.iter().map(|s| look(s)).collect();
        let far = |a: &ColorImage, b: &ColorImage| {
            let dist = |(a, b): (&eframe::egui::Color32, &eframe::egui::Color32)| (0..3).map(|i| a[i].abs_diff(b[i]) as f32).sum::<f32>() / 3.0;
            if a.resolution() != b.resolution() { 255.0 } else { a.pixels().iter().zip(b.pixels()).map(dist).sum::<f32>() / a.pixels().len() as f32 }
        };
        for (i, s) in some.iter().enumerate() {
            let share = Share::start((*s).clone(), to.clone(), Context::default());
            let (mut n, mut first, begun) = (0, None, Instant::now());
            while begun.elapsed() < Duration::from_secs(3) {
                if let Some(f) = share.state.lock().unwrap().frame.take() {
                    n += 1;
                    first.get_or_insert(f);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let first = first.expect("a picture");
            let d: Vec<f32> = looks.iter().map(|l| l.as_ref().map_or(255.0, |l| far(l, &first))).collect();
            println!("window {}: {n} small pictures of {:?}, over {}, differs from the pictures to choose from by {d:.1?}", s.window, first.resolution(), share.state.lock().unwrap().over);
            // What is chosen is what is shown. Things move a little in between.
            assert!(n >= 4 && d.iter().enumerate().all(|(j, v)| j == i || d[i] < *v), "{d:?}");
        }
    }
}
