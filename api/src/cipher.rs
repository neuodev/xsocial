//! The org's secrets at rest: sealed with AES-256-GCM under the API's own key, `SECRETS_KEY` (a
//! Worker secret, `wrangler secret put SECRETS_KEY`; locally `.dev.vars`), so a copy of the
//! database alone reveals none of them (docs/cloud.md).
//!
//! A sealed secret is one text: base64 of a fresh 12-byte nonce followed by the ciphertext and its
//! 16-byte tag. Each is bound to where it belongs, its org and its name, as associated data: a
//! sealed Apify token copied into another org's row, or under the Publora key's name, fails to
//! open rather than being used there.
//!
//! ```text
//! seal("apify_api_4bWn…", "org-1:apify-token") → "q3J0…" (nonce ‖ ciphertext ‖ tag, base64)
//! open("q3J0…", "org-1:apify-token")           → "apify_api_4bWn…"
//! open("q3J0…", "org-2:apify-token")           → Err(Unopenable)
//! ```

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::random;

/// The bytes of a nonce: 96 bits, the size GCM is made for. Drawn at random for each secret
/// sealed, so a nonce repeats under one key only after billions of seals.
const NONCE_BYTES: usize = 12;

/// Why a secret could not be sealed or opened. Each is the API's fault or its operator's, never
/// the user's: the route answers a 500.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// `SECRETS_KEY` is not set, or not base64 of 32 bytes.
    Key,
    /// No randomness for a nonce.
    Random,
    /// Not a sealed secret, sealed under another key, bound elsewhere, or tampered with.
    Unopenable,
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Error::Key => "SECRETS_KEY is not set, or is not base64 of 32 bytes",
            Error::Random => "no randomness for a secret's nonce",
            Error::Unopenable => "a sealed secret does not open under SECRETS_KEY",
        })
    }
}

/// AES-256-GCM under the API's key.
pub struct Cipher {
    aes: Aes256Gcm,
}

impl Cipher {
    /// The cipher under `key`, base64 of 32 random bytes (`openssl rand -base64 32`); an error
    /// for a key missing or of another size.
    pub fn new(key: Option<&str>) -> Result<Self, Error> {
        let bytes = STANDARD
            .decode(key.ok_or(Error::Key)?.trim())
            .map_err(|_| Error::Key)?;
        let aes = Aes256Gcm::new_from_slice(&bytes).map_err(|_| Error::Key)?;
        Ok(Self { aes })
    }

    /// `secret` sealed, bound to `place` ("org-1:apify-token"), with a fresh nonce.
    pub fn seal(&self, secret: &str, place: &str) -> Result<String, Error> {
        let nonce = random::bytes::<NONCE_BYTES>().map_err(|_| Error::Random)?;
        let sealed = self
            .aes
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: secret.as_bytes(),
                    aad: place.as_bytes(),
                },
            )
            .map_err(|_| Error::Unopenable)?;
        let mut whole = Vec::with_capacity(NONCE_BYTES + sealed.len());
        whole.extend_from_slice(&nonce);
        whole.extend_from_slice(&sealed);
        Ok(STANDARD.encode(whole))
    }

    /// The secret `sealed` holds, if it was sealed under this key and bound to `place`.
    pub fn open(&self, sealed: &str, place: &str) -> Result<String, Error> {
        let whole = STANDARD.decode(sealed).map_err(|_| Error::Unopenable)?;
        if whole.len() < NONCE_BYTES {
            return Err(Error::Unopenable);
        }
        let (nonce, sealed) = whole.split_at(NONCE_BYTES);
        let nonce: [u8; NONCE_BYTES] = nonce.try_into().map_err(|_| Error::Unopenable)?;
        let secret = self
            .aes
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: sealed,
                    aad: place.as_bytes(),
                },
            )
            .map_err(|_| Error::Unopenable)?;
        String::from_utf8(secret).map_err(|_| Error::Unopenable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key for the tests: base64 of 32 bytes.
    const KEY: &str = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";
    const OTHER_KEY: &str = "ZmVkY2JhOTg3NjU0MzIxMGZlZGNiYTk4NzY1NDMyMTA=";

    #[test]
    fn opens_what_it_sealed_where_it_was_bound() {
        let cipher = Cipher::new(Some(KEY)).unwrap();

        let sealed = cipher.seal("apify_api_4bWn", "org-1:apify-token").unwrap();

        assert!(!sealed.contains("apify_api"));
        assert_eq!(
            cipher.open(&sealed, "org-1:apify-token").unwrap(),
            "apify_api_4bWn"
        );
        assert_eq!(
            cipher.open(&sealed, "org-2:apify-token"),
            Err(Error::Unopenable)
        );
        assert_eq!(
            cipher.open(&sealed, "org-1:publora-key"),
            Err(Error::Unopenable)
        );
        let other = Cipher::new(Some(OTHER_KEY)).unwrap();
        assert_eq!(
            other.open(&sealed, "org-1:apify-token"),
            Err(Error::Unopenable)
        );
    }

    #[test]
    fn seals_the_same_secret_differently_each_time() {
        let cipher = Cipher::new(Some(KEY)).unwrap();

        assert_ne!(
            cipher.seal("apify_api_4bWn", "o:apify-token").unwrap(),
            cipher.seal("apify_api_4bWn", "o:apify-token").unwrap()
        );
    }

    #[test]
    fn refuses_what_was_tampered_with() {
        let cipher = Cipher::new(Some(KEY)).unwrap();
        let sealed = cipher.seal("apify_api_4bWn", "o:apify-token").unwrap();
        let mut bytes = STANDARD.decode(&sealed).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;

        for broken in [
            STANDARD.encode(bytes),
            "not base64!".to_string(),
            "AAAA".to_string(),
        ] {
            assert_eq!(
                cipher.open(&broken, "o:apify-token"),
                Err(Error::Unopenable)
            );
        }
    }

    #[test]
    fn needs_a_key_of_32_bytes() {
        assert!(Cipher::new(None).is_err());
        assert!(Cipher::new(Some("c2hvcnQ=")).is_err());
        assert!(Cipher::new(Some("not base64!")).is_err());
        assert!(Cipher::new(Some(&format!(" {KEY}\n"))).is_ok());
    }
}
