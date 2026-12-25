//! Playing sounds and recording voice messages. Both stay in memory, nothing touches the disk.

use rodio::microphone::MicrophoneBuilder;
use rodio::source::SeekError;
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Player, SampleRate, Source};
use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 16-bit mono at 16 kHz: this stays under the 15 MB a file may have.
pub const MAX_VOICE: Duration = Duration::from_secs(8 * 60);
const VOICE_RATE: u32 = 16_000;

/// The file came from someone else: a decoder that panics on it ends the sound, not the app.
struct Safe(rodio::Decoder<Cursor<Vec<u8>>>);

impl Iterator for Safe {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        catch_unwind(AssertUnwindSafe(|| self.0.next())).unwrap_or(None)
    }
}

impl Source for Safe {
    fn current_span_len(&self) -> Option<usize> {
        self.0.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.0.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.0.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.0.total_duration()
    }
    fn try_seek(&mut self, at: Duration) -> Result<(), SeekError> {
        catch_unwind(AssertUnwindSafe(|| self.0.try_seek(at))).unwrap_or(Ok(()))
    }
}

/// One sound at a time.
pub struct Playing {
    /// Which attachment.
    pub key: u64,
    player: Player,
    total: Option<Duration>,
    _out: MixerDeviceSink,
}

impl Playing {
    pub fn start(key: u64, bytes: Vec<u8>) -> Option<Self> {
        let source = Safe(catch_unwind(AssertUnwindSafe(|| rodio::Decoder::builder().with_byte_len(bytes.len() as u64).with_data(Cursor::new(bytes)).with_seekable(true).build().ok())).ok()??);
        let mut out = DeviceSinkBuilder::open_default_sink().ok()?;
        out.log_on_drop(false);
        let player = Player::connect_new(out.mixer());
        let total = source.total_duration().filter(|d| !d.is_zero());
        player.append(source);
        Some(Playing { key, player, total, _out: out })
    }

    pub fn toggle(&self) {
        if self.player.is_paused() {
            self.player.play();
        } else {
            self.player.pause();
        }
    }

    pub fn paused(&self) -> bool {
        self.player.is_paused()
    }

    pub fn done(&self) -> bool {
        self.player.empty()
    }

    pub fn position(&self) -> Duration {
        self.player.get_pos()
    }

    pub fn total(&self) -> Option<Duration> {
        self.total
    }

    pub fn seek(&self, part: f32) {
        if let Some(t) = self.total {
            let _ = self.player.try_seek(t.mul_f32(part.clamp(0.0, 0.99)));
        }
    }
}

/// Ringing, until it is dropped.
pub struct Tone {
    pub incoming: bool,
    _player: Player,
    _out: MixerDeviceSink,
}

impl Tone {
    /// `incoming`: someone calls me; otherwise what I hear while it rings there.
    pub fn start(incoming: bool) -> Option<Self> {
        // Nobody wants to hear it while things are tried out.
        #[cfg(debug_assertions)]
        if std::env::var_os("GHOSTING_FAKE_CALL").is_some() {
            return None;
        }
        let mut out = DeviceSinkBuilder::open_default_sink().ok()?;
        out.log_on_drop(false);
        let player = Player::connect_new(out.mixer());
        let one = std::num::NonZero::new(1).expect("one");
        player.append(rodio::buffer::SamplesBuffer::new(one, SampleRate::new(VOICE_RATE).expect("rate"), ringing(incoming)).repeat_infinite());
        Some(Tone { incoming, _player: player, _out: out })
    }
}

/// Four seconds of it: a little tune, or the tone of a telephone.
fn ringing(incoming: bool) -> Vec<f32> {
    let tune: &[(f32, f32, f32)] = if incoming { &[(0.0, 659.3, 0.5), (0.22, 784.0, 0.5), (0.44, 987.8, 0.9), (1.1, 784.0, 0.5), (1.32, 987.8, 1.1)] } else { &[(0.0, 425.0, 1.0)] };
    let mut v = vec![0.0f32; VOICE_RATE as usize * 4];
    for &(at, hz, long) in tune {
        for i in 0..(long * VOICE_RATE as f32) as usize {
            let t = i as f32 / VOICE_RATE as f32;
            // Soft at both ends, so it doesn't click; the tune fades like a bell.
            let edge = (t / 0.01).min(1.0) * ((long - t) / 0.03).min(1.0);
            let loud = if incoming { 0.22 * (-3.5 * t).exp() } else { 0.09 };
            v[(at * VOICE_RATE as f32) as usize + i] += (t * hz * std::f32::consts::TAU).sin() * loud * edge;
        }
    }
    v
}

#[derive(Default)]
struct Take {
    samples: Vec<i16>,
    level: f32,
    error: bool,
}

/// The microphone, open from `start` until it is dropped.
pub struct Recorder {
    take: Arc<Mutex<Take>>,
    stop: Arc<AtomicBool>,
}

impl Recorder {
    pub fn start() -> Self {
        let r = Recorder { take: Default::default(), stop: Default::default() };
        let (take, stop) = (r.take.clone(), r.stop.clone());
        std::thread::spawn(move || {
            if record(&take, &stop).is_none() {
                take.lock().unwrap().error = true;
            }
        });
        r
    }

    pub fn length(&self) -> Duration {
        Duration::from_secs_f64(self.take.lock().unwrap().samples.len() as f64 / VOICE_RATE as f64)
    }

    /// Loudness just now, 0 to 1.
    pub fn level(&self) -> f32 {
        self.take.lock().unwrap().level
    }

    pub fn failed(&self) -> bool {
        self.take.lock().unwrap().error
    }

    /// A WAV file, or None if nothing was said.
    // shortcut: uncompressed speech, about 2 MB a minute; encode AAC with Media Foundation if that gets too big.
    pub fn finish(self) -> Option<Vec<u8>> {
        let samples = std::mem::take(&mut self.take.lock().unwrap().samples);
        (samples.len() > VOICE_RATE as usize / 2).then(|| wav(&samples))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn record(take: &Mutex<Take>, stop: &AtomicBool) -> Option<()> {
    let mut mic = MicrophoneBuilder::new().default_device().ok()?.default_config().ok()?.open_stream().ok()?;
    let (channels, rate) = (mic.channels().get() as usize, mic.sample_rate().get());
    let mut down = Resampler::new(rate);
    let mut chunk = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let mut sum = 0.0;
        for _ in 0..channels {
            sum += mic.next()?;
        }
        if let Some(s) = down.push(sum / channels as f32) {
            chunk.push((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16);
        }
        if chunk.len() >= VOICE_RATE as usize / 30 {
            let mut t = take.lock().unwrap();
            t.level = chunk.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32 / i16::MAX as f32;
            t.samples.append(&mut chunk);
            if t.samples.len() as u64 >= MAX_VOICE.as_secs() * VOICE_RATE as u64 {
                break;
            }
        }
    }
    Some(())
}

/// Averages what falls into each output step: enough of a low-pass for speech.
struct Resampler {
    step: f64,
    at: f64,
    sum: f32,
    n: f32,
    last: f32,
}

impl Resampler {
    fn new(rate: u32) -> Self {
        Resampler { step: VOICE_RATE as f64 / rate as f64, at: 0.0, sum: 0.0, n: 0.0, last: 0.0 }
    }

    /// At most one sample out per sample in; a microphone below 16 kHz would play too fast, and none are.
    fn push(&mut self, s: f32) -> Option<f32> {
        self.sum += s;
        self.n += 1.0;
        self.at += self.step;
        if self.at < 1.0 {
            return None;
        }
        self.at -= 1.0;
        self.last = self.sum / self.n;
        (self.sum, self.n) = (0.0, 0.0);
        Some(self.last)
    }
}

fn wav(samples: &[i16]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(VOICE_RATE.to_le_bytes());
    out.extend((VOICE_RATE * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend(bytes.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_decodes_at_the_right_length() {
        let mut down = Resampler::new(44_100);
        let samples: Vec<i16> = (0..44_100).filter_map(|i| down.push((i as f32 * 0.05).sin())).map(|s| (s * 9000.0) as i16).collect();
        assert!((15_990..=16_010).contains(&samples.len()), "{}", samples.len());
        let d = rodio::Decoder::new(Cursor::new(wav(&samples))).unwrap();
        assert_eq!((d.sample_rate().get(), d.channels().get()), (16_000, 1));
        assert_eq!(d.count(), samples.len());
        assert!(rodio::Decoder::new(Cursor::new(b"RIFFjunkjunkjunk".to_vec())).is_err());
    }
}
