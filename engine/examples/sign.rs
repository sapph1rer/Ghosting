//! Signs updates; run by deploy/release.ps1. The password comes in GHOSTING_KEY_PASSWORD.
//!   sign key <keyfile> <update.pub>                    makes the key if there is none, and writes its public half
//!   sign note <keyfile> <version> <folder> <platform>=<file>...    writes <folder>/update.json for the files in it
//!   sign file <keyfile> <file>...                      writes <file>.sig, which `ssh-keygen -Y verify` can check
use engine::store::{derive_key, open, random, seal};
use engine::update::{sign, Entry, Note};
use sha2::{Digest, Sha256, Sha512};
use std::path::Path;
use vodozemac::Ed25519SecretKey;

/// salt (16) and the secret, sealed under the password.
fn secret(file: &Path, pass: &str) -> Result<Ed25519SecretKey, String> {
    let d = std::fs::read(file).map_err(|e| e.to_string())?;
    let (salt, sealed) = d.split_at_checked(16).ok_or("The key file is damaged")?;
    let s = open(&derive_key(pass, salt), sealed).ok_or("Wrong password for the update key")?;
    Ok(Ed25519SecretKey::from_slice(s.as_slice().try_into().map_err(|_| "The key file is damaged")?))
}

/// OpenSSH's signature format (PROTOCOL.sshsig), because every Windows, Linux and Mac already has the tool to check it.
fn ssh_signature(key: &Ed25519SecretKey, data: &[u8]) -> String {
    fn field(out: &mut Vec<u8>, d: &[u8]) {
        out.extend((d.len() as u32).to_be_bytes());
        out.extend(d);
    }
    let fields = |parts: &[&[u8]]| {
        let mut out = vec![];
        parts.iter().for_each(|p| field(&mut out, p));
        out
    };
    let what = fields(&[b"file", b"", b"sha512", &Sha512::digest(data)]);
    let sig = key.sign(&[b"SSHSIG".as_slice(), &what].concat());
    let rest = fields(&[&ssh_public(key), b"file", b"", b"sha512", &fields(&[b"ssh-ed25519", &sig.to_bytes()])]);
    let mut text = vodozemac::base64_encode([b"SSHSIG\0\0\0\x01".as_slice(), &rest].concat());
    text.extend(std::iter::repeat_n('=', (4 - text.len() % 4) % 4));
    let lines: Vec<&str> = text.as_bytes().chunks(70).map(|c| std::str::from_utf8(c).expect("base64")).collect();
    format!("-----BEGIN SSH SIGNATURE-----\n{}\n-----END SSH SIGNATURE-----\n", lines.join("\n"))
}

fn ssh_public(key: &Ed25519SecretKey) -> Vec<u8> {
    let key = key.public_key();
    [&11u32.to_be_bytes(), b"ssh-ed25519".as_slice(), &32u32.to_be_bytes(), key.as_bytes()].concat()
}

fn run(args: &[&str]) -> Result<(), String> {
    let pass = std::env::var("GHOSTING_KEY_PASSWORD").map_err(|_| "No password")?;
    match args {
        ["key", file, public] => {
            let file = Path::new(file);
            if !file.exists() {
                let salt = random::<16>();
                let sealed = seal(&derive_key(&pass, &salt), &random::<32>());
                std::fs::write(file, [salt.as_slice(), &sealed].concat()).map_err(|e| e.to_string())?;
                println!("New update key: {}\nKeep a copy in a second safe place.", file.display());
            }
            let public_key = secret(file, &pass)?.public_key().to_base64();
            match std::fs::read_to_string(public) {
                Ok(old) if old.trim() == public_key => Ok(()),
                // Apps already out there trust the old key and would refuse every update from now on.
                Ok(_) => Err(format!("{public} belongs to another key")),
                Err(_) => std::fs::write(public, public_key).map_err(|e| e.to_string()),
            }
        }
        ["note", file, version, folder, files @ ..] => {
            let mut note = Note { version: version.to_string(), files: Default::default() };
            for f in files {
                let (platform, name) = f.split_once('=').ok_or("platform=file")?;
                let d = std::fs::read(Path::new(folder).join(name)).map_err(|e| format!("{name}: {e}"))?;
                let sha256 = Sha256::digest(&d).iter().map(|b| format!("{b:02x}")).collect();
                note.files.insert(platform.into(), Entry { name: name.into(), size: d.len() as u64, sha256 });
            }
            let signed = serde_json::to_string(&sign(&secret(Path::new(file), &pass)?, &note)).expect("serialize");
            std::fs::write(Path::new(folder).join("update.json"), signed).map_err(|e| e.to_string())
        }
        ["file", file, targets @ ..] => {
            let key = secret(Path::new(file), &pass)?;
            for f in targets {
                let d = std::fs::read(f).map_err(|e| format!("{f}: {e}"))?;
                std::fs::write(format!("{f}.sig"), ssh_signature(&key, &d)).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        _ => Err("sign key | sign note | sign file".into()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
