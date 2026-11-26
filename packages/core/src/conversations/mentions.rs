//! The mentions in a message's text (docs/chat.md, §3): whom it notifies, and what its
//! "Mentions" list and badges count.
//!
//! A member is mentioned by the marker the app's composer writes for every reference (packages/
//! ui/src/agent/reference.ts): an `@`, their name in brackets, and `member:` and their id in
//! parentheses, so two members of one name are told apart. The whole conversation is mentioned
//! by the plain words `@channel` (every member) and `@here` (those online):
//!
//! ```text
//!   "@[Galal Ahmed](member:6f1c…) can you take this? @here" → members [6f1c…], here
//! ```
//!
//! What is written as code (between backticks) mentions no one: `` `@here` `` only shows it.

use crate::ids::UserId;

/// What a reference to a member is marked as, between its marker's parentheses: `member:<id>`.
const MEMBER_KIND: &str = "member";

/// The word mentioning every member of the conversation.
const CHANNEL_WORD: &str = "channel";

/// The word mentioning the conversation's members online.
const HERE_WORD: &str = "here";

/// Whom a text mentions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mentions {
    /// The ids of the members mentioned by name, each once, in the order first mentioned.
    pub members: Vec<UserId>,
    /// Whether it says `@channel`: every member of the conversation.
    pub channel: bool,
    /// Whether it says `@here`: the conversation's members online.
    pub here: bool,
}

/// Finds whom `text` (a message's Markdown) mentions.
///
/// The rules:
///
/// - a member is mentioned by a marker `@[<name>](member:<id>)`, the name's `]` and `\` escaped
///   by a `\`; markers of another kind (`@[Idea](idea:i1)`) mention no one;
/// - `@channel` and `@here` are whole words, in any case, not part of an address
///   (`team@here.com`, `@here.com`) or a longer word (`@channels`);
/// - nothing between backticks counts, as Markdown shows it as code.
///
/// ```
/// use xsocial_core::conversations::mentions::find_mentions;
///
/// let mentions =
///     find_mentions("@[Jane Doe](member:u1) and @[Omar](member:u2), see `@here` @channel");
/// let member_ids: Vec<&str> = mentions.members.iter().map(|member| member.as_str()).collect();
/// assert_eq!(member_ids, ["u1", "u2"]);
/// assert!(mentions.channel);
/// assert!(!mentions.here);
/// ```
pub fn find_mentions(text: &str) -> Mentions {
    let mut mentions = Mentions::default();
    for prose in split_prose_from_code(text) {
        for (at_sign, _) in prose.match_indices('@') {
            add_mention_at(prose, at_sign, &mut mentions);
        }
    }
    mentions
}

/// Adds to `mentions` whom the `@` at byte `at_sign` of `prose` mentions, if anyone.
fn add_mention_at(prose: &str, at_sign: usize, mentions: &mut Mentions) {
    // An `@` right after a letter or digit is an address's (jane@acme.com), never a mention.
    let is_in_address = prose[..at_sign]
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric);
    if is_in_address {
        return;
    }
    let text_after_at_sign = &prose[at_sign + 1..];
    if let Some((kind, id)) = parse_reference_marker(text_after_at_sign) {
        // A marker of a member, met for the first time, adds them; any other adds no one.
        let member = UserId::parse(id).filter(|_| kind == MEMBER_KIND);
        if let Some(member) = member
            && !mentions.members.contains(&member)
        {
            mentions.members.push(member);
        }
        return;
    }
    let word = read_leading_word(text_after_at_sign);
    if word.eq_ignore_ascii_case(CHANNEL_WORD) {
        mentions.channel = true;
    } else if word.eq_ignore_ascii_case(HERE_WORD) {
        mentions.here = true;
    }
}

/// The kind and id of the reference marker `text` starts with, the `@` before it already read;
/// `None` when it starts with none.
///
///   "[Jane \] Doe](member:u1) hi" → ("member", "u1")
///   "[Jane](member:)"             → None: no id
///   "[Jane] (member:u1)"          → None: a space before the parenthesis
fn parse_reference_marker(text: &str) -> Option<(&str, &str)> {
    let from_title = text.strip_prefix('[')?;
    // The title runs to the first `]` not escaped by a `\`.
    let mut is_escaped = false;
    let mut title_end = None;
    for (index, character) in from_title.char_indices() {
        if is_escaped {
            is_escaped = false;
        } else if character == '\\' {
            is_escaped = true;
        } else if character == ']' {
            title_end = Some(index);
            break;
        }
    }
    let from_reference = from_title[title_end? + 1..].strip_prefix('(')?;
    let reference = &from_reference[..from_reference.find(')')?];
    let (kind, id) = reference.split_once(':')?;
    // A kind is lower-case letters and `-`, starting with a letter; an id has no spaces.
    let is_kind_valid = kind.starts_with(|first: char| first.is_ascii_lowercase())
        && kind
            .chars()
            .all(|letter| letter.is_ascii_lowercase() || letter == '-');
    let is_id_valid = !id.is_empty() && !id.contains(char::is_whitespace);
    (is_kind_valid && is_id_valid).then_some((kind, id))
}

/// The word `text` starts with: its letters, digits, `_` and `-`, and each `.` followed by a
/// letter or digit, as an address's dots are; a `.` ending a sentence is not part of it.
///
///   "here, please" → "here"; "here." → "here"; "here.com" → "here.com"; "channels" → "channels"
fn read_leading_word(text: &str) -> &str {
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        let is_word_character = character.is_alphanumeric() || character == '_' || character == '-';
        let is_dot_within_word = character == '.'
            && characters
                .peek()
                .is_some_and(|(_, next_character)| next_character.is_alphanumeric());
        if !is_word_character && !is_dot_within_word {
            return &text[..index];
        }
    }
    text
}

/// The parts of `text` outside code, in order: what is between backticks taken out, as Markdown
/// does. A run of backticks opens code that the next run of as many closes; one never closed is
/// plain text.
///
///   "say `@here` to @channel"  → ["say ", " to @channel"]
///   "``a ` b`` c"              → ["", " c"]
///   "a ` b"                    → ["a ` b"]
fn split_prose_from_code(text: &str) -> Vec<&str> {
    let mut prose_parts = Vec::new();
    let mut prose_start = 0;
    let mut search_from = 0;
    while let Some(offset) = text[search_from..].find('`') {
        let opening_start = search_from + offset;
        let opening_length = count_leading_backticks(&text[opening_start..]);
        let code_start = opening_start + opening_length;
        match find_closing_backticks(&text[code_start..], opening_length) {
            Some(code_length) => {
                prose_parts.push(&text[prose_start..opening_start]);
                search_from = code_start + code_length + opening_length;
                prose_start = search_from;
            }
            None => search_from = code_start,
        }
    }
    prose_parts.push(&text[prose_start..]);
    prose_parts
}

/// How many backticks `text` starts with (each is one byte).
fn count_leading_backticks(text: &str) -> usize {
    text.len() - text.trim_start_matches('`').len()
}

/// Where in `code` the first run of exactly `length` backticks starts, closing it: the code's
/// length before it; `None` when none comes.
///
///   ("a`` b` c", 1) → Some(5): the run of two is not the closing one
fn find_closing_backticks(code: &str, length: usize) -> Option<usize> {
    let mut search_from = 0;
    while let Some(offset) = code[search_from..].find('`') {
        let run_start = search_from + offset;
        let run_length = count_leading_backticks(&code[run_start..]);
        if run_length == length {
            return Some(run_start);
        }
        search_from = run_start + run_length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ids of the members `mentions` names, as text, for a test to compare.
    fn read_member_ids(mentions: &Mentions) -> Vec<&str> {
        mentions.members.iter().map(UserId::as_str).collect()
    }

    #[test]
    fn finds_members_by_their_markers_once_each() {
        let mentions = find_mentions("@[A](member:u1) @[B](member:u2) @[A again](member:u1)");
        assert_eq!(read_member_ids(&mentions), ["u1", "u2"]);
        assert!(!mentions.channel && !mentions.here);
    }

    #[test]
    fn reads_an_escaped_name() {
        let mentions = find_mentions(r"@[Jane \] \\ Doe](member:u1)");
        assert_eq!(read_member_ids(&mentions), ["u1"]);
    }

    #[test]
    fn finds_no_member_in_another_reference_or_a_broken_marker() {
        let find_members_mentioned = |text: &str| find_mentions(text).members;
        assert!(find_members_mentioned("@[Idea](idea:i1)").is_empty());
        assert!(find_members_mentioned("@[Jane](member:)").is_empty());
        assert!(find_members_mentioned("@[Jane] (member:u1)").is_empty());
        assert!(find_members_mentioned("@[Jane](member:u 1)").is_empty());
        assert!(find_members_mentioned("@[Jane(member:u1)").is_empty());
        assert!(find_members_mentioned("mail@[Jane](member:u1)").is_empty());
    }

    #[test]
    fn finds_channel_and_here_as_whole_words() {
        let mentions = find_mentions("@Channel, then @here.");
        assert!(mentions.channel && mentions.here);

        let no_mentions = find_mentions("@channels team@here.com @here.com @hereby @");
        assert_eq!(no_mentions, Mentions::default());
    }

    #[test]
    fn skips_what_is_written_as_code() {
        assert_eq!(find_mentions("`@here`"), Mentions::default());
        assert!(
            find_mentions("```\n@[A](member:u1)\n```")
                .members
                .is_empty()
        );
        assert!(!find_mentions("``a ` @channel``").channel);
        // A backtick never closed is plain text.
        assert!(find_mentions("a ` @here").here);
    }

    #[test]
    fn splits_prose_from_code() {
        assert_eq!(
            split_prose_from_code("say `@here` to @channel"),
            ["say ", " to @channel"]
        );
        assert_eq!(split_prose_from_code("``a ` b`` c"), ["", " c"]);
        assert_eq!(split_prose_from_code("a ` b"), ["a ` b"]);
        assert_eq!(split_prose_from_code(""), [""]);
    }

    #[test]
    fn finds_the_backticks_closing_code_by_their_count() {
        assert_eq!(find_closing_backticks("a`` b` c", 1), Some(5));
        assert_eq!(find_closing_backticks("a`` b` c", 2), Some(1));
        assert_eq!(find_closing_backticks("a b", 1), None);
    }
}
