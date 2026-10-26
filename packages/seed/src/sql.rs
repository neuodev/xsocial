//! Values written into SQL text, for the queries wrangler runs: the seed's own SQL, never what a
//! user typed, but quoted all the same, as a lead's name or a post holds quotes.

/// `text` as an SQL string literal, its single quotes doubled: `Jane's` → `'Jane''s'`.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Whether `id` is an id as the API makes them, a UUID's letters, digits and hyphens, so it can
/// stand in a query as it is: "c5fb9015-ba30-463a-8558-133b3a9bdab2" → true; "x' OR 1" → false.
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|character| character.is_ascii_hexdigit() || character == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_a_text_doubling_its_quotes() {
        assert_eq!(quoted("Xhire"), "'Xhire'");
        assert_eq!(quoted("Jane's 'post'"), "'Jane''s ''post'''");
    }

    #[test]
    fn takes_only_an_ids_characters() {
        assert!(is_id("c5fb9015-ba30-463a-8558-133b3a9bdab2"));
        assert!(!is_id(""));
        assert!(!is_id("x' OR 1"));
    }
}
