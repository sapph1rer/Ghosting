//! Signs updates; run by deploy/release.ps1. The password comes in GHOSTING_KEY_PASSWORD.
//!   sign key <keyfile> <update.pub>                    makes the key if there is none, and writes its public half
//!   sign note <keyfile> <version> <folder> <platform>=<file>...    writes <folder>/update.json for the files in it
use engine::store::{derive_key, open, random, seal};
use engine::update::{sign, Entry, Note};
use sha2::{Digest, Sha256};
use std::path::Path;
use vodozemac::Ed25519SecretKey;

/// salt (16) and the secret, sealed under the password.
fn secret(file: &Path, pass: &str) -> Result<Ed25519SecretKey, String> {
    let d = std::fs::read(file).map_err(|e| e.to_string())?;
    let (salt, sealed) = d.split_at_checked(16).ok_or("The key file is damaged")?;
    let s = open(&derive_key(pass, salt), sealed).ok_or("Wrong password for the update key")?;
    Ok(Ed25519SecretKey::from_slice(s.as_slice().try_into().map_err(|_| "The key file is damaged")?))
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
        _ => Err("sign key | sign note".into()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
