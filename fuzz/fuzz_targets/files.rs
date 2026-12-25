//! Files: pictures, videos, sounds and documents. What has been cleaned once must stay readable to us.
#![no_main]
#![allow(dead_code)]
#[path = "../../engine/src/clean.rs"]
mod clean;
#[path = "../../engine/src/store.rs"]
mod store;
#[path = "../../engine/src/voice.rs"]
mod voice;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = (clean::jpeg_size(data), voice::length(data));
    if let Some((_, out)) = clean::clean("x.mp3", data) {
        // Documents are written anew and may differ; the others only lose something.
        if !data.starts_with(b"%PDF") && !data.starts_with(b"PK") {
            assert!(out.len() <= data.len() + 100);
            assert!(clean::clean("x.mp3", &out).is_some() || data.starts_with(b"ID3") || data.starts_with(&[0xFF]));
        }
    }
});
