//! New versions of the app. The relay's own web server has a small note naming the newest files, signed with a key
//! that never leaves the developer's computer: whoever takes over the server still can't hand out a program.
//! Asking tells the server nothing new, and goes through the proxy like everything else.
use crate::net;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;
use vodozemac::{Ed25519PublicKey, Ed25519SecretKey, Ed25519Signature};

/// Made by `cargo run -p engine --example sign`; the other half is in the developer's home folder.
#[cfg(not(debug_assertions))]
const KEY: &str = include_str!("../update.pub");
/// Test builds listen to this well-known key instead, and never to the real server.
#[cfg(debug_assertions)]
const KEY: &str = "";
pub const TEST_SECRET: [u8; 32] = [7; 32];

const MAX_NOTE: u64 = 64 << 10;
const MAX_FILE: u64 = 300 << 20;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    /// Only a name; it is always looked for in the same folder.
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// The signed part. The version is in here too, so an old file can't be passed off as a new one.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Note {
    pub version: String,
    /// By platform: "windows", "android".
    pub files: BTreeMap<String, Entry>,
}

/// What is on the server: `note` is the JSON of a `Note`.
#[derive(Serialize, Deserialize)]
pub struct Signed {
    pub note: String,
    pub sig: String,
}

fn message(note: &str) -> Vec<u8> {
    [b"ghosting-update-v1\0", note.as_bytes()].concat()
}

pub fn sign(secret: &Ed25519SecretKey, note: &Note) -> Signed {
    let note = serde_json::to_string(note).expect("serialize");
    Signed { sig: secret.sign(&message(&note)).to_base64(), note }
}

fn verify(key: &Ed25519PublicKey, text: &str) -> Option<Note> {
    let s: Signed = serde_json::from_str(text).ok()?;
    key.verify(&message(&s.note), &Ed25519Signature::from_base64(&s.sig).ok()?).ok()?;
    serde_json::from_str(&s.note).ok()
}

fn key() -> Option<Ed25519PublicKey> {
    if cfg!(debug_assertions) {
        return Some(Ed25519SecretKey::from_slice(&TEST_SECRET).public_key());
    }
    Ed25519PublicKey::from_base64(KEY.trim()).ok()
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let n: Vec<u32> = v.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    n.try_into().ok()
}

fn newer(a: &str, than: &str) -> bool {
    matches!((numbers(a), numbers(than)), (Some(a), Some(b)) if a > b)
}

/// Where the files are. shortcut: a test build asks port 8090 of the relay's computer; run any web server there.
fn site(server: &str) -> String {
    let base = net::http_base(server);
    if cfg!(debug_assertions) { base.replace(":8080", ":8090") } else { base }
}

/// The version on the server, if it is newer than `mine` and there is a file for `platform`.
pub fn check(server: &str, proxy: Option<&str>, platform: &str, mine: &str) -> Result<Option<(String, Entry)>, String> {
    const DOWN: &str = "Couldn't check for updates";
    let a = net::agent(proxy, Duration::from_secs(60)).ok_or(DOWN)?;
    let mut r = a.get(site(server) + "/update.json").call().map_err(|_| DOWN)?;
    if r.status() != 200 {
        return Err(DOWN.into());
    }
    let text = r.body_mut().with_config().limit(MAX_NOTE).read_to_string().map_err(|_| DOWN)?;
    let note = verify(&key().ok_or(DOWN)?, &text).ok_or("The update isn't signed by Ghosting")?;
    Ok(note.files.get(platform).filter(|_| newer(&note.version, mine)).map(|f| (note.version.clone(), f.clone())))
}

fn plain_name(n: &str) -> bool {
    !n.starts_with('.') && !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
}

/// Downloads to `to`, which is there afterwards only if every byte is as signed. `progress` hears how much is here and may
/// answer false to stop.
pub fn fetch(server: &str, proxy: Option<&str>, f: &Entry, to: &Path, progress: impl FnMut(u64) -> bool) -> Result<(), String> {
    let r = download(server, proxy, f, to, progress);
    if r.is_err() {
        let _ = std::fs::remove_file(to);
    }
    r
}

fn download(server: &str, proxy: Option<&str>, f: &Entry, to: &Path, mut progress: impl FnMut(u64) -> bool) -> Result<(), String> {
    const FAILED: &str = "The download failed. Try again.";
    if !plain_name(&f.name) || f.size > MAX_FILE {
        return Err(FAILED.into());
    }
    let a = net::agent(proxy, Duration::from_secs(3600)).ok_or(FAILED)?;
    let mut r = a.get(format!("{}/download/{}", site(server), f.name)).call().map_err(|_| FAILED)?;
    if r.status() != 200 {
        return Err(FAILED.into());
    }
    let mut body = r.body_mut().with_config().limit(f.size + 1).reader();
    let mut out = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let (mut sum, mut have, mut buf) = (Sha256::new(), 0u64, vec![0u8; 64 << 10]);
    loop {
        let n = body.read(&mut buf).map_err(|_| FAILED)?;
        if n == 0 {
            break;
        }
        have += n as u64;
        sum.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        if !progress(have) {
            return Err(String::new());
        }
    }
    out.sync_all().map_err(|e| e.to_string())?;
    let sum: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if have != f.size || sum != f.sha256 {
        return Err("The file isn't the one Ghosting signed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn only_newer_versions_count() {
        assert!(newer("0.5.0", "0.4.9") && newer("0.10.0", "0.9.0") && newer("1.0.0", "0.99.99"));
        for (a, b) in [("0.4.0", "0.4.0"), ("0.3.9", "0.4.0"), ("9", "0.4.0"), ("1.0.0-x", "0.4.0"), ("", "0.4.0")] {
            assert!(!newer(a, b), "{a} {b}");
        }
        for bad in ["", "..", ".x", "a/b", "a\\b", "a%2fb", "a?b", "a b"] {
            assert!(!plain_name(bad), "{bad}");
        }
    }

    /// Answers each path with what the map holds, one connection at a time.
    fn serve(pages: Vec<(&'static str, Vec<u8>)>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("ws://{}/ws", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let mut b = [0u8; 4096];
                let n = s.read(&mut b).unwrap_or(0);
                let head = String::from_utf8_lossy(&b[..n]).to_string();
                assert!(!head.to_lowercase().contains("0.4.0"), "the server needn't know which version asks");
                let path = head.split(' ').nth(1).unwrap_or("").to_string();
                let (code, body) = pages.iter().find(|p| p.0 == path).map_or((404, &[][..]), |p| (200, &p.1));
                let _ = s.write_all(format!("HTTP/1.1 {code} x\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = s.write_all(body);
            }
        });
        at
    }

    #[test]
    fn takes_only_what_is_signed() {
        let program = vec![42u8; 200_000];
        let sha256: String = Sha256::digest(&program).iter().map(|b| format!("{b:02x}")).collect();
        let entry = Entry { name: "a.exe".into(), size: program.len() as u64, sha256 };
        let note = Note { version: "0.5.0".into(), files: [("windows".to_string(), entry.clone())].into() };
        let page = |k: &[u8; 32]| serde_json::to_vec(&sign(&Ed25519SecretKey::from_slice(k), &note)).unwrap();

        let good = serve(vec![("/update.json", page(&TEST_SECRET)), ("/download/a.exe", program.clone())]);
        assert_eq!(check(&good, None, "windows", "0.4.0"), Ok(Some(("0.5.0".into(), entry.clone()))));
        assert_eq!(check(&good, None, "windows", "0.5.0"), Ok(None), "already here");
        assert_eq!(check(&good, None, "android", "0.4.0"), Ok(None), "nothing for this platform");

        let dir = std::env::temp_dir().join(format!("ghosting-up-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let to = dir.join("a.exe");
        let mut seen = 0;
        fetch(&good, None, &entry, &to, |n| { seen = n; true }).unwrap();
        assert_eq!((seen, std::fs::read(&to).unwrap() == program), (entry.size, true));
        assert!(fetch(&good, None, &entry, &to, |_| false).is_err() && !to.exists(), "stopped half-way");

        let mut swapped = program.clone();
        swapped[150_000] ^= 1;
        let evil = serve(vec![("/update.json", page(&[8; 32])), ("/download/a.exe", swapped)]);
        assert!(check(&evil, None, "windows", "0.4.0").is_err(), "someone else's signature");
        assert!(fetch(&evil, None, &entry, &to, |_| true).is_err() && !to.exists(), "a changed program");
        let short = serve(vec![("/download/a.exe", program[1..].to_vec())]);
        assert!(fetch(&short, None, &entry, &to, |_| true).is_err() && !to.exists());
        assert!(check("ws://127.0.0.1:1/ws", Some("127.0.0.1:1"), "windows", "0.4.0").is_err(), "a dead proxy is not gone around");
        std::fs::remove_dir(&dir).unwrap();
    }
}
