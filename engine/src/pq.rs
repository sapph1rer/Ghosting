//! Messages between two devices: Signal's own library (PQXDH, then the Triple Ratchet = Double Ratchet + SPQR), so that
//! the first handshake and every key after it also hold against a quantum computer. Here is only the storage it asks for
//! and the binding of its identity key to our device id. Olm (chat.rs) stays for devices whose app is older.
use async_trait::async_trait;
use futures_util::FutureExt;
use libsignal_protocol::{self as signal, error::Result as SignalResult, kem, *};
use proto::SignedKey;
use rand::{rngs::OsRng, TryRngCore};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::time::SystemTime;
use vodozemac::{base64_decode as b64d, base64_encode as b64};

/// Bytes, as base64 in the profile.
#[derive(Clone, PartialEq)]
struct Raw(Vec<u8>);

impl Serialize for Raw {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&b64(&self.0))
    }
}

impl<'de> Deserialize<'de> for Raw {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        b64d(String::deserialize(d)?).map(Raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
struct Identity {
    /// Our key pair; empty until `Keys::ready`.
    own: Option<Raw>,
    registration: u32,
    /// Everyone else's public identity key, by device. It never changes: a new installation is a new device.
    peers: HashMap<String, Raw>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
struct Sessions(HashMap<String, Raw>);
#[derive(Serialize, Deserialize, Clone, Default)]
struct OneTime(BTreeMap<u32, Raw>);
#[derive(Serialize, Deserialize, Clone, Default)]
struct Signed(BTreeMap<u32, Raw>);

#[derive(Serialize, Deserialize, Clone)]
struct KyberKey {
    record: Raw,
    /// The last resort is used again when the one-time keys have run out; then who used it is remembered, against replays.
    last: bool,
    seen: Vec<Raw>,
}
#[derive(Serialize, Deserialize, Clone, Default)]
struct Kyber(BTreeMap<u32, KyberKey>);

/// This device's keys and its sessions with other devices.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Keys {
    identity: Identity,
    sessions: Sessions,
    one: OneTime,
    signed: Signed,
    kyber: Kyber,
    next: u32,
    /// The bundle for when the one-time ones have run out, and when it was made.
    last: Option<SignedKey>,
    last_at: u64,
}

/// What another device needs to start a session. The whole of it is signed by the device key.
#[derive(Serialize, Deserialize)]
struct Bundle {
    registration: u32,
    identity: Raw,
    one: Option<(u32, Raw)>,
    signed: (u32, Raw, Raw),
    kyber: (u32, Raw, Raw),
}

/// Its own prefix, so it can never pass for another kind of key.
fn bundle_message(bundle: &str) -> String {
    format!("ghosting-pqxdh:{bundle}")
}

fn identity_message(key: &[u8]) -> String {
    format!("ghosting-signal-identity:{}", b64(key))
}

type Sign<'a> = &'a dyn Fn(&str) -> String;

fn address(device: &str) -> ProtocolAddress {
    ProtocolAddress::new(device.into(), DeviceId::new(1).expect("1 to 127"))
}

/// Our storage is a map: nothing the library awaits ever has to wait.
fn now<T>(f: impl std::future::Future<Output = SignalResult<T>>) -> Result<T, String> {
    f.now_or_never().expect("no waiting").map_err(|e| e.to_string())
}

fn text(e: SignalProtocolError) -> String {
    e.to_string()
}

/// How long an older signed key is kept for messages still on their way.
const OLD_KEYS: usize = 3;
/// One-time bundles kept. Anyone may take one from the relay and never use it, so there must be an end to them.
const MAX_ONE: usize = 300;

impl Keys {
    /// Make our identity, once.
    pub fn ready(&mut self) {
        if self.identity.own.is_none() {
            let mut rng = OsRng.unwrap_err();
            self.identity.own = Some(Raw(IdentityKeyPair::generate(&mut rng).serialize().into()));
            // 14 bits, as Signal has it.
            self.identity.registration = u32::from(u16::from_le_bytes(crate::store::random::<2>()) & 0x3FFF).max(1);
        }
    }

    fn own(&self) -> SignalResult<IdentityKeyPair> {
        self.identity.pair()
    }

    fn id(&mut self) -> u32 {
        // 24 bits, as Signal has it.
        self.next = self.next % 0xFF_FFFF + 1;
        self.next
    }

    fn kyber_key(&mut self, last: bool) -> SignalResult<(u32, Raw, Raw)> {
        let id = self.id();
        let r = KyberPreKeyRecord::generate(kem::KeyType::Kyber1024, id.into(), self.own()?.private_key())?;
        self.kyber.0.insert(id, KyberKey { record: Raw(r.serialize()?), last, seen: vec![] });
        Ok((id, Raw(r.public_key()?.serialize().into()), Raw(r.signature()?)))
    }

    fn signed_key(&mut self) -> SignalResult<()> {
        let mut rng = OsRng.unwrap_err();
        let (id, k) = (self.id(), KeyPair::generate(&mut rng));
        let sig = self.own()?.private_key().calculate_signature(&k.public_key.serialize(), &mut rng)?;
        let r = SignedPreKeyRecord::new(id.into(), Timestamp::from_epoch_millis(0), &k, &sig);
        self.signed.0.insert(id, Raw(r.serialize()?));
        while self.signed.0.len() > OLD_KEYS {
            self.signed.0.pop_first();
        }
        Ok(())
    }

    fn bundle(&mut self, one: bool, sign: Sign) -> SignalResult<SignedKey> {
        let kyber = self.kyber_key(!one)?;
        let one = if one {
            let (id, k) = (self.id(), KeyPair::generate(&mut OsRng.unwrap_err()));
            self.one.0.insert(id, Raw(PreKeyRecord::new(id.into(), &k).serialize()?));
            Some((id, Raw(k.public_key.serialize().into())))
        } else {
            None
        };
        let (id, r) = self.signed.0.last_key_value().ok_or(SignalProtocolError::InvalidSignedPreKeyId)?;
        let r = SignedPreKeyRecord::deserialize(&r.0)?;
        let signed = (*id, Raw(r.public_key()?.serialize().into()), Raw(r.signature()?));
        let identity = Raw(self.own()?.identity_key().serialize().into());
        let key = serde_json::to_string(&Bundle { registration: self.identity.registration, identity, one, signed, kyber }).expect("serialize");
        Ok(SignedKey { sig: sign(&bundle_message(&key)), key })
    }

    /// `n` new one-time bundles and the last resort, which is renewed after `age` seconds.
    pub fn publish(&mut self, n: usize, at: u64, age: u64, sign: Sign) -> Result<(SignedKey, Vec<SignedKey>), String> {
        self.ready();
        if self.last.is_none() || at.saturating_sub(self.last_at) > age {
            self.signed_key().map_err(text)?;
            self.last = Some(self.bundle(false, sign).map_err(text)?);
            self.last_at = at;
            let old: Vec<u32> = self.kyber.0.iter().filter(|(_, k)| k.last).map(|(id, _)| *id).collect();
            for id in old.iter().rev().skip(OLD_KEYS) {
                self.kyber.0.remove(id);
            }
        }
        let one = (0..n).map(|_| self.bundle(true, sign)).collect::<SignalResult<_>>().map_err(text)?;
        while self.one.0.len() > MAX_ONE {
            self.one.0.pop_first();
        }
        let old: Vec<u32> = self.kyber.0.iter().filter(|(_, k)| !k.last).map(|(id, _)| *id).collect();
        for id in old.iter().rev().skip(MAX_ONE) {
            self.kyber.0.remove(id);
        }
        Ok((self.last.clone().expect("set above"), one))
    }

    /// There is a session to write with. One that got no answer for a month is not: a new one is needed.
    pub fn knows(&self, device: &str) -> bool {
        let r = self.sessions.0.get(device).and_then(|s| SessionRecord::deserialize(&s.0).ok());
        r.is_some_and(|r| r.has_usable_sender_chain(SystemTime::now(), SessionUsabilityRequirements::all()).unwrap_or(false))
    }

    /// This device has had a session of this kind, so its app is new enough: never go back to Olm with it.
    pub fn met(&self, device: &str) -> bool {
        self.sessions.0.contains_key(device)
    }

    #[cfg(test)]
    pub fn expire(&mut self, device: &str) {
        let mut r = SessionRecord::deserialize(&self.sessions.0[device].0).unwrap();
        r.archive_current_state().unwrap();
        self.sessions.0.insert(device.into(), Raw(r.serialize().unwrap()));
    }

    pub fn forget(&mut self, device: &str) {
        self.sessions.0.remove(device);
        self.identity.peers.remove(device);
    }

    /// Start a session with the bundle the relay gave for `device`. `verify` checks a signature by that device.
    pub fn start(&mut self, me: &str, device: &str, b: &SignedKey, verify: impl Fn(&str, &str) -> Result<(), String>) -> Result<(), String> {
        verify(&bundle_message(&b.key), &b.sig)?;
        self.ready();
        let b: Bundle = serde_json::from_str(&b.key).map_err(|e| e.to_string())?;
        let run = || -> SignalResult<PreKeyBundle> {
            let one = b.one.map(|(id, k)| PublicKey::deserialize(&k.0).map(|k| (id.into(), k))).transpose()?;
            let ((sid, sk, ss), (kid, kk, ks)) = (b.signed, b.kyber);
            let (sk, kk) = (PublicKey::deserialize(&sk.0)?, kem::PublicKey::deserialize(&kk.0)?);
            PreKeyBundle::new(b.registration, DeviceId::new(1).expect("1 to 127"), one, sid.into(), sk, ss.0, kid.into(), kk, ks.0, IdentityKey::decode(&b.identity.0)?)
        };
        let bundle = run().map_err(text)?;
        let mut rng = OsRng.unwrap_err();
        now(process_prekey_bundle(&address(device), &address(me), &mut self.sessions, &mut self.identity, &bundle, SystemTime::now(), &mut rng))
    }

    /// (type, message, our identity key signed by our device key).
    pub fn encrypt(&mut self, me: &str, device: &str, plain: &[u8], sign: Sign) -> Result<(u8, Vec<u8>, String), String> {
        let mut rng = OsRng.unwrap_err();
        let m = now(message_encrypt(plain, &address(device), &address(me), &mut self.sessions, &mut self.identity, SystemTime::now(), &mut rng))?;
        let ty = m.message_type() as u8;
        let sig = if ty == CiphertextMessageType::PreKey as u8 { sign(&identity_message(&self.own().map_err(text)?.identity_key().serialize())) } else { String::new() };
        Ok((ty, m.serialize().to_vec(), sig))
    }

    pub fn decrypt(&mut self, me: &str, device: &str, ty: u8, body: &[u8], sig: &str, verify: impl Fn(&str, &str) -> Result<(), String>) -> Result<Vec<u8>, String> {
        let (from, to) = (address(device), address(me));
        let mut rng = OsRng.unwrap_err();
        if ty == CiphertextMessageType::Whisper as u8 {
            let m = SignalMessage::try_from(body).map_err(text)?;
            return now(signal::message_decrypt_signal(&m, &from, &to, &mut self.sessions, &mut self.identity, &mut rng));
        }
        if ty != CiphertextMessageType::PreKey as u8 {
            return Err("Unknown kind of message".into());
        }
        let m = PreKeySignalMessage::try_from(body).map_err(text)?;
        // Bind the sender's identity key to the device id the letter claims.
        verify(&identity_message(&m.identity_key().serialize()), sig)?;
        now(signal::message_decrypt_prekey(&m, &from, &to, &mut self.sessions, &mut self.identity, &mut self.one, &self.signed, &mut self.kyber, &mut rng))
    }
}

impl Identity {
    fn pair(&self) -> SignalResult<IdentityKeyPair> {
        IdentityKeyPair::try_from(self.own.as_ref().map_or(&[][..], |k| &k.0))
    }
}

#[async_trait(?Send)]
impl IdentityKeyStore for Identity {
    async fn get_identity_key_pair(&self) -> SignalResult<IdentityKeyPair> {
        self.pair()
    }

    async fn get_local_registration_id(&self) -> SignalResult<u32> {
        Ok(self.registration)
    }

    async fn save_identity(&mut self, a: &ProtocolAddress, k: &IdentityKey) -> SignalResult<IdentityChange> {
        let old = self.peers.insert(a.name().into(), Raw(k.serialize().into()));
        Ok(IdentityChange::from_changed(old.is_some_and(|o| o.0[..] != k.serialize()[..])))
    }

    async fn is_trusted_identity(&self, a: &ProtocolAddress, k: &IdentityKey, _: Direction) -> SignalResult<bool> {
        Ok(self.peers.get(a.name()).is_none_or(|p| p.0[..] == k.serialize()[..]))
    }

    async fn get_identity(&self, a: &ProtocolAddress) -> SignalResult<Option<IdentityKey>> {
        self.peers.get(a.name()).map(|k| IdentityKey::decode(&k.0)).transpose()
    }
}

#[async_trait(?Send)]
impl SessionStore for Sessions {
    async fn load_session(&self, a: &ProtocolAddress) -> SignalResult<Option<SessionRecord>> {
        self.0.get(a.name()).map(|s| SessionRecord::deserialize(&s.0)).transpose()
    }

    async fn store_session(&mut self, a: &ProtocolAddress, r: &SessionRecord) -> SignalResult<()> {
        self.0.insert(a.name().into(), Raw(r.serialize()?));
        Ok(())
    }
}

#[async_trait(?Send)]
impl PreKeyStore for OneTime {
    async fn get_pre_key(&self, id: PreKeyId) -> SignalResult<PreKeyRecord> {
        PreKeyRecord::deserialize(&self.0.get(&id.into()).ok_or(SignalProtocolError::InvalidPreKeyId)?.0)
    }

    async fn save_pre_key(&mut self, id: PreKeyId, r: &PreKeyRecord) -> SignalResult<()> {
        self.0.insert(id.into(), Raw(r.serialize()?));
        Ok(())
    }

    async fn remove_pre_key(&mut self, id: PreKeyId) -> SignalResult<()> {
        self.0.remove(&id.into());
        Ok(())
    }
}

#[async_trait(?Send)]
impl SignedPreKeyStore for Signed {
    async fn get_signed_pre_key(&self, id: SignedPreKeyId) -> SignalResult<SignedPreKeyRecord> {
        SignedPreKeyRecord::deserialize(&self.0.get(&id.into()).ok_or(SignalProtocolError::InvalidSignedPreKeyId)?.0)
    }

    async fn save_signed_pre_key(&mut self, id: SignedPreKeyId, r: &SignedPreKeyRecord) -> SignalResult<()> {
        self.0.insert(id.into(), Raw(r.serialize()?));
        Ok(())
    }
}

#[async_trait(?Send)]
impl KyberPreKeyStore for Kyber {
    async fn get_kyber_pre_key(&self, id: KyberPreKeyId) -> SignalResult<KyberPreKeyRecord> {
        KyberPreKeyRecord::deserialize(&self.0.get(&id.into()).ok_or(SignalProtocolError::InvalidKyberPreKeyId)?.record.0)
    }

    async fn save_kyber_pre_key(&mut self, id: KyberPreKeyId, r: &KyberPreKeyRecord) -> SignalResult<()> {
        self.0.insert(id.into(), KyberKey { record: Raw(r.serialize()?), last: false, seen: vec![] });
        Ok(())
    }

    async fn mark_kyber_pre_key_used(&mut self, id: KyberPreKeyId, _: SignedPreKeyId, base: &PublicKey) -> SignalResult<()> {
        let id = id.into();
        let k = self.0.get_mut(&id).ok_or(SignalProtocolError::InvalidKyberPreKeyId)?;
        if !k.last {
            self.0.remove(&id);
            return Ok(());
        }
        let base = Raw(base.serialize().into());
        if k.seen.contains(&base) {
            return Err(SignalProtocolError::InvalidMessage(CiphertextMessageType::PreKey, "reused base key".into()));
        }
        k.seen.push(base);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device() -> Keys {
        let mut k = Keys::default();
        k.ready();
        k
    }

    /// Signatures are vodozemac's business; here one is the text itself.
    fn sign(m: &str) -> String {
        m.into()
    }
    fn check(m: &str, s: &str) -> Result<(), String> {
        (m == s).then_some(()).ok_or("bad signature".into())
    }

    #[test]
    fn talks_both_ways_and_survives_being_saved() {
        let (mut a, mut b) = (device(), device());
        let (last, mut one) = b.publish(2, 100, 50, &sign).unwrap();
        let bundle = one.remove(0);
        let mut forged = bundle.clone();
        forged.key.push(' ');
        assert!(a.start("a", "b", &forged, check).is_err() && !a.knows("b"));
        a.start("a", "b", &bundle, check).unwrap();
        let (ty, m, sig) = a.encrypt("a", "b", b"hello", &sign).unwrap();
        assert!(b.decrypt("b", "a", ty, &m, "someone else", check).is_err());
        assert_eq!(b.decrypt("b", "a", ty, &m, &sig, check).unwrap(), b"hello");
        assert!(b.decrypt("b", "a", ty, &m, &sig, check).is_err(), "a replay");
        assert_eq!((b.one.0.len(), b.kyber.0.len()), (1, 2), "one-time keys are gone after use");
        for i in 0..30u8 {
            let (x, y) = if i % 3 == 0 { (&mut a, &mut b) } else { (&mut b, &mut a) };
            let (from, to) = if i % 3 == 0 { ("a", "b") } else { ("b", "a") };
            let (ty, m, sig) = x.encrypt(from, to, &[i], &sign).unwrap();
            assert_eq!(y.decrypt(to, from, ty, &m, &sig, check).unwrap(), [i]);
            *x = serde_json::from_str(&serde_json::to_string(x).unwrap()).unwrap();
        }
        let s = now(b.sessions.load_session(&address("a"))).unwrap().unwrap();
        assert!(s.current_pq_state().is_some_and(|p| !p.is_empty()), "the post-quantum ratchet runs");
        // The last resort works for many, but not twice for the same message.
        for name in ["c", "d"] {
            let mut c = device();
            c.start(name, "b", &last, check).unwrap();
            let (ty, m, sig) = c.encrypt(name, "b", b"hi", &sign).unwrap();
            assert_eq!(b.decrypt("b", name, ty, &m, &sig, check).unwrap(), b"hi");
            b.forget(name);
            assert!(b.decrypt("b", name, ty, &m, &sig, check).is_err(), "a replay of a forgotten session");
        }
        // Taken and never used: the newest stay, and so does the last resort.
        let mut k = device();
        k.publish(MAX_ONE, 1, 50, &sign).unwrap();
        let (_, new) = k.publish(20, 1, 50, &sign).unwrap();
        assert_eq!((k.one.0.len(), k.kyber.0.len()), (MAX_ONE, MAX_ONE + 1));
        let mut c = device();
        c.start("c", "k", &new[0], check).unwrap();
        let (ty, m, sig) = c.encrypt("c", "k", b"hi", &sign).unwrap();
        assert_eq!(k.decrypt("k", "c", ty, &m, &sig, check).unwrap(), b"hi");
        // Renewed when old; the one before still opens what is on its way.
        let mut late = device();
        late.start("e", "b", &last, check).unwrap();
        assert_ne!(b.publish(0, 200, 50, &sign).unwrap().0.key, last.key);
        let (ty, m, sig) = late.encrypt("e", "b", b"late", &sign).unwrap();
        assert_eq!(b.decrypt("b", "e", ty, &m, &sig, check).unwrap(), b"late");
    }
}
