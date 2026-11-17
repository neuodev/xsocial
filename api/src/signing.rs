//! HMAC-SHA256 signatures, written as hex: how the API checks what Publora sends it (events.rs)
//! and signs the links it hands out to an asset's file (assets.rs), so neither can be forged
//! without the secret.
//!
//! ```text
//! sign("Jefe", "what do ya want for nothing?")                → Some("5bdcc146…64ec3843")
//! signed("Jefe", "what do ya want for nothing?", "5bdcc146…") → true
//! ```

use hmac::{Hmac, Mac};
use sha2::Sha256;

/// The HMAC-SHA256 of `body` under `secret`, as lower-case hex: 64 characters.
pub fn sign(secret: &str, body: &[u8]) -> Option<String> {
    let bytes = mac_of(secret, body)?.finalize().into_bytes();
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Whether `signature` (hex) is the HMAC-SHA256 of `body` under `secret`, compared in constant
/// time, so a forger learns nothing from how long a wrong one takes to refuse. One that isn't
/// hex is no signature.
///
/// | secret | body                           | signature                            | signed |
/// | ------ | ------------------------------ | ------------------------------------ | ------ |
/// | "Jefe" | "what do ya want for nothing?" | "5bdcc146…64ec3843" (RFC 4231, 2)    | yes    |
/// | "Jefe" | "what do ya want for nothing!" | the same                             | no     |
/// | "Jefe" | the first                      | "not hex"                            | no     |
pub fn signed(secret: &str, body: &[u8], signature: &str) -> bool {
    let Some(given) = bytes_of(signature.trim()) else {
        return false;
    };
    mac_of(secret, body).is_some_and(|mac| mac.verify_slice(&given).is_ok())
}

/// The HMAC of `body` under `secret`, not yet finished. An HMAC takes a key of any length, so
/// this is never `None` in practice; the crate's signature allows it.
fn mac_of(secret: &str, body: &[u8]) -> Option<Hmac<Sha256>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(body);
    Some(mac)
}

/// Hex as bytes: "5bdc" → [0x5b, 0xdc]; `None` for an odd length or a character that isn't hex.
fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) || !hex.is_ascii() {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 4231's second test case: a short key, and a body under one block.
    const KEY: &str = "Jefe";
    const BODY: &[u8] = b"what do ya want for nothing?";
    const MAC: &str = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";

    #[test]
    fn signs_as_rfc_4231_says() {
        assert_eq!(sign(KEY, BODY).as_deref(), Some(MAC));
    }

    #[test]
    fn checks_a_signature_in_constant_time() {
        assert!(signed(KEY, BODY, MAC));
        assert!(signed(KEY, BODY, &format!(" {MAC}\n")));
        assert!(!signed(KEY, b"what do ya want for nothing!", MAC));
        assert!(!signed("Jeff", BODY, MAC));
        assert!(!signed(KEY, BODY, "not hex"));
        assert!(!signed(KEY, BODY, &MAC[..62]));
        assert!(!signed(KEY, BODY, ""));
    }

    #[test]
    fn reads_hex() {
        assert_eq!(bytes_of("5bdc"), Some(vec![0x5b, 0xdc]));
        assert_eq!(bytes_of("5bd"), None);
        assert_eq!(bytes_of("zz"), None);
        assert_eq!(bytes_of("é1"), None);
    }
}
