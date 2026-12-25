//! Texts, envelopes and what the relay reads.
#![no_main]
#![allow(dead_code)]
#[path = "../../engine/src/envelope.rs"]
mod envelope;
#[path = "../../engine/src/links.rs"]
mod links;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    static KEY: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    let (sk, pk) = KEY.get_or_init(envelope::keypair);
    let _ = envelope::unpad_file(data.to_vec());
    assert_eq!(envelope::unpad_file(envelope::pad_file(data)).as_deref(), Some(data));
    let sealed = envelope::seal(pk, "me", data).unwrap();
    assert_eq!(envelope::open(sk, "me", &sealed).as_deref(), Some(data));
    let Ok(text) = std::str::from_utf8(data) else { return };
    assert!(envelope::open(sk, "me", text).is_none());
    let _ = envelope::seal(text, "me", b"x");
    let mut last = 0;
    for (at, url) in links::find(text) {
        assert!(at.start >= last && text.get(at.clone()).is_some() && url.is_ascii());
        last = at.end;
    }
    let _ = serde_json::from_str::<proto::C2S>(text);
    let _ = serde_json::from_str::<proto::S2C>(text);
    let _ = serde_json::from_str::<proto::Send>(text);
    let _ = serde_json::from_str::<proto::SignedList>(text).ok().and_then(|l| l.verify());
    let _ = proto::valid_blob(text);
});
