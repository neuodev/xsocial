//! Passwords: what one may be, and how it is kept (docs/cloud.md, §3). Only the Argon2id hash is
//! stored, never the password, each with its own random salt. The PHC string stored records the
//! salt and parameters with the hash:
//!
//! ```text
//! $argon2id$v=19$m=4096,t=1,p=1$<salt, base64>$<hash, base64>
//! ```
//!
//! so a hash made with other parameters still verifies, and is made again with the current ones
//! at its owner's next sign-in ([`is_current`]).
//!
//! The parameters ([`PARAMS`]) are cheaper than OWASP's (19 MiB, 2 passes), on purpose: the API
//! is for our own team, its accounts are invite-only and its sign-ins throttled (throttle.rs),
//! and it runs on the Workers free plan, which gives a request 10 ms of CPU. OWASP's took about
//! 18 ms a sign-in in this Worker (local workerd, on an M-series Mac); these take about a
//! tenth of that, still memory-hard, which is what makes each guess at a leaked hash costly on
//! a GPU, unlike PBKDF2 at the same cost.

use argon2::password_hash::{Error, PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};

/// 4 MiB of memory, 1 pass, 1 lane. Checked when the API is built: invalid parameters don't
/// compile.
const PARAMS: Params = match Params::new(4096, 1, 1, None) {
    Ok(params) => params,
    Err(_) => panic!("invalid Argon2 parameters"),
};

/// The fewest characters a password may have.
pub const MIN_LENGTH: usize = 12;

/// The most: a cap, so hashing a request's password costs a known amount.
pub const MAX_LENGTH: usize = 128;

/// What the hashes made now start with: the algorithm and the parameters, before the salt.
const CURRENT: &str = "$argon2id$v=19$m=4096,t=1,p=1$";

/// The hash a sign-in with an unknown email is checked against, so it costs the same time as a
/// wrong password for a known one, and the answer's timing doesn't tell which emails have
/// accounts. A real Argon2id hash with the current parameters, of 32 random bytes nobody kept:
/// no password matches it.
pub const DUMMY: &str = "$argon2id$v=19$m=4096,t=1,p=1$Vey7PgWUipHWsJ7EP16jtg$PkWXMBgPD7UVsjWRO5aM3llCIdI/DHwuTwLggMu1JfQ";

/// Why a password can't be used.
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    TooShort,
    TooLong,
}

impl Problem {
    /// What to tell the user.
    pub fn message(&self) -> String {
        match self {
            Problem::TooShort => format!("A password needs at least {MIN_LENGTH} characters."),
            Problem::TooLong => format!("A password can have at most {MAX_LENGTH} characters."),
        }
    }
}

/// Whether `password` may be used, by its length in characters (not bytes, so "é" counts once):
/// "correct horse" (13) → Ok; "hunter2" (7) → TooShort.
pub fn check(password: &str) -> Result<(), Problem> {
    let length = password.chars().count();
    if length < MIN_LENGTH {
        return Err(Problem::TooShort);
    }
    if length > MAX_LENGTH {
        return Err(Problem::TooLong);
    }
    Ok(())
}

/// The PHC string to store for `password`, hashed with `salt` (16 random bytes from
/// `random::bytes`, drawn by the caller).
pub fn hash(password: &str, salt: &[u8; 16]) -> Result<String, Error> {
    let hash = argon2().hash_password_with_salt(password.as_bytes(), salt)?;
    Ok(hash.to_string())
}

/// Whether `password` is the one `stored` was made from, with the parameters `stored` records.
/// A stored value that isn't a valid hash matches nothing.
pub fn verify(password: &str, stored: &str) -> bool {
    argon2()
        .verify_password(password.as_bytes(), stored)
        .is_ok()
}

/// Argon2id, version 19 (0x13, the current one), with [`PARAMS`].
fn argon2() -> Argon2<'static> {
    Argon2::new(Algorithm::Argon2id, Version::V0x13, PARAMS)
}

/// Whether `stored` was made with the current parameters; if not, it is hashed again at the
/// next successful sign-in.
pub fn is_current(stored: &str) -> bool {
    stored.starts_with(CURRENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SALT: [u8; 16] = *b"0123456789abcdef";

    #[test]
    fn needs_12_to_128_characters() {
        assert_eq!(check("hunter2"), Err(Problem::TooShort));
        assert_eq!(check(&"a".repeat(11)), Err(Problem::TooShort));
        assert_eq!(check(&"a".repeat(12)), Ok(()));
        assert_eq!(check(&"a".repeat(128)), Ok(()));
        assert_eq!(check(&"a".repeat(129)), Err(Problem::TooLong));
        // Characters, not bytes: twelve "é" are 24 bytes, and enough.
        assert_eq!(check(&"é".repeat(12)), Ok(()));
    }

    #[test]
    fn hashes_with_argon2id_at_4_mib_and_one_pass() {
        let stored = hash("correct horse battery", &SALT).unwrap();

        assert!(stored.starts_with("$argon2id$v=19$m=4096,t=1,p=1$"));
        assert!(is_current(&stored));
        assert!(!stored.contains("correct horse"));
    }

    #[test]
    fn verifies_only_the_password_hashed() {
        let stored = hash("correct horse battery", &SALT).unwrap();

        assert!(verify("correct horse battery", &stored));
        assert!(!verify("correct horse battery ", &stored));
        assert!(!verify("Correct horse battery", &stored));
        assert!(!verify("correct horse battery", "not a hash"));
    }

    #[test]
    fn salts_each_hash() {
        let other_salt = *b"fedcba9876543210";

        assert_ne!(
            hash("correct horse battery", &SALT).unwrap(),
            hash("correct horse battery", &other_salt).unwrap()
        );
    }

    #[test]
    fn checks_unknown_emails_against_a_real_current_hash() {
        assert!(is_current(DUMMY));
        assert!(!verify("", DUMMY));
        assert!(!verify("correct horse battery", DUMMY));
    }

    #[test]
    fn verifies_a_hash_made_with_other_parameters_and_hashes_it_again() {
        // OWASP's parameters, as `argon2` makes by default.
        let stored = Argon2::default()
            .hash_password_with_salt(b"correct horse battery", &SALT)
            .unwrap()
            .to_string();

        assert!(stored.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify("correct horse battery", &stored));
        assert!(!is_current(&stored));
    }
}
