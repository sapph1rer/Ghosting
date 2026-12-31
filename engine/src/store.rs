//! Local encrypted storage: Argon2id(passphrase) -> AES-256-GCM over the
//! whole state. Also the AES-GCM helpers used for file attachments.
use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use sha2::{Digest, Sha256};
use std::path::Path;

const MAGIC: &[u8; 6] = b"GHOST1";
/// Same, plus a copy of the data key sealed under the recovery phrase: MAGIC, salt, len u16, slot, data.
const MAGIC_RECOVERY: &[u8; 6] = b"GHOST2";

/// Current: MAGIC, salt, duress slot (always there, so it doesn't tell whether one is set), len u16, recovery slot, data.
const MAGIC_DURESS: &[u8; 6] = b"GHOST3";
const DURESS_TEXT: usize = 512;
const DURESS_SLOT: usize = DURESS_TEXT + 12 + 16;

/// EFF large wordlist (CC BY 3.0), as in GhostAuth.
const WORDS: &str = include_str!("../assets/eff_large_wordlist.txt");
const PHRASE_WORDS: usize = 12;

/// 12 words (155 bits). The few list words containing `-` are skipped so dashes can separate words.
pub fn new_phrase() -> String {
    let words: Vec<&str> = WORDS.lines().filter_map(|l| l.split_whitespace().nth(1)).filter(|w| !w.contains('-')).collect();
    let fair = u16::MAX as usize + 1 - (u16::MAX as usize + 1) % words.len(); // no modulo bias
    std::iter::repeat_with(|| u16::from_le_bytes(random::<2>()) as usize)
        .filter(|n| *n < fair)
        .take(PHRASE_WORDS)
        .map(|n| words[n % words.len()])
        .collect::<Vec<_>>()
        .join(" ")
}

/// Any case, any mix of spaces and dashes. The words are high-entropy already, so no slow KDF.
fn phrase_key(text: &str) -> Option<[u8; 32]> {
    phrase_for(text, b"ghosting-recovery-v1\0")
}

/// The same words, but a separate key: a backup file must not help open the profile or the other way round.
/// `extra`: a password of the user's own on top, if they want one. Slow then (Argon2id).
pub fn backup_key(text: &str, extra: &str) -> Option<[u8; 32]> {
    if extra.is_empty() {
        return phrase_for(text, b"ghosting-backup-v1\0");
    }
    Some(derive_key(extra, &phrase_for(text, b"ghosting-extra-v1\0")?))
}

/// Where the copy of the account waits on the server. Says nothing about the key.
pub fn safe_name(key: &[u8; 32]) -> String {
    Sha256::new().chain_update(b"ghosting-safe-v1\0").chain_update(key).finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn phrase_for(text: &str, purpose: &[u8]) -> Option<[u8; 32]> {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| c.is_whitespace() || c == '-').filter(|w| !w.is_empty()).collect();
    (words.len() == PHRASE_WORDS).then(|| Sha256::new().chain_update(purpose).chain_update(words.join(" ")).finalize().into())
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("os rng");
    b
}

pub fn derive_key(pass: &str, salt: &[u8]) -> [u8; 32] {
    let params = Params::new(64 * 1024, 3, 1, Some(32)).expect("argon2 params");
    let mut key = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(pass.as_bytes(), salt, &mut key)
        .expect("argon2");
    key
}

/// nonce(12) || ciphertext+tag
pub fn seal(key: &[u8; 32], pt: &[u8]) -> Vec<u8> {
    let nonce = random::<12>();
    let ct = Aes256Gcm::new(key.into()).encrypt(Nonce::from_slice(&nonce), pt).expect("aes-gcm");
    [nonce.as_slice(), &ct].concat()
}

pub fn open(key: &[u8; 32], data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 12 {
        return None;
    }
    let (nonce, ct) = data.split_at(12);
    Aes256Gcm::new(key.into()).decrypt(Nonce::from_slice(nonce), ct).ok()
}

fn noise() -> Vec<u8> {
    random::<DURESS_SLOT>().to_vec()
}

pub struct Vault {
    pub key: [u8; 32],
    pub salt: [u8; 16],
    /// The data key sealed under the recovery phrase, if the user made one.
    recovery: Option<Vec<u8>>,
    /// Random unless the user set a duress password.
    duress: Vec<u8>,
}

impl Drop for Vault {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.key);
    }
}

/// Whether the locked profile can be opened with a recovery phrase.
pub fn has_recovery(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|d| parse(&d).is_some_and(|p| p.recovery.is_some()))
}

struct File<'a> {
    salt: [u8; 16],
    duress: Option<&'a [u8]>,
    recovery: Option<&'a [u8]>,
    sealed: &'a [u8],
}

fn parse(data: &[u8]) -> Option<File<'_>> {
    let magic = data.get(..6)?;
    let salt: [u8; 16] = data.get(6..22)?.try_into().ok()?;
    let mut rest = &data[22..];
    if magic == MAGIC {
        return Some(File { salt, duress: None, recovery: None, sealed: rest });
    }
    let duress = (magic == MAGIC_DURESS).then(|| rest.get(..DURESS_SLOT));
    if let Some(d) = duress {
        d?;
        rest = &rest[DURESS_SLOT..];
    } else if magic != MAGIC_RECOVERY {
        return None;
    }
    let len = u16::from_le_bytes(rest.get(..2)?.try_into().ok()?) as usize;
    let slot = rest.get(2..2 + len)?;
    Some(File { salt, duress: duress.flatten(), recovery: (len > 0).then_some(slot), sealed: &rest[2 + len..] })
}

/// The key this password gives for this profile. Slow. None = not a profile.
pub fn password_key(path: &Path, pass: &str) -> std::io::Result<Option<[u8; 32]>> {
    Ok(parse(&std::fs::read(path)?).map(|f| derive_key(pass, &f.salt)))
}

/// What was stored with the duress password, if `key` came from it, and a vault for the empty profile that follows.
pub fn duress(path: &Path, key: &[u8; 32]) -> Option<(String, Vault)> {
    let data = std::fs::read(path).ok()?;
    let f = parse(&data)?;
    let text = String::from_utf8(open(key, f.duress?)?).ok()?;
    Some((text.trim_end().to_string(), Vault { key: *key, salt: f.salt, recovery: None, duress: noise() }))
}

impl Vault {
    pub fn create(pass: &str) -> Self {
        let salt = random::<16>();
        Vault { key: derive_key(pass, &salt), salt, recovery: None, duress: noise() }
    }

    /// Ok(None) = wrong passphrase or corrupted file.
    pub fn unlock(path: &Path, pass: &str) -> std::io::Result<Option<(Self, Vec<u8>)>> {
        Self::unlock_with(path, |salt| derive_key(pass, salt))
    }

    /// Quick unlock: the key itself (kept wrapped by the phone's secure hardware), no Argon2id.
    pub fn unlock_with_key(path: &Path, key: [u8; 32]) -> std::io::Result<Option<(Self, Vec<u8>)>> {
        Self::unlock_with(path, |_| key)
    }

    fn unlock_with(path: &Path, key: impl FnOnce(&[u8]) -> [u8; 32]) -> std::io::Result<Option<(Self, Vec<u8>)>> {
        let data = std::fs::read(path)?;
        let Some(f) = parse(&data) else { return Ok(None) };
        let v = Vault { key: key(&f.salt), salt: f.salt, recovery: f.recovery.map(<[u8]>::to_vec), duress: f.duress.map_or_else(noise, <[u8]>::to_vec) };
        Ok(open(&v.key, f.sealed).map(|pt| (v, pt)))
    }

    /// Ok(None) = wrong phrase, no phrase was made, or corrupted file. Save right after.
    pub fn recover(path: &Path, phrase: &str, new_pass: &str) -> std::io::Result<Option<(Self, Vec<u8>)>> {
        let data = std::fs::read(path)?;
        let (Some(File { recovery: Some(slot), sealed, .. }), Some(pk)) = (parse(&data), phrase_key(phrase)) else { return Ok(None) };
        let Some(old) = open(&pk, slot).and_then(|k| <[u8; 32]>::try_from(k).ok()) else { return Ok(None) };
        let Some(pt) = open(&old, sealed) else { return Ok(None) };
        let mut v = Vault::create(new_pass);
        v.recovery = Some(seal(&pk, &v.key));
        Ok(Some((v, pt)))
    }

    pub fn has_recovery(&self) -> bool {
        self.recovery.is_some()
    }

    /// Slow.
    pub fn is_password(&self, password: &str) -> bool {
        derive_key(password, &self.salt) == self.key
    }

    /// Let this phrase open the profile. Does nothing if it isn't 12 words.
    pub fn use_phrase(&mut self, phrase: &str) {
        if let Some(k) = phrase_key(phrase) {
            self.recovery = Some(seal(&k, &self.key));
        }
    }

    /// `text` is what the duress password will reveal. Slow.
    pub fn set_duress(&mut self, pass: &str, text: &str) -> Result<(), String> {
        if text.len() > DURESS_TEXT {
            return Err("The server address is too long".into());
        }
        // Padded by bytes, not characters: a slot of any other size would make the whole file unreadable.
        let mut padded = [b' '; DURESS_TEXT];
        padded[..text.len()].copy_from_slice(text.as_bytes());
        self.duress = seal(&derive_key(pass, &self.salt), &padded);
        Ok(())
    }

    pub fn remove_duress(&mut self) {
        self.duress = noise();
    }

    pub fn remove_recovery(&mut self) {
        self.recovery = None;
    }

    pub fn save(&self, path: &Path, pt: &[u8]) -> std::io::Result<()> {
        let slot = self.recovery.as_deref().unwrap_or_default();
        // Better to keep the last good file than to write one nobody can open.
        if self.duress.len() != DURESS_SLOT || slot.len() > u16::MAX as usize {
            return Err(std::io::Error::other("bad key slot"));
        }
        write(path, &[MAGIC_DURESS.as_slice(), &self.salt, &self.duress, &(slot.len() as u16).to_le_bytes(), slot, &seal(&self.key, pt)].concat())
    }
}

/// All or nothing, and on the disk before this returns: ratchet state must never go back in time.
pub fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_data()?;
    drop(f);
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_roundtrip_and_wrong_pass() {
        let p = std::env::temp_dir().join(format!("ghost-test-{}.db", std::process::id()));
        let v = Vault::create("correct horse");
        v.save(&p, b"hello").unwrap();
        let (_, pt) = Vault::unlock(&p, "correct horse").unwrap().unwrap();
        assert_eq!(pt, b"hello");
        assert!(Vault::unlock(&p, "wrong").unwrap().is_none());
        assert_eq!(Vault::unlock_with_key(&p, v.key).unwrap().unwrap().1, b"hello");
        assert!(Vault::unlock_with_key(&p, [0; 32]).unwrap().is_none());
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn duress_slot_opens_only_with_its_password_and_never_shows() {
        let p = std::env::temp_dir().join(format!("ghost-duress-{}.db", std::process::id()));
        let mut v = Vault::create("correct horse");
        v.save(&p, b"hello").unwrap();
        let (len, before) = (std::fs::metadata(&p).unwrap().len(), std::fs::read(&p).unwrap());
        v.save(&p, b"hello").unwrap();
        assert_eq!(before[..22 + DURESS_SLOT], std::fs::read(&p).unwrap()[..22 + DURESS_SLOT], "the filler never changes by itself");
        v.set_duress("open it now", "{}").unwrap();
        v.save(&p, b"hello").unwrap();
        assert_eq!(len, std::fs::metadata(&p).unwrap().len(), "same size with and without");
        let key = |s| password_key(&p, s).unwrap().unwrap();
        assert_eq!(duress(&p, &key("open it now")).unwrap().0, "{}");
        assert!(duress(&p, &key("correct horse")).is_none() && duress(&p, &key("something else")).is_none());
        let (v2, pt) = Vault::unlock(&p, "correct horse").unwrap().unwrap();
        v2.save(&p, &pt).unwrap();
        assert!(duress(&p, &key("open it now")).is_some(), "survives a save");
        // files from before
        for old in [[MAGIC.as_slice(), &v.salt, &seal(&v.key, b"old")].concat(), [MAGIC_RECOVERY.as_slice(), &v.salt, &3u16.to_le_bytes(), b"abc", &seal(&v.key, b"old")].concat()] {
            std::fs::write(&p, &old).unwrap();
            assert_eq!(Vault::unlock(&p, "correct horse").unwrap().unwrap().1, b"old");
            (0..old.len()).for_each(|n| drop(parse(&old[..n])));
        }
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn recovery_phrase_resets_a_forgotten_password() {
        let p = std::env::temp_dir().join(format!("ghost-recovery-{}.db", std::process::id()));
        let mut v = Vault::create("master password");
        assert!(!v.has_recovery() && !v.is_password("not it"));
        let phrase = new_phrase();
        v.use_phrase(&phrase);
        assert_eq!(phrase.split(' ').count(), 12);
        v.save(&p, b"hello").unwrap();
        assert!(Vault::unlock(&p, "master password").unwrap().unwrap().0.has_recovery());
        assert!(Vault::recover(&p, "wrong words", "new password").unwrap().is_none());
        let typed = format!("  {}\n", phrase.to_uppercase().replace(' ', " - "));
        let (v2, pt) = Vault::recover(&p, &typed, "new password").unwrap().unwrap();
        v2.save(&p, &pt).unwrap();
        assert_eq!(Vault::unlock(&p, "new password").unwrap().unwrap().1, b"hello");
        assert!(Vault::unlock(&p, "master password").unwrap().is_none());
        // one key without the extra password, another with each, and a name that gives none of them away
        let keys: std::collections::HashSet<_> = ["", "a", "b"].iter().flat_map(|x| backup_key(&typed, x)).collect();
        assert!(keys.len() == 3 && keys.contains(&backup_key(&phrase, "a").unwrap()) && backup_key("one two", "a").is_none());
        assert!(proto::valid_blob(&safe_name(&[1; 32])) && safe_name(&[1; 32]) != safe_name(&[2; 32]));
        // the phrase stays valid after a reset, until it is removed
        let (mut v3, pt) = Vault::recover(&p, &phrase, "third password").unwrap().unwrap();
        v3.remove_recovery();
        v3.save(&p, &pt).unwrap();
        assert!(Vault::recover(&p, &phrase, "x password").unwrap().is_none());
        std::fs::remove_file(p).unwrap();
    }
}
