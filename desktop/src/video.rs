//! Plays a video from memory with the decoders Windows already has (Media Foundation), so a decrypted video
//! is never written to disk for another program to open.

use eframe::egui::ColorImage;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Shared {
    /// Newest picture, taken by the UI.
    pub frame: Option<ColorImage>,
    /// Seconds.
    pub at: f64,
    pub total: f64,
    pub paused: bool,
    pub ended: bool,
    pub error: bool,
    seek: Option<f64>,
    stop: bool,
}

pub struct Video {
    pub state: Arc<Mutex<Shared>>,
}

impl Video {
    pub fn open(ctx: eframe::egui::Context, bytes: Vec<u8>) -> Self {
        let state: Arc<Mutex<Shared>> = Default::default();
        let s = state.clone();
        std::thread::spawn(move || {
            if imp::play(&bytes, &s, &ctx).is_err() {
                s.lock().unwrap().error = true;
            }
            ctx.request_repaint();
        });
        Video { state }
    }

    pub fn toggle(&self) {
        let mut s = self.state.lock().unwrap();
        if s.ended {
            (s.seek, s.ended, s.paused) = (Some(0.0), false, false);
        } else {
            s.paused = !s.paused;
        }
    }

    pub fn seek(&self, to: f64) {
        let mut s = self.state.lock().unwrap();
        (s.seek, s.ended) = (Some(to), false);
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.state.lock().unwrap().stop = true;
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn play(_: &[u8], _: &std::sync::Mutex<super::Shared>, _: &eframe::egui::Context) -> Result<(), ()> {
        Err(()) // shortcut: only Windows plays video inside the app; elsewhere save the file
    }
}

#[cfg(windows)]
mod imp {
    use super::Shared;
    use eframe::egui::{Color32, ColorImage, Context};
    use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Player, SampleRate, Source};
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use windows::core::{Error, Result, GUID};
    use windows::Win32::Foundation::E_FAIL;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::UI::Shell::SHCreateMemStream;

    /// Decoded ahead of what is shown, in seconds.
    const AHEAD: f64 = 0.25;
    const TICKS: f64 = 1e7;
    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

    #[derive(Default)]
    struct Queue {
        samples: VecDeque<i16>,
        /// Whole frames handed to the sound card.
        played: u64,
        paused: bool,
        closed: bool,
    }

    /// The sound card pulls from here; how much it took is the clock the pictures follow.
    struct Feed {
        q: Arc<Mutex<Queue>>,
        channels: u16,
        rate: u32,
        /// Rest of the frame being played, so silence never swaps left and right.
        frame: VecDeque<i16>,
    }

    impl Iterator for Feed {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if self.frame.is_empty() {
                let mut q = self.q.lock().unwrap();
                if q.closed {
                    return None;
                }
                let n = self.channels as usize;
                if q.paused || q.samples.len() < n {
                    self.frame.extend(std::iter::repeat_n(0, n));
                } else {
                    self.frame.extend(q.samples.drain(..n));
                    q.played += 1;
                }
            }
            self.frame.pop_front().map(|s| s as f32 / 32768.0)
        }
    }

    impl Source for Feed {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> ChannelCount {
            ChannelCount::new(self.channels).expect("checked")
        }
        fn sample_rate(&self) -> SampleRate {
            SampleRate::new(self.rate).expect("checked")
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }

    struct Sound {
        q: Arc<Mutex<Queue>>,
        rate: u32,
        _player: Player,
        _out: MixerDeviceSink,
    }

    impl Sound {
        fn open(channels: u16, rate: u32) -> Option<Self> {
            if channels == 0 || channels > 8 || !(8000..=192_000).contains(&rate) {
                return None;
            }
            let mut out = DeviceSinkBuilder::open_default_sink().ok()?;
            out.log_on_drop(false);
            let player = Player::connect_new(out.mixer());
            let q: Arc<Mutex<Queue>> = Default::default();
            player.append(Feed { q: q.clone(), channels, rate, frame: VecDeque::new() });
            Some(Sound { q, rate, _player: player, _out: out })
        }
    }

    impl Drop for Sound {
        fn drop(&mut self) {
            self.q.lock().unwrap().closed = true;
        }
    }

    /// How the pictures lie in memory.
    struct Layout {
        width: usize,
        height: usize,
        stride: isize,
        turn: u32,
    }

    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
                CoUninitialize();
            }
        }
    }

    fn media_type(major: GUID, sub: GUID) -> Result<IMFMediaType> {
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &major)?;
            t.SetGUID(&MF_MT_SUBTYPE, &sub)?;
            Ok(t)
        }
    }

    fn layout(r: &IMFSourceReader, turn: u32) -> Result<Layout> {
        unsafe {
            let t = r.GetCurrentMediaType(VIDEO)?;
            let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (full, mut width, mut height) = ((size >> 32) as usize, (size >> 32) as usize, size as u32 as usize);
            // Encoders round the size up; this is the part meant to be seen.
            let mut area = [0u8; 16];
            if t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None).is_ok() {
                let n = |i: usize| u32::from_le_bytes(area[i..i + 4].try_into().expect("4")) as usize;
                if area[..8] == [0; 8] && (1..=width).contains(&n(8)) && (1..=height).contains(&n(12)) {
                    (width, height) = (n(8), n(12));
                }
            }
            if width == 0 || height == 0 || width > 8192 || height > 8192 {
                return Err(Error::from_hresult(E_FAIL));
            }
            let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(full as isize * 4, |s| s as i32 as isize);
            Ok(Layout { width, height, stride, turn })
        }
    }

    /// Straightens the picture and halves it until it is no larger than a screen needs.
    fn picture(data: &[u8], l: &Layout) -> Option<ColorImage> {
        let step = (l.width.max(l.height)).div_ceil(1920);
        let (w, h) = (l.width / step, l.height / step);
        let row = l.stride.unsigned_abs();
        // The aperture may be shorter than what is stored, which matters when the last row comes first.
        let rows = data.len() / row.max(1);
        if row < l.width * 4 || rows < l.height {
            return None;
        }
        let at = |x: usize, y: usize| {
            let y = if l.stride < 0 { rows - 1 - y * step } else { y * step };
            let i = y * row + x * step * 4;
            Color32::from_rgb(data[i + 2], data[i + 1], data[i])
        };
        let (ow, oh) = if l.turn % 180 == 0 { (w, h) } else { (h, w) };
        let mut px = Vec::with_capacity(ow * oh);
        for y in 0..oh {
            for x in 0..ow {
                px.push(match l.turn {
                    90 => at(y, h - 1 - x),
                    180 => at(w - 1 - x, h - 1 - y),
                    270 => at(w - 1 - y, x),
                    _ => at(x, y),
                });
            }
        }
        Some(ColorImage::new([ow, oh], px))
    }

    pub fn play(bytes: &[u8], shared: &Mutex<Shared>, ctx: &Context) -> Result<()> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        }
        let _com = Com;
        let stream = unsafe { SHCreateMemStream(Some(bytes)) }.ok_or_else(|| Error::from_hresult(E_FAIL))?;
        let reader = unsafe {
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 1)?;
            let attrs = attrs.ok_or_else(|| Error::from_hresult(E_FAIL))?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            MFCreateSourceReaderFromByteStream(&MFCreateMFByteStreamOnStream(&stream)?, &attrs)?
        };
        let (turn, total, sound);
        unsafe {
            turn = reader.GetNativeMediaType(VIDEO, 0)?.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0);
            reader.SetCurrentMediaType(VIDEO, None, &media_type(MFMediaType_Video, MFVideoFormat_RGB32)?)?;
            total = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).and_then(|v| u64::try_from(&v)).unwrap_or(0) as f64 / TICKS;
            // No sound, a silent video or no speakers: the pictures still play.
            sound = (|| {
                reader.SetCurrentMediaType(AUDIO, None, &media_type(MFMediaType_Audio, MFAudioFormat_PCM).ok()?).ok()?;
                let t = reader.GetCurrentMediaType(AUDIO).ok()?;
                (t.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).ok()? == 16).then_some(())?;
                Sound::open(t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).ok()? as u16, t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).ok()?)
            })();
            if sound.is_none() {
                let _ = reader.SetStreamSelection(AUDIO, false);
            }
        }
        shared.lock().unwrap().total = total;
        let mut lay = layout(&reader, turn)?;
        let mut frames: VecDeque<(f64, Vec<u8>)> = VecDeque::new();
        let (mut clock, mut last, mut played, mut read_to, mut eof) = (0.0f64, Instant::now(), 0u64, 0.0f64, false);
        loop {
            let (paused, seek) = {
                let mut s = shared.lock().unwrap();
                if s.stop {
                    return Ok(());
                }
                (s.paused || s.ended, s.seek.take())
            };
            if let Some(to) = seek {
                let to = to.clamp(0.0, (total - 0.1).max(0.0));
                unsafe { reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((to * TICKS) as i64))? };
                frames.clear();
                if let Some(s) = &sound {
                    s.q.lock().unwrap().samples.clear();
                }
                (clock, read_to, eof) = (to, to, false);
                shared.lock().unwrap().at = to;
            }

            // The sound card's own pace while there is sound, the computer's clock otherwise.
            let dt = last.elapsed().as_secs_f64();
            last = Instant::now();
            let mut heard = false;
            if let Some(s) = &sound {
                let mut q = s.q.lock().unwrap();
                q.paused = paused;
                heard = !q.samples.is_empty();
                if heard && !paused {
                    clock += (q.played - played) as f64 / s.rate as f64;
                }
                played = q.played;
            }
            if !heard && !paused {
                clock += dt;
            }

            if !eof && read_to < clock + AHEAD {
                let (mut index, mut flags, mut ts, mut sample) = (0u32, 0u32, 0i64, None);
                unsafe {
                    reader.ReadSample(MF_SOURCE_READER_ANY_STREAM.0 as u32, 0, Some(&mut index), Some(&mut flags), Some(&mut ts), Some(&mut sample))?;
                    eof = flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0;
                    let video = reader.GetCurrentMediaType(index)?.GetGUID(&MF_MT_MAJOR_TYPE)? == MFMediaType_Video;
                    if video && flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                        lay = layout(&reader, turn)?;
                    }
                    if let Some(sample) = sample {
                        let buf = sample.ConvertToContiguousBuffer()?;
                        let (mut p, mut len) = (std::ptr::null_mut(), 0);
                        buf.Lock(&mut p, None, Some(&mut len))?;
                        let data = std::slice::from_raw_parts(p, len as usize);
                        let ts = ts as f64 / TICKS;
                        if video {
                            frames.push_back((ts, data.to_vec()));
                            read_to = ts;
                        } else if let Some(s) = &sound {
                            s.q.lock().unwrap().samples.extend(data.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
                            // A track cut off early must not hold the pictures up.
                            read_to = read_to.max(ts - AHEAD);
                        }
                        buf.Unlock()?;
                    }
                }
            }

            let mut due = None;
            while frames.front().is_some_and(|(t, _)| *t <= clock) {
                due = frames.pop_front();
            }
            let mut s = shared.lock().unwrap();
            if let Some((_, data)) = due {
                drop(s);
                let pic = picture(&data, &lay);
                s = shared.lock().unwrap();
                s.frame = pic.or(s.frame.take());
                ctx.request_repaint();
            }
            s.at = if total > 0.0 { clock.min(total) } else { clock };
            if eof && frames.is_empty() && !s.ended {
                // Not before the last of the sound was heard.
                s.ended = !heard && clock >= total;
                if s.ended {
                    ctx.request_repaint();
                }
            }
            let rest = s.ended || paused || eof || read_to >= clock + AHEAD;
            drop(s);
            if rest {
                std::thread::sleep(Duration::from_millis(if paused { 30 } else { 4 }));
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Set GHOSTING_VIDEO to a file to check a real one: its first picture is written next to it as PNG.
    #[test]
    fn junk_fails_and_a_real_file_plays() {
        let v = Video::open(Default::default(), b"not a video".to_vec());
        let wait = |v: &Video, what: &str, done: &dyn Fn(&Shared) -> bool| {
            let t = Instant::now();
            while !done(&v.state.lock().unwrap()) {
                assert!(t.elapsed() < Duration::from_secs(20), "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait(&v, "error", &|s| s.error);
        let Ok(path) = std::env::var("GHOSTING_VIDEO") else { return };
        for path in path.split(';') {
            let v = Video::open(Default::default(), std::fs::read(path).unwrap());
            let t = Instant::now();
            wait(&v, "picture", &|s| s.frame.is_some() || s.error);
            let f = v.state.lock().unwrap().frame.take().unwrap_or_else(|| panic!("{path} does not play"));
            image::RgbaImage::from_raw(f.resolution()[0] as u32, f.resolution()[1] as u32, f.pixels().iter().flat_map(|p| p.to_array()).collect()).unwrap().save(format!("{path}.png")).unwrap();
            wait(&v, "end", &|s| s.ended);
            let total = v.state.lock().unwrap().total;
            println!("{path}: {:?}, {total:.2} s long, took {:.2} s", f.resolution(), t.elapsed().as_secs_f64());
            v.seek(total / 2.0);
            wait(&v, "seek", &|s| !s.ended && s.at >= total / 2.0);
            wait(&v, "end again", &|s| s.ended);
        }
    }
}
