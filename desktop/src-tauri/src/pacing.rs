//! When an approved comment is published: the rules are shared with the API (packages/core,
//! `pacing`), where they are explained and tested; the app passes them `Local`. What only the
//! desktop has is the randomness each gap is drawn from.

use uuid::Uuid;

pub use xsocial_core::pacing::{Day, day_of, may_publish, slot};

/// A random number from 0 to 1, from the operating system's randomness (through a random
/// UUID, which the app already depends on, rather than adding a crate for one number).
pub fn random() -> f64 {
    let bits = Uuid::new_v4().as_u64_pair().0;
    bits as f64 / u64::MAX as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_from_zero_to_one() {
        let draws: Vec<f64> = (0..100).map(|_| random()).collect();

        assert!(draws.iter().all(|draw| (0.0..=1.0).contains(draw)));
        assert!(draws.windows(2).any(|pair| pair[0] != pair[1]));
    }
}
