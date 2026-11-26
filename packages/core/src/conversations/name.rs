//! A channel's name (docs/chat.md, §1): what a member types made into the name stored and shown
//! after a `#`, unique in its org. The window shows it as it is typed, the API stores it.

/// The longest a channel's name is, in characters (not bytes: `#مبيعات` is 7).
pub const MAX_NAME_CHARS: usize = 80;

/// The channel every org is made with and every member joins on joining the org: none may leave
/// or archive it, so everyone is reachable there.
pub const GENERAL: &str = "general";

/// The name a channel gets from what a member typed; `None` when nothing is left of it.
///
/// The rules, in order:
///
/// - every letter is lower-cased; letters and digits are kept, in any script;
/// - anything else (a space, `_`, `#`, `.`, `-`) separates words, which are joined by one `-`;
/// - no `-` starts or ends it;
/// - it is cut to [`MAX_NAME_CHARS`] characters, and loses a `-` left at its end.
///
/// ```
/// use xsocial_core::conversations::name::make_channel_name;
///
/// assert_eq!(make_channel_name("Sales Team").as_deref(), Some("sales-team"));
/// assert_eq!(make_channel_name("#Q4 -- launch_plan!").as_deref(), Some("q4-launch-plan"));
/// assert_eq!(make_channel_name("مبيعات 2026").as_deref(), Some("مبيعات-2026"));
/// assert_eq!(make_channel_name(" #-- ").as_deref(), None);
/// ```
pub fn make_channel_name(typed: &str) -> Option<String> {
    // Each word's characters lower-cased, and one `-` between words, never first.
    let mut words_joined = String::new();
    for character in typed.chars().flat_map(char::to_lowercase) {
        if character.is_alphanumeric() {
            words_joined.push(character);
        } else if !words_joined.is_empty() && !words_joined.ends_with('-') {
            words_joined.push('-');
        }
    }
    // Cut to the longest a name is; a `-` the cut or the text ended on goes.
    let cut_to_limit: String = words_joined.chars().take(MAX_NAME_CHARS).collect();
    let name = cut_to_limit.trim_end_matches('-');
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_name_already_made() {
        assert_eq!(make_channel_name(GENERAL).as_deref(), Some(GENERAL));
        assert_eq!(
            make_channel_name("sales-team").as_deref(),
            Some("sales-team")
        );
    }

    #[test]
    fn joins_words_with_one_dash() {
        assert_eq!(
            make_channel_name("  Sales   Team ").as_deref(),
            Some("sales-team")
        );
        assert_eq!(
            make_channel_name("-sales--team-").as_deref(),
            Some("sales-team")
        );
        assert_eq!(
            make_channel_name("R&D / Product").as_deref(),
            Some("r-d-product")
        );
    }

    #[test]
    fn refuses_a_name_with_no_letter_or_digit() {
        assert_eq!(make_channel_name(""), None);
        assert_eq!(make_channel_name("#"), None);
        assert_eq!(make_channel_name("!!! ---"), None);
    }

    #[test]
    fn cuts_a_long_name_at_its_limit_in_characters() {
        let long = "é".repeat(MAX_NAME_CHARS + 5);
        let cut = make_channel_name(&long).unwrap();
        assert_eq!(cut.chars().count(), MAX_NAME_CHARS);

        // Cut just after a word: the `-` that would end it goes.
        let ending_on_a_dash = format!("{} b", "a".repeat(MAX_NAME_CHARS - 1));
        assert_eq!(
            make_channel_name(&ending_on_a_dash),
            Some("a".repeat(MAX_NAME_CHARS - 1))
        );
    }
}
