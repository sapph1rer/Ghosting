//! Waking a phone through Google's push service, by the same standards a website uses: Web Push (RFC 8030) signed with
//! VAPID (RFC 8292). No account with Google is needed, and the push says nothing: every one is the same few bytes.

use aws_lc_rs::{
    rand::SystemRandom,
    signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING},
};

/// Addresses of phones there start like this.
pub const GOOGLE: &str = "https://fcm.googleapis.com/fcm/send/";

/// How long Google keeps a push for a phone that is off. Whatever waits longer is fetched when the app is opened.
const KEEP: &str = "86400";

/// Proves that it is the same server every time, so nobody else can wake our phones.
pub struct Vapid {
    key: EcdsaKeyPair,
    /// What the app registers with.
    pub public: String,
}

fn url64(b: &[u8]) -> String {
    vodozemac::base64_encode(b).replace('+', "-").replace('/', "_")
}

impl Vapid {
    pub fn new_key() -> Vec<u8> {
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new()).expect("rng").as_ref().to_vec()
    }

    pub fn load(pkcs8: &[u8]) -> Option<Self> {
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8).ok()?;
        let public = url64(key.public_key().as_ref());
        Some(Vapid { key, public })
    }

    /// The Authorization header. `until`: seconds since 1970, at most a day away.
    fn pass(&self, until: u64) -> String {
        let claims = format!(r#"{{"aud":"https://fcm.googleapis.com","exp":{until},"sub":"https://ghostrelay.link/en/support/"}}"#);
        let said = format!("{}.{}", url64(br#"{"typ":"JWT","alg":"ES256"}"#), url64(claims.as_bytes()));
        let sig = self.key.sign(&SystemRandom::new(), said.as_bytes()).expect("rng");
        format!("vapid t={said}.{}, k={}", url64(sig.as_ref()), self.public)
    }

    /// False: Google doesn't know this address any more.
    pub fn wake(&self, a: &ureq::Agent, url: &str, now: u64) -> bool {
        let r = a
            .post(url)
            .header("Authorization", self.pass(now + 12 * 3600))
            .header("TTL", KEEP)
            .header("Urgency", "high") // or a sleeping phone hears it hours later
            // The standard wants the content encrypted. There is none; the bytes only make Google pass it on.
            .header("Content-Encoding", "aes128gcm")
            .send(&[0u8; 32][..]);
        !matches!(r, Err(ureq::Error::StatusCode(404 | 410)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};

    #[test]
    fn the_pass_is_what_rfc_8292_asks_for() {
        let v = Vapid::load(&Vapid::new_key()).unwrap();
        assert!(Vapid::load(b"junk").is_none());
        let un = |s: &str| vodozemac::base64_decode(s.replace('-', "+").replace('_', "/")).unwrap();
        // The app's library takes nothing else: 65 bytes, uncompressed, without padding.
        assert!(v.public.len() == 87 && un(&v.public)[0] == 4);
        let pass = v.pass(1_800_000_000);
        let (t, k) = pass.strip_prefix("vapid t=").unwrap().split_once(", k=").unwrap();
        let (said, sig) = t.rsplit_once('.').unwrap();
        assert_eq!(k, v.public);
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, un(k)).verify(said.as_bytes(), &un(sig)).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&un(said.split_once('.').unwrap().1)).unwrap();
        assert_eq!((claims["aud"].as_str(), claims["exp"].as_u64()), (Some("https://fcm.googleapis.com"), Some(1_800_000_000)));
    }
}
