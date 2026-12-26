//! The outer layer the relay sees: HPKE (RFC 9180) to the receiving device, around a padded message.
//! It hides who sent it and how long it is. X-Wing (X25519 + ML-KEM-768) also keeps ciphertext recorded
//! today unreadable to a future quantum computer. The Olm / Megolm message inside is what authenticates
//! the sender and gives forward secrecy; this layer only adds to it.
use hpke::{aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::XWing, Deserializable, Kem, OpModeR, OpModeS, Serializable};
use vodozemac::{base64_decode as b64d, base64_encode as b64};

const INFO: &[u8] = b"ghosting-envelope-v2";
/// Every envelope is at least this long, so "ok" and a paragraph look the same.
const MIN_MESSAGE: usize = 4096;
const MIN_FILE: usize = 64 << 10;

type Sk = <XWing as Kem>::PrivateKey;
type Pk = <XWing as Kem>::PublicKey;
type Enc = <XWing as Kem>::EncappedKey;

/// A new (secret, public) key pair, base64.
pub fn keypair() -> (String, String) {
    let (sk, _) = XWing::gen_keypair();
    let sk = b64(sk.to_bytes());
    let pk = public(&sk).expect("just made");
    (sk, pk)
}

pub fn public(sk: &str) -> Option<String> {
    let sk = Sk::from_bytes(&b64d(sk).ok()?).ok()?;
    Some(b64(XWing::sk_to_pk(&sk).to_bytes()))
}

/// ISO/IEC 7816-4: a 1 bit, then zeros.
fn pad(mut data: Vec<u8>, size: usize) -> Vec<u8> {
    data.push(0x80);
    data.resize(size.max(data.len()), 0);
    data
}

fn unpad(mut data: Vec<u8>) -> Option<Vec<u8>> {
    let end = data.iter().rposition(|b| *b != 0)?;
    (data[end] == 0x80).then(|| {
        data.truncate(end);
        data
    })
}

/// Padmé (Nikitin et al., "Reducing Metadata Leakage from Encrypted Files", PETS 2019): at most 12% larger,
/// and only O(log log n) bits of the size remain visible.
fn padme(len: usize) -> usize {
    let e = len.max(2).ilog2();
    let s = e.ilog2() + 1;
    let mask = (1usize << (e - s.min(e))) - 1;
    (len + mask) & !mask
}

pub fn pad_file(data: &[u8]) -> Vec<u8> {
    pad(data.to_vec(), padme(data.len() + 1).max(MIN_FILE))
}

pub fn unpad_file(data: Vec<u8>) -> Option<Vec<u8>> {
    unpad(data)
}

/// Seal `msg` so only device `to`, holder of `pk`, can open it.
pub fn seal(pk: &str, to: &str, msg: &[u8]) -> Result<String, String> {
    let pk = b64d(pk).ok().and_then(|k| Pk::from_bytes(&k).ok()).ok_or("bad envelope key")?;
    let size = (msg.len() + 1).next_power_of_two().max(MIN_MESSAGE);
    let msg = pad(msg.to_vec(), size);
    let (enc, ct) = hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, XWing>(&OpModeS::Base, &pk, INFO, &msg, to.as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(b64([enc.to_bytes().as_slice(), &ct].concat()))
}

pub fn open(sk: &str, me: &str, envelope: &str) -> Option<Vec<u8>> {
    let sk = Sk::from_bytes(&b64d(sk).ok()?).ok()?;
    let data = b64d(envelope).ok()?;
    let (enc, ct) = data.split_at_checked(Enc::size())?;
    let enc = Enc::from_bytes(enc).ok()?;
    let pt = hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, XWing>(&OpModeR::Base, &sk, &enc, INFO, ct, me.as_bytes()).ok()?;
    unpad(pt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelopes_hide_length_and_open_only_for_the_right_device() {
        let (sk, pk) = keypair();
        let short = seal(&pk, "bob", b"ok").unwrap();
        let long = seal(&pk, "bob", &[7; 3000]).unwrap();
        assert_eq!(short.len(), long.len());
        assert_eq!(open(&sk, "bob", &short).unwrap(), b"ok");
        assert_eq!(open(&sk, "bob", &long).unwrap(), [7; 3000]);
        assert!(open(&sk, "eve", &short).is_none(), "bound to the receiving device");
        assert!(open(&keypair().0, "bob", &short).is_none());
        let mut bad = b64d(&short).unwrap();
        *bad.last_mut().unwrap() ^= 1;
        assert!(open(&sk, "bob", &b64(bad)).is_none());
        assert!(open(&sk, "bob", "").is_none());
    }

    #[test]
    fn file_padding_round_trips_and_stays_small() {
        for n in [0, 1, 65_535, 65_536, 1_000_000, 15 << 20] {
            let p = pad_file(&vec![0; n]);
            assert!(p.len() > n && p.len() <= (n + 1 + n / 8).max(MIN_FILE), "{n} -> {}", p.len());
            assert_eq!(unpad_file(p).unwrap().len(), n);
        }
        assert_eq!(pad_file(&vec![1; 1_000_000]).len(), pad_file(&vec![1; 1_001_000]).len());
        assert!(pad_file(&vec![0; 15 << 20]).len() + 28 <= crate::MAX_BLOB);
    }
}
