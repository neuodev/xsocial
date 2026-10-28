//! Edits to a text, as an agent makes them (Zed's and Claude Code's way of editing a file): each
//! names a piece of the text as it stands (`old`) and what goes in its place (`new`), so a change
//! to one sentence of a long description is that sentence, never the description again. They
//! apply in turn ([`apply`]), each to the text the one before left, and the change comes back as
//! hunks ([`Hunk`]), the lines it touched with a little of what is around them, for the agent's
//! panel to show as a diff:
//!
//! ```text
//!   edit {old: "start them", new: "start and submit"}   on   "## Goal\nWe remind them to\nstart them.\n…"
//!   → hunk at line 2:   We remind them to          (the line before)
//!                     - start them.
//!                     + start and submit.
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How many lines of what is around a change a hunk shows, before it and after.
const AROUND: usize = 2;

/// One edit: `old`, exactly as it stands in the text, put in place of by `new`. `old` must stand
/// once, so the edit can only mean one place (or every place, with `all`); empty, it writes the
/// text when there is none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edit {
    /// The piece of the text to change, exactly as it stands (spaces and line breaks included),
    /// with enough of it around the change to stand only once. Empty only to write a text that
    /// is empty.
    pub old: String,
    /// What goes in its place; empty to take the piece out.
    pub new: String,
    /// Every place `old` stands, rather than its only one.
    #[serde(default)]
    pub all: bool,
}

/// Why edits can't apply, said for the agent to correct them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The edit at `at` (from 0) names nothing, the text not being empty.
    Empty { at: usize },
    /// The edit at `at` names a piece the text doesn't hold.
    Missing { at: usize },
    /// The edit at `at` names a piece standing `times` times, without `all`.
    Ambiguous { at: usize, times: usize },
}

impl Refused {
    /// The refusal in words: "Edit 2's old text is in it 3 times: give more of the text around
    /// it, or set all." (counted from 1, as a person counts).
    pub fn message(&self) -> String {
        match self {
            Refused::Empty { at } => format!(
                "Edit {}'s old text is empty, but the text isn't: name the piece to change.",
                at + 1
            ),
            Refused::Missing { at } => format!(
                "Edit {}'s old text isn't in it: read it again, and give the piece exactly as it stands.",
                at + 1
            ),
            Refused::Ambiguous { at, times } => format!(
                "Edit {}'s old text is in it {times} times: give more of the text around it, or set all.",
                at + 1
            ),
        }
    }
}

/// What an agent's edit tool answers: the changes it made, as the panel shows them, never the
/// text again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Edited {
    pub hunks: Vec<Hunk>,
}

/// `text` with `edits` made, and what the agent is answered; refused in words (`Refused`).
pub fn edited(text: &str, edits: &[Edit]) -> Result<(String, Edited), String> {
    let (after, hunks) = apply(text, edits).map_err(|refused| refused.message())?;
    Ok((after, Edited { hunks }))
}

/// A change as the panel shows it: the line it starts at (from 1, in the text before), and its
/// lines, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub line: usize,
    pub lines: Vec<Line>,
}

/// A line of a hunk: around the change, taken out, or put in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", content = "text", rename_all = "kebab-case")]
pub enum Line {
    Same(String),
    Removed(String),
    Added(String),
}

/// `text` with `edits` made, in turn, and the hunks each made; refused, nothing is changed.
///
/// | text           | edits                           | text after     |
/// | -------------- | ------------------------------- | -------------- |
/// | "a b c"        | b → B                           | "a B c"        |
/// | "a b b"        | b → B, all                      | "a B B"        |
/// | "a b b"        | b → B                           | refused (2×)   |
/// | ""             | "" → "Hello"                    | "Hello"        |
/// | "a b c"        | b → B, then "a B" → "A B"       | "A B c"        |
pub fn apply(text: &str, edits: &[Edit]) -> Result<(String, Vec<Hunk>), Refused> {
    let mut now = text.to_string();
    let mut hunks = Vec::new();
    for (at, edit) in edits.iter().enumerate() {
        let places = places_of(&now, edit, at)?;
        // Made from the last place to the first, so the places before stay where they are.
        for &place in places.iter().rev() {
            let after = format!(
                "{}{}{}",
                &now[..place],
                edit.new,
                &now[place + edit.old.len()..]
            );
            if let Some(hunk) = hunk_of(&now, &after, place, edit) {
                hunks.push(hunk);
            }
            now = after;
        }
    }
    // Each place's hunk was made last to first: in the text's order.
    hunks.sort_by_key(|hunk| hunk.line);
    Ok((now, hunks))
}

/// Where `edit`'s old text stands in `text`, as byte offsets: its only place, or every place
/// with `all`; refused when it stands nowhere, or more than once without `all`.
fn places_of(text: &str, edit: &Edit, at: usize) -> Result<Vec<usize>, Refused> {
    if edit.old.is_empty() {
        if !text.is_empty() {
            return Err(Refused::Empty { at });
        }
        return Ok(vec![0]);
    }
    let places: Vec<usize> = text
        .match_indices(&edit.old)
        .map(|(place, _)| place)
        .collect();
    match places.len() {
        0 => Err(Refused::Missing { at }),
        1 => Ok(places),
        _ if edit.all => Ok(places),
        times => Err(Refused::Ambiguous { at, times }),
    }
}

/// The hunk of one edit made at `place`: the whole lines it touched in `before`, as they were
/// and as they are in `after`, with up to [`AROUND`] lines around them; none for an edit that
/// changed nothing (old and new alike).
///
///   before "a\nb\nc\nd\ne", "c" → "C" at 4 → line 1: a, b same; c removed; C added; d, e same
fn hunk_of(before: &str, after: &str, place: usize, edit: &Edit) -> Option<Hunk> {
    if edit.old == edit.new {
        return None;
    }
    // The touched lines' span: from the start of the line the edit starts on to the end of the
    // line it ends on, in each text (the end moved by what the edit added or took).
    let start = before[..place].rfind('\n').map_or(0, |newline| newline + 1);
    let end_before = line_end(before, place + edit.old.len());
    let end_after = line_end(after, place + edit.new.len());
    // A text written from nothing took no line out.
    let removed = if before.is_empty() {
        Vec::new()
    } else {
        lines(&before[start..end_before])
    };
    let added = lines(&after[start..end_after]);
    // Around them: the lines before the span (in `before`, the same in both), and those after
    // it (in `after`).
    let above: Vec<&str> = before[..start].lines().collect();
    let shown_above = &above[above.len().saturating_sub(AROUND)..];
    let below: Vec<&str> = after[end_after..].lines().skip(1).take(AROUND).collect();
    // Line 1 is the text's first: two line breaks before the span → it starts at line 3.
    let first = before[..start].matches('\n').count() + 1;

    let mut shown: Vec<Line> = shown_above
        .iter()
        .map(|line| Line::Same(line.to_string()))
        .collect();
    shown.extend(removed.into_iter().map(Line::Removed));
    shown.extend(added.into_iter().map(Line::Added));
    shown.extend(below.iter().map(|line| Line::Same(line.to_string())));
    Some(Hunk {
        line: first - shown_above.len(),
        lines: shown,
    })
}

/// Where the line holding the byte `at` ends in `text`: its line break's offset, or the text's
/// end.
fn line_end(text: &str, at: usize) -> usize {
    text[at..]
        .find('\n')
        .map_or(text.len(), |newline| at + newline)
}

/// A span's lines: "a\nb" → ["a", "b"]; an empty span is one empty line.
fn lines(span: &str) -> Vec<String> {
    span.split('\n').map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(old: &str, new: &str) -> Edit {
        Edit {
            old: old.into(),
            new: new.into(),
            all: false,
        }
    }

    fn texts(hunk: &Hunk) -> Vec<String> {
        hunk.lines
            .iter()
            .map(|line| match line {
                Line::Same(text) => format!("  {text}"),
                Line::Removed(text) => format!("- {text}"),
                Line::Added(text) => format!("+ {text}"),
            })
            .collect()
    }

    #[test]
    fn makes_each_edit_in_turn() {
        let (text, _) = apply("a b c", &[edit("b", "B"), edit("a B", "A B")]).unwrap();
        assert_eq!(text, "A B c");
    }

    #[test]
    fn writes_an_empty_text_from_nothing() {
        let (text, hunks) = apply("", &[edit("", "Hello")]).unwrap();
        assert_eq!(text, "Hello");
        assert_eq!(texts(&hunks[0]), ["+ Hello"]);
        assert_eq!(
            apply("Hi", &[edit("", "Hello")]),
            Err(Refused::Empty { at: 0 })
        );
    }

    #[test]
    fn refuses_a_piece_that_is_not_there_or_not_once() {
        assert_eq!(
            apply("a b c", &[edit("x", "y")]),
            Err(Refused::Missing { at: 0 })
        );
        assert_eq!(
            apply("a b b", &[edit("a", "A"), edit("b", "B")]),
            Err(Refused::Ambiguous { at: 1, times: 2 })
        );
        let every = Edit {
            all: true,
            ..edit("b", "B")
        };
        assert_eq!(apply("a b b", &[every]).unwrap().0, "a B B");
        assert_eq!(
            Refused::Ambiguous { at: 1, times: 3 }.message(),
            "Edit 2's old text is in it 3 times: give more of the text around it, or set all."
        );
    }

    #[test]
    fn shows_the_lines_touched_with_two_around_them() {
        let before = "## Goal\nOne\nWe remind them to\nstart them.\nThen two\nThree\nFour";
        let (_, hunks) = apply(before, &[edit("start them.", "start and submit.")]).unwrap();
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].line, 2, "two lines above line 4");
        assert_eq!(
            texts(&hunks[0]),
            [
                "  One",
                "  We remind them to",
                "- start them.",
                "+ start and submit.",
                "  Then two",
                "  Three",
            ]
        );
    }

    #[test]
    fn shows_a_change_across_lines_whole() {
        let (_, hunks) = apply("a\nb\nc", &[edit("b\nc", "B")]).unwrap();
        assert_eq!(hunks[0].line, 1);
        assert_eq!(texts(&hunks[0]), ["  a", "- b", "- c", "+ B"]);
    }

    #[test]
    fn shows_each_place_of_an_edit_to_all_in_order() {
        let every = Edit {
            all: true,
            ..edit("x", "y")
        };
        let (_, hunks) = apply("x\n1\n2\n3\n4\n5\nx", &[every]).unwrap();
        let starts: Vec<usize> = hunks.iter().map(|hunk| hunk.line).collect();
        assert_eq!(starts, [1, 5]);
    }

    #[test]
    fn shows_nothing_for_an_edit_that_changes_nothing() {
        let (text, hunks) = apply("a b", &[edit("b", "b")]).unwrap();
        assert_eq!(text, "a b");
        assert!(hunks.is_empty());
    }

    #[test]
    fn keeps_arabic_text_whole() {
        let (text, hunks) = apply("لماذا نوظف\nببطء", &[edit("ببطء", "بسرعة")]).unwrap();
        assert_eq!(text, "لماذا نوظف\nبسرعة");
        assert_eq!(texts(&hunks[0]), ["  لماذا نوظف", "- ببطء", "+ بسرعة"]);
    }

    #[test]
    fn reads_an_edit_as_the_agent_writes_it() {
        let read: Edit = serde_json::from_str(r#"{"old":"a","new":"b"}"#).unwrap();
        assert_eq!(read, edit("a", "b"));
        let line = serde_json::to_string(&Line::Added("x".into())).unwrap();
        assert_eq!(line, r#"{"kind":"added","text":"x"}"#);
    }
}
