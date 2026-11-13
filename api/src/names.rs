//! What a user is called (migrations/0050_names.sql): what a name may be, and the one an
//! account starts with, its email's local part, until its user changes it in the app's Account.
//!
//! ```text
//! check("  Jane Doe ")         → Ok("Jane Doe")
//! check("   ")                 → Err(Problem::Blank)
//! from_email("jane@acme.com")  → "jane"
//! ```

/// The most characters a name may have, as the `users.name` CHECK allows.
pub const MAX_LENGTH: usize = 100;

/// Why a name can't be used.
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    Blank,
    TooLong,
}

impl Problem {
    /// What to tell the user.
    pub fn message(&self) -> String {
        match self {
            Problem::Blank => "Your name can't be blank.".to_string(),
            Problem::TooLong => format!("A name can have at most {MAX_LENGTH} characters."),
        }
    }
}

/// `text` trimmed, as a name: 1 to [`MAX_LENGTH`] characters, counted as the CHECK counts them
/// (characters, not bytes: "Zoë" is 3).
pub fn check(text: &str) -> Result<String, Problem> {
    let name = text.trim();
    let length = name.chars().count();
    if length == 0 {
        return Err(Problem::Blank);
    }
    if length > MAX_LENGTH {
        return Err(Problem::TooLong);
    }
    Ok(name.to_string())
}

/// The name an account with `email` (stored trimmed and lower-cased) starts with: what comes
/// before its first @, up to [`MAX_LENGTH`] characters, trimmed; the whole email (as far) when
/// nothing does. The migration names the accounts made before it the same way.
///
/// ```text
/// "jane@acme.com"     → "jane"
/// "omar.k@acme.io"    → "omar.k"
/// "@odd@example.com"  → "@odd@example.com"
/// ```
pub fn from_email(email: &str) -> String {
    // What comes before the first @, or the whole email when it starts with one (or has none).
    let local = match email.split_once('@') {
        Some((local, _)) if !local.is_empty() => local,
        _ => email,
    };

    // Up to 100 characters, then trimmed, as `substr` then `trim` do in the migration:
    // 120 l's before the @ → the first 100.
    let cut: String = local.chars().take(MAX_LENGTH).collect();
    cut.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_name_trimmed() {
        assert_eq!(check("  Jane Doe "), Ok("Jane Doe".to_string()));
    }

    #[test]
    fn refuses_a_blank_name() {
        assert_eq!(check(""), Err(Problem::Blank));
        assert_eq!(check(" \t "), Err(Problem::Blank));
    }

    #[test]
    fn counts_characters_not_bytes() {
        assert_eq!(check(&"ë".repeat(100)), Ok("ë".repeat(100)));
        assert_eq!(check(&"ë".repeat(101)), Err(Problem::TooLong));
    }

    #[test]
    fn starts_with_the_emails_local_part() {
        assert_eq!(from_email("jane@acme.com"), "jane");
        assert_eq!(from_email("omar.k@acme.io"), "omar.k");
    }

    #[test]
    fn starts_with_the_whole_email_when_nothing_comes_before_its_first_at() {
        assert_eq!(from_email("@odd@example.com"), "@odd@example.com");
    }

    #[test]
    fn starts_with_at_most_100_characters_trimmed() {
        let long = format!("{}@x.co", "l".repeat(120));
        assert_eq!(from_email(&long), "l".repeat(100));
        assert_eq!(from_email("jane @acme.com"), "jane");
    }
}
