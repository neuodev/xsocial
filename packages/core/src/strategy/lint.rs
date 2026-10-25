//! What a text misses of its brief that a program can tell (docs/strategy.md, §8): the words it
//! avoids and those it prefers, its length, hashtags, emoji, links and mentions. The same in the
//! API, on the desktop and in the composer as one types; what needs judgement (the traits, the
//! tone) is the writer's own self-check instead.
//!
//! Checked against Ledgerly's brief for one of its posts, "Ledgerly is a game-changer 🚀
//! #payroll #hr #egypt #startups" gives:
//!
//! - `avoided-word`: "game-changer" is avoided, at characters 14 to 26;
//! - `too-many-hashtags`: at most 3 hashtags, this has 4, at "#startups";
//!
//! its one emoji passing under `sparing`. Places are counted in characters as the user sees them
//! (Unicode scalar values: an emoji is one), from 0, the end past the last.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::brief::Brief;
use super::style::{Emoji, Links, SPARING, Style};
use crate::text_enum;

/// What a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    AvoidedWord,
    PreferredTerm,
    TooLong,
    TooManyHashtags,
    Emoji,
    Link,
    Mention,
}

text_enum!(Kind {
    AvoidedWord => "avoided-word",
    PreferredTerm => "preferred-term",
    TooLong => "too-long",
    TooManyHashtags => "too-many-hashtags",
    Emoji => "emoji",
    Link => "link",
    Mention => "mention",
});

/// Where a finding is in the text, in characters: `from` the first, `to` past the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Span {
    pub from: usize,
    pub to: usize,
}

/// Something a text misses of its brief, in words for the user, and where, when it is in one
/// place. In JSON:
/// `{ "kind": "avoided-word", "says": "\"game-changer\" is avoided", "span": { "from": 14, "to": 26 } }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Finding {
    pub kind: Kind,
    pub says: String,
    pub span: Option<Span>,
}

/// Everything `text` misses of `brief`, kind by kind in [`Kind`]'s order, each in the order it
/// comes in the text; none when it follows all of it.
pub fn lint(text: &str, brief: &Brief) -> Vec<Finding> {
    let chars: Vec<char> = text.chars().collect();
    let style = &brief.style;

    // The length its task takes: a post's, or a comment's (a reply's too).
    let (most, what) = if brief.task.is_post() {
        (style.length.post, "a post")
    } else {
        (style.length.comment, "a comment")
    };

    // Every kind's findings, in order: the words' (any number), then one at most of each other.
    avoided(&chars, style)
        .into_iter()
        .chain(preferred(&chars, style))
        .chain(too_long(chars.len(), most, what))
        .chain(hashtags(&chars, style.hashtags))
        .chain(emoji(&chars, style.emoji))
        .chain(links(&chars, style.links))
        .chain(mentions(&chars, style.mentions))
        .collect()
}

// Each kind's check.

/// Each place a word or phrase the style avoids is written: in "Ledgerly is a game-changer",
/// "game-changer" at 14 to 26.
fn avoided(chars: &[char], style: &Style) -> Vec<Finding> {
    style
        .avoid
        .iter()
        .flat_map(|word| {
            find(chars, word).into_iter().map(move |span| Finding {
                kind: Kind::AvoidedWord,
                says: format!("\"{}\" is avoided", slice(chars, span)),
                span: Some(span),
            })
        })
        .collect()
}

/// Each place a term the style replaces is written: with "customers" instead of "users", "Our
/// users love it" has "users" at 4 to 9, saying `say "customers", not "users"`.
fn preferred(chars: &[char], style: &Style) -> Vec<Finding> {
    style
        .prefer
        .iter()
        .flat_map(|preference| {
            preference.instead_of.iter().flat_map(move |replaced| {
                find(chars, replaced).into_iter().map(move |span| Finding {
                    kind: Kind::PreferredTerm,
                    says: format!(
                        "say \"{}\", not \"{}\"",
                        preference.term,
                        slice(chars, span)
                    ),
                    span: Some(span),
                })
            })
        })
        .collect()
}

/// A text past its task's length: 412 characters where a comment takes 400 → `a comment is at
/// most 400 characters; this is 412`.
fn too_long(length: usize, most: Option<u32>, what: &str) -> Option<Finding> {
    let most = usize::try_from(most?).ok()?;
    (length > most).then(|| Finding {
        kind: Kind::TooLong,
        says: format!("{what} is at most {most} characters; this is {length}"),
        span: None,
    })
}

/// More hashtags than the style allows, at the first past the limit: 4 where 3 are allowed → at
/// the fourth, saying `at most 3 hashtags; this has 4`; 1 in a comment, which takes none → `no
/// hashtags here`.
fn hashtags(chars: &[char], most: Option<u8>) -> Option<Finding> {
    let most = usize::from(most?);
    let found = tokens(chars, '#', is_word);
    let past = *found.get(most)?;
    let says = if most == 0 {
        "no hashtags here".to_string()
    } else {
        format!("at most {most} hashtags; this has {}", found.len())
    };
    Some(Finding {
        kind: Kind::TooManyHashtags,
        says,
        span: Some(past),
    })
}

/// More emoji than the style allows, at the first past the limit: any under `never`, a third
/// under `sparing`. `mirror` is not checked, as what is answered is not seen here; `free` needs
/// no check.
fn emoji(chars: &[char], allowed: Option<Emoji>) -> Option<Finding> {
    let most = match allowed? {
        Emoji::Never => 0,
        Emoji::Sparing => SPARING,
        Emoji::Mirror | Emoji::Free => return None,
    };
    let found = emojis(chars);
    let past = *found.get(most)?;
    let says = if most == 0 {
        "no emoji here".to_string()
    } else {
        format!("at most {most} emoji; this has {}", found.len())
    };
    Some(Finding {
        kind: Kind::Emoji,
        says,
        span: Some(past),
    })
}

/// A link where the style puts none, at the first: under `never`, any; under `first-comment`,
/// any in the post itself.
fn links(chars: &[char], allowed: Option<Links>) -> Option<Finding> {
    let says = match allowed? {
        Links::Never => "no links here",
        Links::FirstComment => "the link goes in the first comment",
        Links::InPost => return None,
    };
    let first = *link_spans(chars).first()?;
    Some(Finding {
        kind: Kind::Link,
        says: says.to_string(),
        span: Some(first),
    })
}

/// An @-mention where the style allows none, at the first: "Thanks @Jane" → at "@Jane".
fn mentions(chars: &[char], allowed: Option<bool>) -> Option<Finding> {
    if allowed? {
        return None;
    }
    let first = *tokens(chars, '@', is_word).first()?;
    Some(Finding {
        kind: Kind::Mention,
        says: format!("no @-mentions here; this has \"{}\"", slice(chars, first)),
        span: Some(first),
    })
}

// Finding words, tokens, emoji and links in a text.

/// Each place `word` is written in `chars` as a whole word, whatever its case and, in Arabic,
/// its alef's form, tatweel and diacritics: "game-changer" in "A Game-Changer!" at 2 to 14, not
/// in "game-changers"; "تحوّل" in "هذا تحول" at 4 to 8.
fn find(chars: &[char], word: &str) -> Vec<Span> {
    let text = fold(chars.iter().copied());
    let word = fold(word.chars()).chars;
    let n = word.len();
    if n == 0 || n > text.chars.len() {
        return Vec::new();
    }
    (0..=text.chars.len() - n)
        .filter(|at| text.chars[*at..at + n] == word[..])
        // A whole word: no letter or digit just before it or just after it.
        .filter(|at| *at == 0 || !is_word(text.chars[at - 1]))
        .filter(|at| text.chars.get(at + n).is_none_or(|next| !is_word(*next)))
        // Back to the text's own places: the folded "تحول" at 4 to 8 was "تحوّل" at 4 to 9.
        .map(|at| Span {
            from: text.at[at],
            to: text.at[at + n - 1] + 1,
        })
        .collect()
}

/// A text as words are matched in, and where each of its characters was in the text.
struct Folded {
    chars: Vec<char>,
    at: Vec<usize>,
}

/// `text` lower-cased, its Arabic alefs as one (أ إ آ ٱ → ا), without tatweel (ـ) or diacritics
/// (U+064B to U+065F, U+0670): "Game" → "game"; "تحوّل" → "تحول"; "أحمد" → "احمد".
fn fold(text: impl Iterator<Item = char>) -> Folded {
    let mut folded = Folded {
        chars: Vec::new(),
        at: Vec::new(),
    };
    for (at, c) in text.enumerate() {
        if c == '\u{0640}' || ('\u{064B}'..='\u{065F}').contains(&c) || c == '\u{0670}' {
            continue;
        }
        let c = match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            other => other,
        };
        // A capital may lower-case to two characters ("İ" → "i̇"): both point to it.
        for lower in c.to_lowercase() {
            folded.chars.push(lower);
            folded.at.push(at);
        }
    }
    folded
}

/// Each `mark` (`#` or `@`) starting a word, with the word's characters after it: in "Hi
/// #payroll, #hr" the hashtags at 3 to 11 and 13 to 16; not the `#` in "C#" or the `@` in
/// "jane@ledgerly.example".
fn tokens(chars: &[char], mark: char, part: impl Fn(char) -> bool) -> Vec<Span> {
    (0..chars.len())
        .filter(|at| chars[*at] == mark)
        .filter(|at| *at == 0 || !is_word(chars[at - 1]))
        .filter_map(|from| {
            let length = chars[from + 1..].iter().take_while(|c| part(**c)).count();
            (length > 0).then_some(Span {
                from,
                to: from + 1 + length,
            })
        })
        .collect()
}

/// Each emoji, as one however many characters draw it: "👍🏽" (a thumb and a skin tone) is one,
/// "👨‍👩‍👧" (three joined) is one, "🇪🇬" (two regional letters) is one.
///
/// Read from the Unicode blocks emoji live in, which is close enough for a style's count: a few
/// symbols there are text by default ("✓" is counted, "©" is not).
fn emojis(chars: &[char]) -> Vec<Span> {
    let mut found: Vec<Span> = Vec::new();
    let mut flag_half = false;
    for (at, c) in chars.iter().copied().enumerate() {
        // Part of the emoji before it: joined to it, or changing its colour or form.
        let joined = at > 0 && chars[at - 1] == '\u{200D}';
        if joined || is_modifier(c) {
            if let Some(last) = found.last_mut() {
                last.to = at + 1;
            }
            continue;
        }
        // A flag is two regional letters: the second ends the first's emoji.
        if is_regional(c) {
            if flag_half {
                if let Some(last) = found.last_mut() {
                    last.to = at + 1;
                }
                flag_half = false;
                continue;
            }
            flag_half = true;
        } else {
            flag_half = false;
        }
        if is_regional(c) || is_pictograph(c) {
            found.push(Span {
                from: at,
                to: at + 1,
            });
        }
    }
    found
}

/// A character drawn as an emoji, by its block: pictographs, emoticons, transport, symbols
/// (U+1F000 to U+1FAFF but the skin tones and regional letters), the misc symbols and dingbats
/// (U+2600 to U+27BF), and the few elsewhere: ⌚ ⌛ ⏩ to ⏺ ⬛ ⬜ ⭐ ⭕.
fn is_pictograph(c: char) -> bool {
    matches!(c,
        '\u{1F000}'..='\u{1FAFF}' | '\u{2600}'..='\u{27BF}' | '\u{231A}'..='\u{231B}'
        | '\u{23E9}'..='\u{23FA}' | '\u{2B1B}'..='\u{2B1C}' | '\u{2B50}' | '\u{2B55}')
        && !is_modifier(c)
        && !is_regional(c)
}

/// A skin tone (U+1F3FB to U+1F3FF), the emoji form's selector (U+FE0F), a keycap (U+20E3), a
/// joiner (U+200D) or a tag (U+E0020 to U+E007F): each changes the emoji before it.
fn is_modifier(c: char) -> bool {
    matches!(c,
        '\u{1F3FB}'..='\u{1F3FF}' | '\u{FE0F}' | '\u{20E3}' | '\u{200D}' | '\u{E0020}'..='\u{E007F}')
}

/// One of the 26 regional letters flags are written in (U+1F1E6 to U+1F1FF).
fn is_regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// Each link, from its "http://", "https://" or "www." at a word's start to the next space: in
/// "See https://ledgerly.example/fines now", at 4 to 34.
fn link_spans(chars: &[char]) -> Vec<Span> {
    let lower: Vec<char> = chars.iter().flat_map(|c| c.to_lowercase().next()).collect();
    let starts = |at: usize, prefix: &str| {
        let prefix: Vec<char> = prefix.chars().collect();
        lower.get(at..at + prefix.len()) == Some(&prefix[..])
    };
    (0..chars.len())
        .filter(|at| *at == 0 || !is_word(chars[at - 1]))
        .filter(|at| starts(*at, "http://") || starts(*at, "https://") || starts(*at, "www."))
        .map(|from| Span {
            from,
            to: from
                + chars[from..]
                    .iter()
                    .take_while(|c| !c.is_whitespace())
                    .count(),
        })
        .collect()
}

/// A character words are made of: a letter or a digit in any script, or `_`.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The text at `span`, as written.
fn slice(chars: &[char], span: Span) -> String {
    chars[span.from..span.to].iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::brief::{Task, brief};
    use crate::strategy::ledgerly;
    use crate::strategy::member::MemberStrategy;
    use crate::strategy::org::Strategy;

    fn org_post() -> Brief {
        brief(&ledgerly::org(), &MemberStrategy::default(), Task::OrgPost)
    }

    fn kinds(findings: &[Finding]) -> Vec<Kind> {
        findings.iter().map(|finding| finding.kind).collect()
    }

    #[test]
    fn lints_the_plans_example() {
        let text = "Ledgerly is a game-changer 🚀 #payroll #hr #egypt #startups";

        let findings = lint(text, &org_post());

        assert_eq!(
            findings,
            [
                Finding {
                    kind: Kind::AvoidedWord,
                    says: "\"game-changer\" is avoided".to_string(),
                    span: Some(Span { from: 14, to: 26 }),
                },
                Finding {
                    kind: Kind::TooManyHashtags,
                    says: "at most 3 hashtags; this has 4".to_string(),
                    span: Some(Span { from: 49, to: 58 }),
                },
            ]
        );
    }

    #[test]
    fn passes_a_text_that_follows_its_brief() {
        let text = "The fine is EGP 10,000. Here's how to avoid it. #payroll";

        assert_eq!(lint(text, &org_post()), []);
    }

    #[test]
    fn finds_avoided_words_as_whole_words_whatever_their_case() {
        let brief = org_post();

        assert_eq!(kinds(&lint("A Game-Changer!", &brief)), [Kind::AvoidedWord]);
        assert_eq!(lint("Two game-changers", &brief), []);
    }

    #[test]
    fn finds_arabic_words_whatever_their_diacritics_and_tatweel() {
        let brief = org_post();

        let findings = lint("هذا تحـول جذري", &brief);

        assert_eq!(kinds(&findings), [Kind::AvoidedWord]);
        assert_eq!(findings[0].span, Some(Span { from: 4, to: 14 }));
        assert_eq!(
            fold("أحمد".chars()).chars,
            "احمد".chars().collect::<Vec<_>>()
        );
    }

    #[test]
    fn finds_terms_the_strategy_replaces() {
        let findings = lint("Our users love it", &org_post());

        assert_eq!(findings[0].says, "say \"customers\", not \"users\"");
        assert_eq!(findings[0].span, Some(Span { from: 4, to: 9 }));
    }

    #[test]
    fn finds_a_comment_past_its_length_with_hashtags_or_links() {
        let comment = brief(
            &Strategy::default(),
            &MemberStrategy::default(),
            Task::Comment,
        );
        let long = "a".repeat(401);

        assert_eq!(
            lint(&long, &comment)[0].says,
            "a comment is at most 400 characters; this is 401"
        );
        assert_eq!(
            kinds(&lint("Agreed #payroll, see www.ledgerly.example", &comment)),
            [Kind::TooManyHashtags, Kind::Link]
        );
    }

    #[test]
    fn counts_emoji_as_drawn() {
        let count = |text: &str| emojis(&text.chars().collect::<Vec<_>>()).len();

        assert_eq!(count("Done 👍🏽"), 1);
        assert_eq!(count("👨‍👩‍👧"), 1);
        assert_eq!(count("Cairo 🇪🇬 🚀"), 2);
        assert_eq!(count("© 2026, no emoji"), 0);
    }

    #[test]
    fn allows_two_emoji_when_sparing() {
        let brief = org_post();

        assert_eq!(lint("Live 🚀🎉", &brief), []);
        let findings = lint("Live 🚀🎉🔥", &brief);
        assert_eq!(findings[0].says, "at most 2 emoji; this has 3");
        assert_eq!(findings[0].span, Some(Span { from: 7, to: 8 }));
    }

    #[test]
    fn puts_a_posts_link_in_its_first_comment() {
        let findings = lint("See https://ledgerly.example/fines now", &org_post());

        assert_eq!(findings[0].says, "the link goes in the first comment");
        assert_eq!(findings[0].span, Some(Span { from: 4, to: 34 }));
    }

    #[test]
    fn finds_mentions_but_not_emails_or_csharp() {
        let comment = brief(
            &Strategy::default(),
            &MemberStrategy::default(),
            Task::Comment,
        );

        assert_eq!(lint("Mail jane@ledgerly.example about C#", &comment), []);
        assert_eq!(
            lint("Thanks @Jane", &comment)[0].says,
            "no @-mentions here; this has \"@Jane\""
        );
    }

    #[test]
    fn leaves_unchecked_what_the_brief_does_not_set() {
        let post = brief(
            &Strategy::default(),
            &MemberStrategy::default(),
            Task::MemberPost,
        );
        let text = "Thanks @Jane 🚀🎉🔥 #a #b #c #d https://x.example";

        assert_eq!(lint(text, &post), []);
    }
}
