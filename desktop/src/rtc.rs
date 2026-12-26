//! The sound and picture of a call: libwebrtc, the same library browsers and phones use. Everything goes through
//! our TURN server, so the other side never learns this computer's address, and DTLS-SRTP protects it on the way.
//! Every frame is also encrypted (AES-GCM) with a key that came through the chat's own, post-quantum session.

use eframe::egui::{ColorImage, Context};
use libwebrtc::native::frame_cryptor::{EncryptionAlgorithm, FrameCryptor, KeyDerivationAlgorithm, KeyProvider, KeyProviderOptions};
use libwebrtc::peer_connection::{AnswerOptions, BitrateSettings, IceGatheringState, OfferOptions, PeerConnection, PeerConnectionState};
use libwebrtc::peer_connection_factory::{native::PeerConnectionFactoryExt, ContinualGatheringPolicy, IceServer, IceTransportsType, PeerConnectionFactory, RtcConfiguration};
use libwebrtc::prelude::*;
use libwebrtc::session_description::{SdpType, SessionDescription};
use libwebrtc::video_frame::{I420Buffer, VideoFormatType, VideoRotation};
use libwebrtc::video_source::{native::NativeVideoSource, VideoResolution};
use libwebrtc::video_stream::native::NativeVideoStream;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_stream::StreamExt;

/// Enough for a clear picture at 720p; our server carries it twice.
pub const ALONE: u32 = 1_500_000;

#[derive(Default)]
pub struct Shared {
    /// My half of the agreement, ready to be sent.
    pub sdp: Option<String>,
    pub up: bool,
    pub failed: bool,
    /// Since when nothing comes through, though it may come back by itself.
    pub down: Option<Instant>,
    /// Newest picture of the other side.
    pub frame: Option<ColorImage>,
    /// How loud the other side is, 0 to 1, and whether that is being asked for.
    level: (f32, bool),
    /// How loud it got.
    #[cfg(any(test, debug_assertions))]
    loud: i16,
}

/// The microphone, the camera and the speaker, for every connection of a call. One for all of them, or the echo of
/// one person would be heard by the others.
pub struct Studio {
    factory: PeerConnectionFactory,
    mic: Option<RtcAudioTrack>,
    film: RtcVideoTrack,
    camera: NativeVideoSource,
    /// A screen is a picture of another kind: sharpness counts more than motion.
    screen_film: RtcVideoTrack,
    pub screen: NativeVideoSource,
    platform: bool,
    ctx: Context,
    run: tokio::runtime::Runtime,
}

/// A connection with one other person.
pub struct Rtc {
    pub state: Arc<Mutex<Shared>>,
    pc: PeerConnection,
    /// The picture that goes there, and what sends it as soon as that is there.
    film: Arc<Mutex<(RtcVideoTrack, Option<RtpSender>)>>,
    /// What it was last told: a screen or not, and how much it may send.
    told: (bool, u32),
    /// They encrypt for as long as they live.
    locks: Arc<Mutex<Vec<FrameCryptor>>>,
    ctx: Context,
    run: tokio::runtime::Handle,
}

/// Where the sound comes from. Tests make their own; so does a debug build with GHOSTING_FAKE_CALL set.
pub enum Mic {
    Device,
    #[cfg(any(test, debug_assertions))]
    Made(libwebrtc::audio_source::native::NativeAudioSource),
}

/// Sound packets of one size say nothing about what is being said.
fn even(sdp: &str) -> String {
    let Some(opus) = sdp.lines().find_map(|l| l.strip_prefix("a=rtpmap:")?.split_once(" opus/").map(|(n, _)| format!("a=fmtp:{n} "))) else { return sdp.into() };
    sdp.lines().map(|l| if l.starts_with(&opus) && !l.contains("cbr=1") { format!("{l};cbr=1\r\n") } else { format!("{l}\r\n") }).collect()
}

/// The addresses found go into the SDP itself (each under its own "m=" line), so one message each way is enough.
fn with_ways(sdp: &str, ways: &[(i32, String)]) -> String {
    let mut out = String::new();
    for (i, part) in sdp.split_inclusive("\r\n").fold(vec![String::new()], |mut v, l| {
        if l.starts_with("m=") {
            v.push(String::new());
        }
        v.last_mut().expect("one").push_str(l);
        v
    }).iter().enumerate() {
        out += part;
        for (_, w) in ways.iter().filter(|(m, _)| *m + 1 == i as i32) {
            out += &format!("a={}\r\n", w.trim_start_matches("a="));
        }
    }
    out
}

impl Studio {
    /// The microphone goes on.
    pub fn open(ctx: Context) -> Result<Studio, String> {
        #[cfg(debug_assertions)]
        if std::env::var_os("GHOSTING_FAKE_CALL").is_some() {
            let mic = libwebrtc::audio_source::native::NativeAudioSource::new(Default::default(), 48000, 1, 100);
            let s = Studio::new(ctx, Mic::Made(mic.clone()))?;
            s.run.spawn(hum(mic));
            return Ok(s);
        }
        Studio::new(ctx, Mic::Device)
    }

    fn new(ctx: Context, mic: Mic) -> Result<Studio, String> {
        let run = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().map_err(|e| e.to_string())?;
        let _in = run.enter();
        let factory = PeerConnectionFactory::default();
        let platform = matches!(mic, Mic::Device);
        if platform && !factory.acquire_platform_adm() {
            return Err("Couldn't use the microphone or the speaker".into());
        }
        if platform {
            // Both are off until asked for: the call would be silent, without any error.
            factory.set_adm_recording_enabled(true);
            factory.set_adm_playout_enabled(true);
        }
        let mic = match mic {
            Mic::Device => factory.create_device_audio_track("mic"),
            #[cfg(any(test, debug_assertions))]
            Mic::Made(s) => factory.create_audio_track("mic", s),
        };
        let camera = NativeVideoSource::new(VideoResolution { width: 1280, height: 720 }, false);
        let film = factory.create_video_track("camera", camera.clone());
        let screen = NativeVideoSource::new(VideoResolution { width: 1920, height: 1080 }, true);
        let screen_film = factory.create_video_track("screen", screen.clone());
        drop(_in);
        Ok(Studio { factory, mic: Some(mic), film, camera, screen_film, screen, platform, ctx, run })
    }

    pub fn mute(&self, on: bool) {
        if let Some(m) = &self.mic {
            m.set_enabled(!on);
        }
    }

    /// A picture from my camera, as tightly packed RGB.
    pub fn show(&self, w: u32, h: u32, rgb: &[u8]) {
        // The encoder wants even sides.
        let (cw, ch) = (w & !1, h & !1);
        if cw < 2 || ch < 2 || rgb.len() < (w * h * 3) as usize {
            return;
        }
        let mut b = I420Buffer::new(cw, ch);
        let (sy, su, sv) = b.strides();
        let (y, u, v) = b.data_mut();
        let at = |x: u32, r: u32| {
            let i = ((r * w + x) * 3) as usize;
            (rgb[i] as i32, rgb[i + 1] as i32, rgb[i + 2] as i32)
        };
        // BT.601, the one WebRTC assumes.
        for r in 0..ch {
            for x in 0..cw {
                let (cr, cg, cb) = at(x, r);
                y[(r * sy + x) as usize] = (((66 * cr + 129 * cg + 25 * cb + 128) >> 8) + 16) as u8;
                if r % 2 == 0 && x % 2 == 0 {
                    u[(r / 2 * su + x / 2) as usize] = (((-38 * cr - 74 * cg + 112 * cb + 128) >> 8) + 128) as u8;
                    v[(r / 2 * sv + x / 2) as usize] = (((112 * cr - 94 * cg - 18 * cb + 128) >> 8) + 128) as u8;
                }
            }
        }
        self.camera.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, b));
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        self.mic = None;
        if self.platform {
            self.factory.release_platform_adm();
        }
    }
}

impl Rtc {
    /// `offer`: theirs, when answering. My half appears in `state`. `most`: bits per second.
    pub fn new(studio: &Studio, server: Option<IceServer>, key: &[u8], offer: Option<String>, most: u32) -> Result<Rtc, String> {
        let (factory, ctx, run, platform) = (&studio.factory, studio.ctx.clone(), studio.run.handle().clone(), studio.platform);
        let _in = run.enter();
        let mut config = RtcConfiguration::default();
        config.continual_gathering_policy = ContinualGatheringPolicy::GatherOnce;
        // None: only in a test, both sides on this computer.
        config.ice_transport_type = if server.is_some() { IceTransportsType::Relay } else { IceTransportsType::All };
        let relayed = server.is_some();
        config.ice_servers = server.into_iter().collect();
        let wrong = |e: RtcError| e.message;
        let pc = factory.create_peer_connection(config).map_err(wrong)?;
        let _ = pc.set_bitrate(BitrateSettings { max_bitrate_bps: Some(most as _), ..Default::default() });

        let keys = KeyProvider::new(KeyProviderOptions {
            shared_key: true,
            ratchet_window_size: 0,
            ratchet_salt: b"ghosting call".to_vec(),
            failure_tolerance: -1,
            key_ring_size: 16,
            key_derivation_algorithm: KeyDerivationAlgorithm::PBKDF2,
        });
        keys.set_shared_key(0, key.to_vec());
        let locks: Arc<Mutex<Vec<FrameCryptor>>> = Default::default();
        let state: Arc<Mutex<Shared>> = Default::default();

        // Both are always agreed on, so the camera can go on and off without agreeing anew.
        let mic = studio.mic.clone().expect("open");
        let film = Arc::new(Mutex::new((studio.film.clone(), None)));
        let add = {
            let (pc, factory, keys, locks, film) = (pc.clone(), factory.clone(), keys.clone(), locks.clone(), film.clone());
            move || -> Result<(), String> {
                let mut film = film.lock().unwrap();
                let senders = [pc.add_track(mic.into(), &["call"]), pc.add_track(film.0.clone().into(), &["call"])];
                for (i, sender) in senders.into_iter().enumerate() {
                    let sender = sender.map_err(|e| e.message)?;
                    if i == 1 {
                        film.1 = Some(sender.clone());
                    }
                    let lock = FrameCryptor::new_for_rtp_sender(&factory, "call".into(), EncryptionAlgorithm::AesGcm, keys.clone(), sender);
                    lock.set_enabled(true);
                    locks.lock().unwrap().push(lock);
                }
                Ok(())
            }
        };

        let (s, c) = (state.clone(), ctx.clone());
        pc.on_connection_state_change(Some(Box::new(move |now| {
            let mut s = s.lock().unwrap();
            s.up = now == PeerConnectionState::Connected;
            // "Disconnected" often comes back by itself; "failed" never.
            s.failed |= now == PeerConnectionState::Failed;
            s.down = if now == PeerConnectionState::Disconnected { s.down.or(Some(Instant::now())) } else { None };
            drop(s);
            c.request_repaint();
        })));
        let (s, c, f, l, h) = (state.clone(), ctx.clone(), factory.clone(), locks.clone(), run.clone());
        pc.on_track(Some(Box::new(move |t| {
            let lock = FrameCryptor::new_for_rtp_receiver(&f, "call".into(), EncryptionAlgorithm::AesGcm, keys.clone(), t.receiver);
            lock.set_enabled(true);
            l.lock().unwrap().push(lock);
            match t.track {
                MediaStreamTrack::Video(v) => drop(h.spawn(watch(v, s.clone(), c.clone()))),
                #[cfg(any(test, debug_assertions))]
                MediaStreamTrack::Audio(a) if !platform => drop(h.spawn(listen(a, s.clone()))),
                _ => {} // plays by itself
            }
        })));
        let ways: Arc<Mutex<Vec<(i32, String)>>> = Default::default();
        let w = ways.clone();
        let (all, mut gathered) = tokio::sync::mpsc::unbounded_channel();
        let one = all.clone();
        pc.on_ice_candidate(Some(Box::new(move |c| {
            w.lock().unwrap().push((c.sdp_mline_index(), c.candidate()));
            let _ = one.send(false);
        })));
        pc.on_ice_gathering_state_change(Some(Box::new(move |g| {
            if g == IceGatheringState::Complete {
                let _ = all.send(true);
            }
        })));

        let (p, s, c) = (pc.clone(), state.clone(), ctx.clone());
        run.spawn(async move {
            let agree = async {
                let mine = match offer {
                    None => {
                        add()?;
                        // The default would only ask to send, and the other side would stay silent.
                        p.create_offer(OfferOptions { offer_to_receive_audio: None, offer_to_receive_video: None, ..Default::default() }).await
                    }
                    Some(o) => {
                        let o = SessionDescription::parse(&o, SdpType::Offer).map_err(|e| e.to_string())?;
                        p.set_remote_description(o).await.map_err(|e| e.message)?;
                        add()?;
                        p.create_answer(AnswerOptions::default()).await
                    }
                }
                .map_err(|e| e.message)?;
                let sdp = mine.to_string();
                p.set_local_description(mine).await.map_err(|e| e.message)?;
                // All of them, or what there is a moment after the first: a network without a way out takes long to say so.
                let done = |r: Result<Option<bool>, _>| !matches!(r, Ok(Some(false)));
                let mut wait = Duration::from_secs(6);
                while !done(tokio::time::timeout(wait, gathered.recv()).await) {
                    wait = Duration::from_millis(700);
                }
                let sdp = with_ways(&sdp, &ways.lock().unwrap());
                if relayed && !sdp.contains(" typ relay") {
                    return Err("The call server doesn't answer".to_string());
                }
                Ok(even(&sdp))
            };
            let r: Result<String, String> = agree.await;
            let mut s = s.lock().unwrap();
            match r {
                Ok(sdp) => s.sdp = Some(sdp),
                Err(_) => s.failed = true,
            }
            drop(s);
            c.request_repaint();
        });
        drop(_in);
        Ok(Rtc { state, pc, film, told: (false, most), locks, ctx, run: run.clone() })
    }

    /// Sends the screen or the camera there, and at most so many bits per second. Nothing has to be agreed on anew.
    pub fn send(&mut self, studio: &Studio, screen: bool, most: u32) {
        let was = std::mem::replace(&mut self.told, (screen, most));
        if was.1 != most {
            let _ = self.pc.set_bitrate(BitrateSettings { max_bitrate_bps: Some(most as _), ..Default::default() });
        }
        if was.0 != screen {
            let mut film = self.film.lock().unwrap();
            film.0 = if screen { &studio.screen_film } else { &studio.film }.clone();
            if let Some(s) = &film.1 {
                let _ = s.set_track(Some(film.0.clone().into()));
            }
        }
    }

    /// How loud the other side was a moment ago, from 0 to 1. Asks for the next answer, so only who shows it pays for it.
    pub fn loud(&self) -> f32 {
        let mut s = self.state.lock().unwrap();
        if !std::mem::replace(&mut s.level.1, true) {
            let (pc, state) = (self.pc.clone(), self.state.clone());
            self.run.spawn(async move {
                let all = pc.get_stats().await.unwrap_or_default();
                let now = all.iter().find_map(|s| match s {
                    libwebrtc::stats::RtcStats::InboundRtp(s) if s.stream.kind == "audio" => Some(s.inbound.audio_level as f32),
                    _ => None,
                });
                state.lock().unwrap().level = (now.unwrap_or(0.0), false);
            });
        }
        s.level.0
    }

    /// The other side took the call.
    pub fn answered(&self, sdp: &str) {
        let (pc, s, c, sdp) = (self.pc.clone(), self.state.clone(), self.ctx.clone(), sdp.to_string());
        self.run.spawn(async move {
            let ok = match SessionDescription::parse(&sdp, SdpType::Answer) {
                Ok(a) => pc.set_remote_description(a).await.is_ok(),
                Err(_) => false,
            };
            if !ok {
                s.lock().unwrap().failed = true;
                c.request_repaint();
            }
        });
    }
}

impl Drop for Rtc {
    fn drop(&mut self) {
        self.pc.close();
        self.locks.lock().unwrap().clear();
    }
}

async fn watch(track: RtcVideoTrack, s: Arc<Mutex<Shared>>, ctx: Context) {
    let mut frames = NativeVideoStream::new(track);
    while let Some(f) = frames.next().await {
        let (w, h) = (f.buffer.width(), f.buffer.height());
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            continue;
        }
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        f.buffer.to_argb(VideoFormatType::ABGR, &mut rgba, w * 4, w as i32, h as i32);
        let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        let turned = match f.rotation {
            VideoRotation::VideoRotation0 => img,
            r => turn(img, r as i32),
        };
        s.lock().unwrap().frame = Some(turned);
        ctx.request_repaint();
    }
}

/// Phones send the picture as the sensor sees it and say how to turn it, clockwise.
fn turn(img: ColorImage, by: i32) -> ColorImage {
    let [w, h] = img.resolution();
    let size = if by % 180 == 0 { [w, h] } else { [h, w] };
    let mut px = Vec::with_capacity(w * h);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let (sx, sy) = match by {
                90 => (y, h - 1 - x),
                180 => (w - 1 - x, h - 1 - y),
                _ => (w - 1 - y, x),
            };
            px.push(img.pixels()[sy * w + sx]);
        }
    }
    ColorImage::new(size, px)
}

#[cfg(any(test, debug_assertions))]
async fn listen(track: RtcAudioTrack, s: Arc<Mutex<Shared>>) {
    let mut sound = libwebrtc::audio_stream::native::NativeAudioStream::new(track, 48000, 1);
    while let Some(f) = sound.next().await {
        let most = f.data.iter().map(|v| v.saturating_abs()).max().unwrap_or(0);
        let mut s = s.lock().unwrap();
        if s.loud < 1000 && most >= 1000 {
            eprintln!("call: sound arrives");
        }
        s.loud = s.loud.max(most);
    }
}

#[cfg(any(test, debug_assertions))]
async fn hum(mic: libwebrtc::audio_source::native::NativeAudioSource) {
    for n in 0u32.. {
        let data: Vec<i16> = (0..480).map(|i| (((n * 480 + i) as f32 * 0.0576).sin() * 12000.0) as i16).collect();
        let _ = mic.capture_frame(&libwebrtc::audio_frame::AudioFrame { data: data.into(), sample_rate: 48000, num_channels: 1, samples_per_channel: 480 }).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
        for _ in 0..1000 {
            if let Some(v) = f() {
                return v;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("waited too long: {what}");
    }

    /// A tone and an orange picture from one to the other, and the other way when `back`. Returns what arrived.
    fn call(keys: [&[u8]; 2], server: Option<IceServer>, back: bool) -> ([Rtc; 2], [Studio; 2], Vec<Color32>, i16) {
        use libwebrtc::audio_source::{native::NativeAudioSource, AudioSourceOptions};
        let mic = || NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 100);
        let (tone, reply) = (mic(), mic());
        let [x, y] = [&tone, &reply].map(|m| Studio::new(Context::default(), Mic::Made(m.clone())).unwrap());
        let mut a = Rtc::new(&x, server.clone(), keys[0], None, ALONE).unwrap();
        let offer = until("offer", || a.state.lock().unwrap().sdp.take());
        let b = Rtc::new(&y, server, keys[1], Some(offer), ALONE).unwrap();
        let answer = until("answer", || b.state.lock().unwrap().sdp.take());
        a.answered(&answer);
        until("connection", || (a.state.lock().unwrap().up && b.state.lock().unwrap().up).then_some(()));
        let (from, to) = if back { (&y, &a) } else { (&x, &b) };
        from.run.spawn(hum(if back { reply } else { tone }));
        let film: Vec<u8> = [255u8, 128, 0].repeat(320 * 240);
        for _ in 0..100 {
            from.show(320, 240, &film);
            std::thread::sleep(Duration::from_millis(33));
        }
        let (seen, loud) = {
            let s = to.state.lock().unwrap();
            (s.frame.as_ref().map(|f| vec![f.pixels()[f.pixels().len() / 2]]).unwrap_or_default(), s.loud)
        };
        if !back && keys[0] == keys[1] {
            screen_and_back(&x, &mut a, &b);
        }
        ([a, b], [x, y], seen, loud)
    }

    /// A blue screen in place of the orange camera, encrypted like it; and the camera again.
    fn screen_and_back(x: &Studio, a: &mut Rtc, b: &Rtc) {
        let shows = |want: fn(Color32) -> bool| b.state.lock().unwrap().frame.as_ref().is_some_and(|f| want(f.pixels()[f.pixels().len() / 2]));
        a.send(x, true, 2_000_000);
        until("the screen", || {
            let mut blue = I420Buffer::new(640, 400);
            let (y, u, v) = blue.data_mut();
            (y.fill(60), u.fill(220), v.fill(110));
            x.screen.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, blue));
            shows(|c| c.b() > 150 && c.r() < 100).then_some(())
        });
        assert_eq!(b.state.lock().unwrap().frame.as_ref().unwrap().resolution(), [640, 400]);
        a.send(x, false, ALONE);
        until("the camera", || {
            x.show(320, 240, &[255u8, 128, 0].repeat(320 * 240));
            shows(|c| orange(&[c])).then_some(())
        });
    }

    fn orange(seen: &[Color32]) -> bool {
        matches!(seen, [c] if c.r() > 200 && (90..170).contains(&c.g()) && c.b() < 60)
    }

    #[test]
    fn a_call_carries_sound_and_picture_and_only_to_who_has_the_key() {
        let (_c, _s, seen, loud) = call([&[7; 32], &[7; 32]], None, false);
        assert!(orange(&seen) && loud > 3000, "{seen:?} {loud}");
        let (_c, _s, seen, loud) = call([&[7; 32], &[7; 32]], None, true);
        assert!(orange(&seen) && loud > 3000, "back: {seen:?} {loud}");
        let (_c, _s, seen, loud) = call([&[7; 32], &[8; 32]], None, false);
        assert!(!orange(&seen) && loud < 500, "{seen:?} {loud}");
    }

    /// WebRTC leaves both off by default, and then nobody hears anything. Opens neither of them yet.
    #[test]
    fn the_real_microphone_and_speaker_are_switched_on() {
        let Ok(s) = Studio::new(Context::default(), Mic::Device) else { return eprintln!("no sound devices here") };
        assert!(s.factory.adm_recording_enabled() && s.factory.adm_playout_enabled());
    }

    /// Real devices, by a part of their names. GHOSTING_CABLE: a virtual cable, whose playing end is heard at its recording
    /// end; GHOSTING_SPEAKER: where a call may play. Nobody is recorded that way, and nothing is heard with virtual ones.
    #[test]
    #[ignore = "needs virtual sound devices"]
    fn sound_goes_through_real_devices() {
        use rodio::cpal::{self, traits::{DeviceTrait, HostTrait, StreamTrait}};
        use std::sync::atomic::{AtomicU32, Ordering};
        let (cable, speaker) = (std::env::var("GHOSTING_CABLE").unwrap(), std::env::var("GHOSTING_SPEAKER").unwrap());
        let host = cpal::default_host();
        let out = |name: &str| host.output_devices().unwrap().find(|d| d.to_string().contains(name)).expect("device");

        let real = Studio::new(Context::default(), Mic::Device).unwrap();
        let f = &real.factory;
        let mic = (0..f.recording_devices() as u16).find(|i| f.recording_device_name(*i).contains(&cable)).expect("cable");
        let play = (0..f.playout_devices() as u16).find(|i| f.playout_device_name(*i).contains(&speaker)).expect("speaker");
        assert!(f.set_recording_device(mic) && f.set_playout_device(play));
        let made = libwebrtc::audio_source::native::NativeAudioSource::new(Default::default(), 48000, 1, 100);
        let other = Studio::new(Context::default(), Mic::Made(made.clone())).unwrap();

        let a = Rtc::new(&real, None, &[7; 32], None, ALONE).unwrap();
        let offer = until("offer", || a.state.lock().unwrap().sdp.take());
        let b = Rtc::new(&other, None, &[7; 32], Some(offer), ALONE).unwrap();
        a.answered(&until("answer", || b.state.lock().unwrap().sdp.take()));
        until("connection", || (a.state.lock().unwrap().up && b.state.lock().unwrap().up).then_some(()));
        other.run.spawn(hum(made));

        // Into the cable: what someone says.
        let into = out(&cable);
        let config = into.default_output_config().unwrap();
        let (ch, rate, mut n) = (config.channels() as usize, config.sample_rate() as f32, 0f32);
        let say = into.build_output_stream(config.config(), move |d: &mut [f32], _: &_| {
            for frame in d.chunks_mut(ch) {
                n += 1.0;
                // In bursts and unlike what comes out of the speaker, or it is taken for noise or for an echo.
                let on = (n / rate * 4.0) as u32 % 2 == 0;
                frame.fill(if on { (n * 700.0 * 6.2832 / rate).sin() * 0.4 } else { 0.0 });
            }
        }, |_| {}, None).unwrap();
        say.play().unwrap();
        // What the speaker plays.
        let from = out(&speaker);
        let config = from.default_output_config().unwrap();
        let heard = Arc::new(AtomicU32::new(0));
        let h = heard.clone();
        let ear = from.build_input_stream(config.config(), move |d: &[f32], _: &_| {
            let most = d.iter().fold(0f32, |a, b| a.max(b.abs()));
            h.fetch_max((most * 1000.0) as u32, Ordering::Relaxed);
        }, |_| {}, None).unwrap();
        ear.play().unwrap();
        std::thread::sleep(Duration::from_secs(5));
        let (said, played) = (b.state.lock().unwrap().loud, heard.load(Ordering::Relaxed));
        assert!(said > 1000 && played > 20, "microphone {said}, speaker {played}");
    }

    /// Three people, each connected to both others; everyone sees and hears the one who sends.
    #[test]
    fn one_microphone_and_camera_serve_a_whole_group() {
        use libwebrtc::audio_source::{native::NativeAudioSource, AudioSourceOptions};
        let mics = [(); 3].map(|_| NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 100));
        let s: Vec<Studio> = mics.iter().map(|m| Studio::new(Context::default(), Mic::Made(m.clone())).unwrap()).collect();
        let pair = |x: usize, y: usize| {
            let key = [(x * 3 + y) as u8; 32];
            let a = Rtc::new(&s[x], None, &key, None, 600_000).unwrap();
            let offer = until("offer", || a.state.lock().unwrap().sdp.take());
            let b = Rtc::new(&s[y], None, &key, Some(offer), 600_000).unwrap();
            a.answered(&until("answer", || b.state.lock().unwrap().sdp.take()));
            until("connection", || (a.state.lock().unwrap().up && b.state.lock().unwrap().up).then_some(()));
            (a, b)
        };
        let (ab, ac, bc) = (pair(0, 1), pair(0, 2), pair(1, 2));
        s[0].run.spawn(hum(mics[0].clone()));
        let film: Vec<u8> = [255u8, 128, 0].repeat(320 * 240);
        for _ in 0..100 {
            s[0].show(320, 240, &film);
            std::thread::sleep(Duration::from_millis(33));
        }
        let got = |r: &Rtc| {
            let s = r.state.lock().unwrap();
            s.loud > 3000 && s.frame.as_ref().is_some_and(|f| orange(&[f.pixels()[f.pixels().len() / 2]]))
        };
        assert!(got(&ab.1) && got(&ac.1), "both others");
        assert!(!got(&bc.0) && !got(&bc.1), "the third connection has nothing to say");
    }

    /// What a full call, or a shared screen, asks of this computer: one person with seven others, at the sizes the app uses.
    #[cfg(windows)]
    #[test]
    #[ignore = "measures, for half a minute"]
    fn a_full_call_is_not_too_much() {
        use engine::chat::portion;
        use libwebrtc::audio_source::{native::NativeAudioSource, AudioSourceOptions};
        fn busy() -> f64 {
            use windows::Win32::{Foundation::FILETIME, System::Threading::{GetCurrentProcess, GetProcessTimes}};
            let mut t = [FILETIME::default(); 4];
            let [a, b, c, d] = &mut t;
            // SAFETY: four places for four times.
            unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d).unwrap() };
            t[2..].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7).sum()
        }
        let mics = [(); 8].map(|_| NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 100));
        let s: Vec<Studio> = mics.iter().map(|m| Studio::new(Context::default(), Mic::Made(m.clone())).unwrap()).collect();
        let (bits, side, rate) = portion(7, false);
        let began = Instant::now();
        let mut links: Vec<(Rtc, Rtc)> = (1..8).map(|i| {
            let a = Rtc::new(&s[0], None, &[i as u8; 32], None, bits).unwrap();
            let b = Rtc::new(&s[i], None, &[i as u8; 32], Some(until("offer", || a.state.lock().unwrap().sdp.take())), bits).unwrap();
            a.answered(&until("answer", || b.state.lock().unwrap().sdp.take()));
            until("connection", || (a.state.lock().unwrap().up && b.state.lock().unwrap().up).then_some(()));
            (a, b)
        }).collect();
        println!("connected after {:?}", began.elapsed());
        for (x, m) in s.iter().zip(&mics) {
            x.run.spawn(hum(m.clone()));
        }
        let film = |n: u32, w: u32, h: u32| -> Vec<u8> { (0..w * h).flat_map(|i| [(i % w + n * 5) as u8, (i / w) as u8, (i * 7 + n) as u8]).collect() };
        let run = |what: &str, secs: u32, rate: u32, each: &dyn Fn(u32)| {
            let (began, was) = (Instant::now(), busy());
            for n in 0..secs * rate {
                each(n);
                std::thread::sleep((began + Duration::from_secs_f32((n + 1) as f32 / rate as f32)).saturating_duration_since(Instant::now()));
            }
            println!("{what}: {:.1} cores for both ends", (busy() - was) / began.elapsed().as_secs_f64());
        };
        run("eight cameras", 6, rate, &|n| {
            let f = film(n, side, side * 3 / 4);
            s.iter().for_each(|s| s.show(side, side * 3 / 4, &f));
        });
        for (a, b) in &links {
            for r in [a, b] {
                let s = r.state.lock().unwrap();
                assert!(s.loud > 3000 && s.frame.as_ref().is_some_and(|f| f.width() >= 160), "{} {:?}", s.loud, s.frame.as_ref().map(ColorImage::resolution));
            }
        }
        // The same page of text, scrolling, to seven, to three and to one.
        for n in [7, 3, 1] {
            let (bits, side, rate) = portion(n, true);
            links.truncate(n);
            for (a, b) in &mut links {
                b.state.lock().unwrap().frame = None;
                a.send(&s[0], true, bits);
            }
            let (w, h) = (side, side * 9 / 16);
            let page: Vec<u8> = (0..w * (h + 400)).map(|i| {
                let (x, y) = (i % w, i / w);
                let ink = y % 22 < 12 && (80..w - 80).contains(&x) && (x / 7 * 7919 ^ y / 22 * 104729) % 6 > 0 && (x / 2 * 31 ^ y / 2 * 17 ^ x / 7 * 13) % 3 == 0;
                if ink { 40 } else { 235 }
            }).collect();
            let first = Mutex::new(vec![None; n]);
            let began = Instant::now();
            run(&format!("a screen for {n}"), 8, rate, &|k| {
                let mut b = I420Buffer::new(w, h);
                let (y, u, v) = b.data_mut();
                y.copy_from_slice(&page[(k * 2 * w) as usize..][..(w * h) as usize]);
                (u.fill(128), v.fill(128));
                s[0].screen.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, b));
                for ((_, b), t) in links.iter().zip(first.lock().unwrap().iter_mut()) {
                    // White paper, not the last picture of the camera, nor the black one a screen begins with.
                    if t.is_none() && b.state.lock().unwrap().frame.as_ref().is_some_and(|f| f.pixels()[f.width() * 4 + 8].r() > 200) {
                        *t = Some(began.elapsed().as_secs_f32());
                    }
                }
            });
            let sizes: Vec<_> = links.iter().map(|(_, b)| b.state.lock().unwrap().frame.as_ref().map(ColorImage::resolution)).collect();
            println!("there after {:.1?} s, as {sizes:?}", first.lock().unwrap());
            assert!(sizes.iter().all(|s| *s == Some([w as usize, h as usize])), "sharp, or not at all");
        }
    }

    /// GHOSTING_TURN="address:port user password", as POST /v2/turn gives them.
    #[test]
    #[ignore = "needs a TURN server"]
    fn a_call_goes_through_the_server() {
        let all = std::env::var("GHOSTING_TURN").unwrap();
        let v: Vec<&str> = all.split(' ').collect();
        for way in ["udp", "tcp"] {
            let server = IceServer { urls: vec![format!("turn:{}?transport={way}", v[0])], username: v[1].into(), password: v[2].into() };
            let ([a, _b], _s, seen, loud) = call([&[7; 32], &[7; 32]], Some(server), false);
            assert!(orange(&seen) && loud > 3000, "{way} {seen:?} {loud}");
            // The other side is told of no address but the server's.
            let sdp = a.pc.current_remote_description().unwrap().to_string();
            let known: Vec<&str> = sdp.lines().filter(|l| l.starts_with("a=candidate")).collect();
            assert!(!known.is_empty() && known.iter().all(|l| l.contains(" typ relay") && l.contains(" raddr 0.0.0.0")), "{known:?}");
        }
    }

    #[test]
    fn a_picture_is_turned_the_right_way() {
        // Red is on the left; a quarter turn clockwise puts the left side on top.
        let img = ColorImage::new([2, 1], vec![Color32::RED, Color32::BLUE]);
        let t = turn(img.clone(), 90);
        assert_eq!((t.resolution(), t.pixels()), ([1, 2], &[Color32::RED, Color32::BLUE][..]));
        assert_eq!(turn(img.clone(), 270).pixels(), [Color32::BLUE, Color32::RED]);
        assert_eq!(turn(img, 180).pixels(), [Color32::BLUE, Color32::RED]);
    }

    #[test]
    fn addresses_go_under_their_own_line() {
        let out = with_ways("v=0\r\nm=audio\r\na=x\r\nm=video\r\na=y\r\n", &[(0, "candidate:1".into()), (1, "candidate:2".into())]);
        assert_eq!(out, "v=0\r\nm=audio\r\na=x\r\na=candidate:1\r\nm=video\r\na=y\r\na=candidate:2\r\n");
    }

    #[test]
    fn sound_is_sent_in_packets_of_one_size() {
        let sdp = "v=0\r\na=rtpmap:111 opus/48000/2\r\na=fmtp:111 minptime=10;useinbandfec=1\r\na=fmtp:96 x=1\r\n";
        let out = even(sdp);
        assert!(out.contains("a=fmtp:111 minptime=10;useinbandfec=1;cbr=1\r\n") && out.contains("a=fmtp:96 x=1\r\n"));
        assert_eq!(even(&out), out);
    }
}
