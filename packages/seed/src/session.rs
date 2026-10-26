//! The dev app's session with a seeded local API: one token, the same in every worktree, kept in
//! the dev app's `session.json` and, as its SHA-256, in each seeded database's `sessions` (as
//! the API keeps a token: api/src/secrets.rs). A worktree seeded, the app opens signed in there;
//! seeded worktrees one after another, it stays signed in moving between them.
//!
//! A token that works only on a local API seeded from this repository, so it is no secret.

use sha2::{Digest, Sha256};

use crate::sql::quoted;

/// The dev session's token: 43 URL-safe characters, as the API's are.
pub const TOKEN: &str = "xsocial-dev-seed-session-token-000000000000";

/// What the session calls the device, in the member's list of sessions.
const DEVICE: &str = "Seeded dev app";

/// How long the session lasts from the seed: a year, longer than any worktree.
const LASTS: i64 = 365 * 24 * 60 * 60 * 1000;

/// The token's SHA-256, as 64 lower-case hex digits, as `sessions.token_hash` keeps it.
pub fn token_hash() -> String {
    Sha256::digest(TOKEN.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The statement giving the user `user` the dev session from `now`, for a year.
///
/// ```sql
/// INSERT INTO sessions (id, user_id, token_hash, device, created_at, used_at, expires_at)
/// VALUES ('seed-session', 'u1', '6f1c…', 'Seeded dev app', 1793…, 1793…, 1824…);
/// ```
pub fn insert(user: &str, now: i64) -> String {
    format!(
        "INSERT INTO sessions (id, user_id, token_hash, device, created_at, used_at, expires_at) \
         VALUES ('seed-session', {}, '{}', {}, {now}, {now}, {});",
        quoted(user),
        token_hash(),
        quoted(DEVICE),
        now + LASTS
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_token_as_the_api_does_kept_as_its_hash() {
        assert_eq!(TOKEN.len(), 43);
        let hash = token_hash();
        assert_eq!(hash.len(), 64);
        assert!(
            hash.chars()
                .all(|digit| digit.is_ascii_hexdigit() && !digit.is_ascii_uppercase())
        );
    }

    #[test]
    fn gives_the_user_the_session_for_a_year() {
        let statement = insert("u1", 1_000);

        assert!(statement.contains("'u1'"), "{statement}");
        assert!(statement.contains(&token_hash()), "{statement}");
        assert!(
            statement.contains(&format!("1000, 1000, {}", 1_000 + LASTS)),
            "{statement}"
        );
    }
}
