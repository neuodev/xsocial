//! The one source of randomness in the API: every salt, session token, invitation code and id is
//! drawn here. In the Worker it is the runtime's `crypto.getRandomValues`, a cryptographically
//! secure generator; in native tests, the operating system's.
//!
//! A runtime with no secure randomness to give is an error, never a fallback: without it, no
//! secret this API makes would be safe. A Worker always has it.

use uuid::Builder;

pub use getrandom::Error;

/// `N` random bytes: `bytes::<32>()` → 32 bytes no one can predict.
pub fn bytes<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}

/// A new random id, as the tables store it: a version 4 UUID, lower-case with dashes,
/// "0d6b0e8e-6b5a-4f6e-9a54-3c1f2d7e8b90".
pub fn id() -> Result<String, Error> {
    Ok(Builder::from_random_bytes(bytes()?).into_uuid().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn draws_different_bytes_each_time() {
        assert_ne!(bytes::<32>().unwrap(), bytes::<32>().unwrap());
    }

    #[test]
    fn makes_version_4_ids_in_their_text_form() {
        let id = id().unwrap();

        assert_eq!(id.len(), 36);
        assert_eq!(id, id.to_lowercase());
        assert_eq!(Uuid::parse_str(&id).unwrap().get_version_num(), 4);
    }
}
