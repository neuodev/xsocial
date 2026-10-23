//! An account's email address, as stored and signed in with: trimmed and lower-cased, so
//! "Jane@Example.com " is "jane@example.com". Addresses are never verified (no email is ever
//! sent), so it only has to look like one: one "@" with something on each side, no spaces,
//! at most 254 characters, the longest an address can be. The `users` table's CHECK holds the
//! same rule (migrations/0001_accounts.sql).

/// The longest address, in characters.
const MAX_LENGTH: usize = 254;

/// `text` as an address to store or look up, or `None` if it can't be one:
/// " Jane@Example.com" → "jane@example.com"; "jane", "@example.com", "jane @x.com" → None.
pub fn clean(text: &str) -> Option<String> {
    let email = text.trim().to_lowercase();
    let (name, domain) = email.split_once('@')?;
    let looks_right = !name.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && !email.chars().any(char::is_whitespace)
        && email.chars().count() <= MAX_LENGTH;
    looks_right.then_some(email)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_lower_cases_an_address() {
        assert_eq!(
            clean(" Jane@Example.com\n").as_deref(),
            Some("jane@example.com")
        );
    }

    #[test]
    fn refuses_what_is_not_an_address() {
        for text in [
            "",
            "jane",
            "@example.com",
            "jane@",
            "jane@a@b",
            "jane @example.com",
        ] {
            assert_eq!(clean(text), None, "{text:?}");
        }
    }

    #[test]
    fn refuses_an_address_longer_than_254_characters() {
        let domain = "example.com";
        let fits = format!("{}@{domain}", "a".repeat(MAX_LENGTH - 1 - domain.len()));

        assert!(clean(&fits).is_some());
        assert_eq!(clean(&format!("a{fits}")), None);
    }
}
