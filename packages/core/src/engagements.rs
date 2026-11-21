//! An engagement: something done on LinkedIn on a lead's activity (a reaction, a repost or a
//! comment), by the app or by the user. What one is ([`Content`], [`ByHand`]), and the rules both
//! the desktop and the API tell engagements apart by: a comment's URN ([`comment_id_of`],
//! [`same_comment`]), its words ([`same_words`]), a text cut short ([`fuller`]), and whether a
//! comment seen is one recorded already ([`known_comment`]).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::text_enum;

/// The longest comment LinkedIn takes (Publora's limit too), in characters: on a lead's post, or
/// a reply. The writer's rules ask for far less (under 400); this is the line held without
/// trusting Claude's own check.
pub const MAX_COMMENT_CHARS: usize = 1_250;

/// One part of an engagement, made on LinkedIn on its own: a reaction, a repost, or a comment
/// (a reply is a comment too). What a proposal suggests, a schedule sends and an engagement
/// records. Declared in the order they go out when approved together: the reaction, the repost,
/// then the comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Reaction,
    Repost,
    Comment,
}

text_enum!(Part {
    Reaction => "reaction",
    Repost => "repost",
    Comment => "comment",
});

/// One of LinkedIn's reactions to a post, by the name LinkedIn shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    Like,
    Celebrate,
    Support,
    Love,
    Insightful,
    Funny,
}

text_enum!(Reaction {
    Like => "like",
    Celebrate => "celebrate",
    Support => "support",
    Love => "love",
    Insightful => "insightful",
    Funny => "funny",
});

/// Where the app learned of an engagement: it made it, or the user did and something told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Made by the app, through Publora, as one of its schedules.
    Schedule,
    /// Made by the user on LinkedIn, as the Chrome extension saw it in LinkedIn's own requests.
    Extension,
    /// Made by the user on LinkedIn, as Claude recorded it through MCP (`record_by_hand`).
    Claude,
    /// Made by the user on LinkedIn, as they marked it done themselves in the window or panel.
    Manual,
}

text_enum!(Source {
    Schedule => "schedule",
    Extension => "extension",
    Claude => "claude",
    Manual => "manual",
});

/// One thing the user made by hand on LinkedIn on a lead's post or comment, as the Chrome
/// extension saw it, or as they or Claude said. In JSON, tagged by its `part`:
///
/// ```json
/// { "part": "reaction", "reaction": "celebrate" }
/// { "part": "repost", "urn": "urn:li:share:7350000000000000000" }
/// { "part": "comment", "text": "Well said!", "urn": null }
/// { "part": "unreaction" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "part", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ByHand {
    /// Reacted to the lead's post, in place of any reaction before.
    Reaction { reaction: Reaction },
    /// Took back their reaction to the lead's post.
    Unreaction,
    /// Reposted the lead's post, as the post `urn` on LinkedIn when it was seen.
    Repost { urn: Option<String> },
    /// Commented on the lead's post, or replied to their comment, with `text`, as the comment
    /// `urn` on LinkedIn when it was seen.
    Comment { text: String, urn: Option<String> },
}

impl ByHand {
    /// What it records, as an engagement's content and URN; `None` for an unreaction, which
    /// takes a reaction back rather than recording one.
    ///
    ///   { part: "repost", urn: "urn:li:share:7" } → (Content::Repost, Some("urn:li:share:7"))
    ///   { part: "unreaction" }                    → None
    pub fn engagement(&self) -> Option<(Content, Option<String>)> {
        match self {
            Self::Reaction { reaction } => Some((
                Content::Reaction {
                    reaction: *reaction,
                },
                None,
            )),
            Self::Unreaction => None,
            Self::Repost { urn } => Some((Content::Repost, urn.clone())),
            Self::Comment { text, urn } => {
                Some((Content::Comment { text: text.clone() }, urn.clone()))
            }
        }
    }
}

/// What an engagement is, with what it carries; what a schedule sends, too. In JSON, tagged by its
/// part:
///
/// ```json
/// { "part": "reaction", "reaction": "like" }
/// { "part": "repost" }
/// { "part": "comment", "text": "Well said!" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "part", rename_all = "kebab-case")]
pub enum Content {
    Reaction { reaction: Reaction },
    Repost,
    Comment { text: String },
}

impl Content {
    /// Which part it is: `Content::Repost` → `Part::Repost`.
    pub fn part(&self) -> Part {
        match self {
            Self::Reaction { .. } => Part::Reaction,
            Self::Repost => Part::Repost,
            Self::Comment { .. } => Part::Comment,
        }
    }

    /// Its reaction, stored in the `reaction` column; `None` but for a reaction.
    pub fn reaction(&self) -> Option<Reaction> {
        match self {
            Self::Reaction { reaction } => Some(*reaction),
            Self::Repost | Self::Comment { .. } => None,
        }
    }

    /// Its text, stored in the `text` column; `None` but for a comment.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Comment { text } => Some(text),
            Self::Reaction { .. } | Self::Repost => None,
        }
    }

    /// Back from its `part`, `reaction` and `text` columns, which the table's CHECKs keep in step:
    /// a reaction always has its reaction, a comment its text. `None` for any other mix.
    pub fn from_columns(
        part: Part,
        reaction: Option<Reaction>,
        text: Option<String>,
    ) -> Option<Self> {
        match (part, reaction, text) {
            (Part::Reaction, Some(reaction), _) => Some(Self::Reaction { reaction }),
            (Part::Repost, _, _) => Some(Self::Repost),
            (Part::Comment, _, Some(text)) => Some(Self::Comment { text }),
            _ => None,
        }
    }
}

/// A comment recorded on an activity, as [`known_comment`] weighs a comment seen against it: its
/// id, its words and its URN on LinkedIn, when known.
#[derive(Debug, Clone, PartialEq)]
pub struct Recorded<'a> {
    /// The engagement's id.
    pub id: &'a str,
    /// What the comment says.
    pub text: &'a str,
    /// The comment on LinkedIn, when known.
    pub urn: Option<&'a str>,
}

/// What is recorded already of a comment about to be recorded, and what to change of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    /// Nothing: it is recorded as new.
    New,
    /// The same, as it was: nothing changes.
    Same,
    /// The same comment, by this id, recorded without a URN: it now has the one seen.
    Named(String),
    /// The same comment, by this id, whose text was cut short: it now has the fuller one.
    Completed(String),
}

/// Whether a comment seen with `text`, as the comment `urn` when known, is one of `recorded` on
/// the same activity, so seeing it again adds nothing: one as the same comment on LinkedIn
/// ([`same_comment`]), or one with the same words ([`same_words`]) and no URN to tell them apart,
/// as when the extension recorded it as it was made, with no URN (its request's answer is not
/// read), and then saw it on the post's page, with one. That one is then named by the URN, so the
/// next time it is found by it. Two comments of the same words, each with its own URN, are two.
/// The same comment recorded with its text cut short, as a notification shows it, gets the fuller
/// text ([`fuller`]) when seen whole, as on its post's page.
///
/// | made                      | recorded                | known   |
/// | ------------------------- | ----------------------- | ------- |
/// | "Hi" as URN u             | "Hi" as URN u           | same    |
/// | "Hi there" as URN u       | "Hi th…" as URN u       | completed: now "Hi there" |
/// | "Hi" as URN u             | "Hi", no URN            | named: it gets URN u |
/// | "Hi" as URN v             | "Hi" as URN u           | new: another comment |
/// | "Hi", no URN              | "Hi", any URN or none   | same    |
/// | "Hi", no URN              | "Hello"                 | new     |
pub fn known_comment(recorded: &[Recorded], text: &str, urn: Option<&str>) -> Known {
    if let Some(urn) = urn
        && let Some(same) = recorded
            .iter()
            .find(|comment| comment.urn.is_some_and(|known| same_comment(known, urn)))
    {
        if fuller(same.text, text) {
            return Known::Completed(same.id.to_string());
        }
        return Known::Same;
    }
    // With a URN, only one recorded without any can be it; without one, any of the same words.
    let Some(same) = recorded
        .iter()
        .find(|comment| same_words(comment.text, text) && (urn.is_none() || comment.urn.is_none()))
    else {
        return Known::New;
    };
    match urn {
        Some(_) => Known::Named(same.id.to_string()),
        None => Known::Same,
    }
}

/// The id of the comment a comment's URN names, after the post it is on; `None` for a URN of
/// any other form.
///
/// | urn                                                   | id                    |
/// | ----------------------------------------------------- | --------------------- |
/// | `urn:li:comment:(activity:7514376744083030019,7514490210546499584)` | `7514490210546499584` |
/// | `urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)`  | `7516610787713548288` |
/// | `urn:li:comment:7516610787713548288`, `urn:li:share:7` | `None`               |
pub fn comment_id_of(urn: &str) -> Option<&str> {
    comment_urn_ids(urn).map(|(_, comment)| comment)
}

/// The id of the post a comment's URN names it on, by its activity or by its share, as a post
/// is found by its LinkedIn id; `None` for a URN of any other form.
///
/// | urn                                                   | post id               |
/// | ----------------------------------------------------- | --------------------- |
/// | `urn:li:comment:(activity:7514376744083030019,7514490210546499584)` | `7514376744083030019` |
/// | `urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)`  | `7516386688269733891` |
/// | `urn:li:comment:7516610787713548288`, `urn:li:share:7` | `None`               |
pub fn post_id_of(urn: &str) -> Option<&str> {
    comment_urn_ids(urn).map(|(post, _)| post)
}

// The post's and the comment's ids a comment's URN holds, both all digits. The post is named
// by its kind, or by its own whole URN, as LinkedIn's requests name it when the user comments
// (extension/src/engaged.ts):
//
//   `urn:li:comment:(ugcPost:7516,7517)`        → ("7516", "7517")
//   `urn:li:comment:(urn:li:ugcPost:7516,7517)` → ("7516", "7517")
fn comment_urn_ids(urn: &str) -> Option<(&str, &str)> {
    let inner = urn.strip_prefix("urn:li:comment:(")?.strip_suffix(')')?;
    let (post, comment) = inner.split_once(',')?;
    let (_, post) = post.rsplit_once(':')?;
    let digits = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    (digits(post) && digits(comment)).then_some((post, comment))
}

/// Whether two URNs name the same comment: by the comment's own id when both carry one, as
/// LinkedIn names the post a comment is on by its activity in one place and by its share in
/// another; else by the whole URN.
///
/// | a                              | b                              | same |
/// | ------------------------------ | ------------------------------ | ---- |
/// | `…(activity:7517479559219392512,7517924698068791296)` | `…(ugcPost:7517479500000000000,7517924698068791296)` | yes |
/// | `…(activity:7517,7518)`        | `…(activity:7517,7519)`        | no   |
/// | `urn:li:comment:1`             | `urn:li:comment:1`             | yes  |
pub fn same_comment(a: &str, b: &str) -> bool {
    match (comment_id_of(a), comment_id_of(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

/// Whether `seen` is the fuller text of what was recorded as `recorded`, cut short where a
/// notification shows it: the words of `recorded`, its trailing "…" or "..." dropped, start
/// `seen`, the last of them perhaps cut in the middle, and `seen` says more. Spacing and line
/// breaks do not count, as in [`same_words`].
///
/// | recorded                    | seen                              | fuller |
/// | --------------------------- | --------------------------------- | ------ |
/// | "I worked on…"              | "I worked on an EdTech product"   | yes    |
/// | "I worked on an Ed…"        | "I worked on an EdTech product"   | yes    |
/// | "I worked on"               | "I worked on an EdTech product"   | yes    |
/// | "I worked on an EdTech product" | "I worked on an EdTech product" | no: the same |
/// | "I worked on an EdTech product" | "I worked on"                 | no: shorter  |
/// | "I worked at…"              | "I worked on an EdTech product"   | no: other words |
/// | "…"                         | anything                          | no: nothing to go by |
pub fn fuller(recorded: &str, seen: &str) -> bool {
    if same_words(recorded, seen) {
        return false;
    }
    let cut = recorded.trim_end().trim_end_matches(['…', '.']);
    let recorded_words: Vec<&str> = cut.split_whitespace().collect();
    let seen_words: Vec<&str> = seen.split_whitespace().collect();
    let Some((last, before)) = recorded_words.split_last() else {
        return false;
    };
    if seen_words.len() < recorded_words.len() {
        return false;
    }
    let says_more =
        seen_words.len() > recorded_words.len() || seen_words[before.len()].len() > last.len();
    seen_words[..before.len()] == *before && seen_words[before.len()].starts_with(last) && says_more
}

/// Whether two texts say the same, whatever their spacing and line breaks: a comment's text as
/// its request sent it and as its post's page shows it may break lines differently.
///
/// | a                     | b                    | same |
/// | --------------------- | -------------------- | ---- |
/// | "Well said, Jane!"    | "Well said,  Jane!\n" | yes  |
/// | "Line one\nLine two"  | "Line one Line two"  | yes  |
/// | "Well said"           | "Well put"           | no   |
pub fn same_words(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// Whether a reply's text as its post's page shows it, `seen`, should take the place of the one
/// recorded from a notification: it says more ([`fuller`]), or the same words with the line
/// breaks the notification drops. The page shows the reply whole, so it is the better of the two.
///
/// | recorded               | seen                     | better |
/// | ---------------------- | ------------------------ | ------ |
/// | "Thanks! It was plan…" | "Thanks! It was planned." | yes   |
/// | "Hi Jane  See you"     | "Hi Jane\n\nSee you"     | yes    |
/// | "Hi Jane\n\nSee you"   | "Hi Jane\n\nSee you"     | no: the same |
/// | "Thanks! It was planned." | "Thanks!"             | no: shorter |
pub fn better_text(recorded: &str, seen: &str) -> bool {
    fuller(recorded, seen) || (recorded != seen && same_words(recorded, seen))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_comments_and_its_posts_ids_from_its_urn() {
        // (urn, its post's id, its comment's id)
        let cases = [
            (
                "urn:li:comment:(activity:7514376744083030019,7514490210546499584)",
                Some("7514376744083030019"),
                Some("7514490210546499584"),
            ),
            (
                "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)",
                Some("7516386688269733891"),
                Some("7516610787713548288"),
            ),
            // As LinkedIn's requests name the post when the user comments.
            (
                "urn:li:comment:(urn:li:ugcPost:7514313023847759873,7516091022758760448)",
                Some("7514313023847759873"),
                Some("7516091022758760448"),
            ),
            ("urn:li:comment:7516610787713548288", None, None),
            ("urn:li:comment:(activity:7514,)", None, None),
            ("urn:li:comment:(7514,7515)", None, None),
            ("urn:li:comment:(activity:,7515)", None, None),
            ("urn:li:share:7", None, None),
        ];
        for (urn, post, comment) in cases {
            assert_eq!(
                (post_id_of(urn), comment_id_of(urn)),
                (post, comment),
                "{urn}"
            );
        }
    }

    #[test]
    fn tells_a_fuller_text_of_one_cut_short() {
        let full = "I worked on an EdTech product";
        let cases = [
            ("I worked on…", full, true),
            ("I worked on an Ed…", full, true),
            ("I worked on", full, true),
            ("I worked on an\nEdTech...", full, true),
            (full, full, false),
            ("Hi.", "Hi.", false),
            (full, "I worked on", false),
            ("I worked at…", full, false),
            ("…", full, false),
        ];
        for (recorded, seen, expected) in cases {
            assert_eq!(fuller(recorded, seen), expected, "{recorded:?} / {seen:?}");
        }
    }

    #[test]
    fn tells_a_better_text_of_a_reply() {
        assert!(better_text(
            "Thanks! It was plan…",
            "Thanks! It was planned."
        ));
        assert!(better_text("Hi Jane  See you", "Hi Jane\n\nSee you"));
        assert!(!better_text("Hi Jane\n\nSee you", "Hi Jane\n\nSee you"));
        assert!(!better_text("Thanks! It was planned.", "Thanks!"));
    }

    #[test]
    fn knows_a_comment_seen_again() {
        const U: &str = "urn:li:comment:(activity:1,10)";
        const U_ELSEWHERE: &str = "urn:li:comment:(ugcPost:2,10)";
        const V: &str = "urn:li:comment:(activity:1,11)";
        let named = |text| Recorded {
            id: "a",
            text,
            urn: Some(U),
        };
        let unnamed = |text| Recorded {
            id: "a",
            text,
            urn: None,
        };

        let cases = [
            (named("Hi"), "Hi", Some(U), Known::Same),
            (named("Hi"), "Hi", Some(U_ELSEWHERE), Known::Same),
            (
                named("Hi th…"),
                "Hi there",
                Some(U),
                Known::Completed("a".into()),
            ),
            (unnamed("Hi"), "Hi", Some(U), Known::Named("a".into())),
            (named("Hi"), "Hi", Some(V), Known::New),
            (named("Hi"), "Hi", None, Known::Same),
            (unnamed("Hi\nthere"), "Hi there", None, Known::Same),
            (unnamed("Hello"), "Hi", None, Known::New),
        ];
        for (recorded, text, urn, known) in cases {
            assert_eq!(
                known_comment(std::slice::from_ref(&recorded), text, urn),
                known,
                "{recorded:?} / {text:?} {urn:?}"
            );
        }
        assert_eq!(known_comment(&[], "Hi", Some(U)), Known::New);
    }
}
