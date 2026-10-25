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

/// A random whole number from 0 to `bound - 1`, each as likely as the others: `below(100_000)` →
/// 4821. A draw of 32 bits is taken modulo `bound` only when it falls under the largest multiple
/// of `bound` 32 bits hold; otherwise it is drawn again (rarely: for 100,000, 0.0016% of the
/// time), since the draws above it would make the smallest numbers likelier than the rest.
pub fn below(bound: u32) -> Result<u32, Error> {
    let fair = u32::MAX - u32::MAX % bound;
    loop {
        let draw = u32::from_le_bytes(bytes()?);
        if draw < fair {
            return Ok(draw % bound);
        }
    }
}

/// A random number from 0 to 1, both included: how long a gap the pacing draws
/// (`xsocial_core::pacing::Gaps::draw`), 0 the shortest and 1 the longest.
pub fn fraction() -> Result<f64, Error> {
    Ok(u64::from_le_bytes(bytes()?) as f64 / u64::MAX as f64)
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

    #[test]
    fn draws_whole_numbers_below_the_bound() {
        let draws: Vec<u32> = (0..1000).map(|_| below(10).unwrap()).collect();

        assert!(draws.iter().all(|draw| *draw < 10));
        assert!((0..10).all(|number| draws.contains(&number)));
    }

    #[test]
    fn draws_fractions_from_zero_to_one() {
        let draws: Vec<f64> = (0..100).map(|_| fraction().unwrap()).collect();

        assert!(draws.iter().all(|draw| (0.0..=1.0).contains(draw)));
        assert!(draws.windows(2).any(|pair| pair[0] != pair[1]));
    }
}
