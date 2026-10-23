//! Session tokens and invitation codes: random secrets handed out once and kept only as their
//! SHA-256 (docs/cloud.md, §3). A secret is looked up by its hash. For a token that is safe
//! without a slow hash: 256 random bits can't be guessed from their SHA-256, unlike a password,
//! so a leaked database holds no token that works.
//!
//! An invitation code is only 5 digits, to be read out or typed from a chat, so its hash hides
//! nothing (100,000 hashes are a moment's work). It is safe by other means instead: it works
//! once, for 7 days, only for the email it was made out to, and guesses are throttled per IP
//! (accounts.rs, `code:` throttles).

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use crate::random;

/// A new secret: its text, given out once, and the hash kept in its place.
#[derive(Debug)]
pub struct Secret {
    pub text: String,
    pub hash: String,
}

impl Secret {
    /// `N` random bytes, as URL-safe base64 with no padding: 16 bytes → 22 characters.
    fn of<const N: usize>() -> Result<Self, random::Error> {
        let text = URL_SAFE_NO_PAD.encode(random::bytes::<N>()?);
        let hash = hash(&text);
        Ok(Self { text, hash })
    }
}

/// A session token: 256 random bits, 43 characters, "q3Z…".
pub fn token() -> Result<Secret, random::Error> {
    Secret::of::<32>()
}

/// An invitation code: 5 random digits, "04821", any of the 100,000 as likely as the others.
/// scripts/invite.sh makes account invitations' codes the same way.
pub fn code() -> Result<Secret, random::Error> {
    let text = format!("{:05}", random::below(CODES)?);
    let hash = hash(&text);
    Ok(Secret { text, hash })
}

/// How many codes there are: "00000" to "99999".
const CODES: u32 = 100_000;

/// A secret's SHA-256, as the tables store it: 64 lower-case hex digits. `hash("abc")` →
/// "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".
pub fn hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_url_safe(text: &str) -> bool {
        text.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
    }

    #[test]
    fn hashes_with_sha256_in_hex() {
        assert_eq!(
            hash("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn makes_tokens_of_256_bits_in_url_safe_text() {
        let token = token().unwrap();

        assert_eq!(token.text.len(), 43);
        assert!(is_url_safe(&token.text));
    }

    #[test]
    fn makes_codes_of_5_digits_padded_with_zeros() {
        let codes: Vec<Secret> = (0..100).map(|_| code().unwrap()).collect();

        assert!(codes.iter().all(|code| code.text.len() == 5
            && code.text.chars().all(|digit| digit.is_ascii_digit())
            && code.hash == hash(&code.text)));
        assert!(codes.windows(2).any(|pair| pair[0].text != pair[1].text));
    }

    #[test]
    fn keeps_the_hash_of_the_text_given_out() {
        let token = token().unwrap();

        assert_eq!(token.hash, hash(&token.text));
        assert_ne!(token.text, super::token().unwrap().text);
    }
}
