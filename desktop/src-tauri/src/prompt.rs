//! Prompts for Claude, written the way xhire writes them (xhire's `packages/common/src/prompt`):
//! a prompt is a list of sections, each a block of Markdown under a `# Title` (or untitled, like
//! the opening "You are …"), and every value a section shows goes through a renderer declared
//! next to its placeholder, so how a value reads to Claude is decided in one visible place.
//!
//! ```ignore
//! section! {
//!     /// What the lead has been doing, so proposals fit the person and not just one post.
//!     pub struct History<'a> {
//!         title: "Lead activity",
//!         body: "
//!             {name} did these lately, newest first:
//!             {activities}
//!         ",
//!         name: &'a str => render::text,
//!         activities: &'a [Line] => render::list(Line::render, "(nothing yet)"),
//!     }
//! }
//!
//! let history = History { name: "Jane Doe", activities: &[] };
//! compose(&[&Identity {}, &history]);
//! // "You are …\n\n# Lead activity\n\nJane Doe did these lately, newest first:\n(nothing yet)"
//! ```
//!
//! What xhire checks when a prompt is declared, Rust checks when the app is compiled:
//!
//! - A `{placeholder}` without a field, or a field without a placeholder, does not compile
//!   (`formatdoc!` is `format!`, which refuses both).
//! - A title that is empty, starts a heading itself (`# …`), spans lines or has outer spaces
//!   does not compile either ([`valid_title`]).
//! - A section that picks its text by case (xhire's `variant`) is a plain `enum` and a `match`.
//!
//! Braces meant literally, as in a JSON example, are doubled: `{{"text": "…"}}` reads `{"text": "…"}`.

/// One part of a prompt; [`section!`] implements it.
pub trait Section {
    fn render(&self) -> String;
}

/// The prompt made of these sections, in order, one blank line apart.
pub fn compose(sections: &[&dyn Section]) -> String {
    sections
        .iter()
        .map(|section| section.render())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The section's text under its `# Title`, or alone when it has none.
///
/// | title          | body          | result                    |
/// | -------------- | ------------- | ------------------------- |
/// | `None`         | `"You are …"` | `"You are …"`             |
/// | `Some("Tone")` | `"Be brief."` | `"# Tone\n\nBe brief."`   |
pub fn titled(title: Option<&str>, body: String) -> String {
    match title {
        None => body,
        Some(title) => format!("# {title}\n\n{body}"),
    }
}

/// Whether `title` can head a section: one line, not empty, no outer spaces, and not starting
/// with `#` (which would make it a heading of its own). A `const fn`, so [`section!`] checks
/// every title while compiling.
///
/// | title          | valid |
/// | -------------- | ----- |
/// | `"Tone"`       | yes   |
/// | `""`           | no    |
/// | `" Tone"`      | no    |
/// | `"# Tone"`     | no    |
/// | `"Two\nlines"` | no    |
pub const fn valid_title(title: &str) -> bool {
    let bytes = title.as_bytes();
    let Some((&first, _)) = bytes.split_first() else {
        return false;
    };
    let Some((&last, _)) = bytes.split_last() else {
        return false;
    };
    if first == b'#' || first.is_ascii_whitespace() || last.is_ascii_whitespace() {
        return false;
    }
    // A `for` loop is not allowed in a `const fn` yet, hence the index.
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\n' {
            return false;
        }
        index += 1;
    }
    true
}

/// Declares a prompt section: a struct with one field per placeholder, and its [`Section`]
/// impl, which fills each placeholder with its field passed through its renderer. A renderer
/// is anything callable with a reference to the field that returns a `String`: a function of
/// [`render`], or a closure for a one-off.
///
/// A section with no placeholders is an empty struct: `Identity {}`.
macro_rules! section {
    (@title) => { None };
    (@title $title:literal) => { Some($title) };

    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident $(<$lifetime:lifetime>)? {
            $(title: $title:literal,)?
            body: $body:literal,
            $($field:ident: $type:ty => $renderer:expr),* $(,)?
        }
    ) => {
        $(#[$meta])*
        $vis struct $name $(<$lifetime>)? {
            $(pub $field: $type,)*
        }

        $(const _: () = assert!(
            $crate::prompt::valid_title($title),
            concat!("invalid section title: ", stringify!($title)),
        );)?

        impl $(<$lifetime>)? $crate::prompt::Section for $name $(<$lifetime>)? {
            fn render(&self) -> String {
                let body = indoc::formatdoc!($body, $($field = ($renderer)(&self.$field)),*);
                // The body's closing line break comes from the source (`"\n    "` before the
                // closing quote), never from a value, so dropping exactly one is safe.
                let body = body.strip_suffix('\n').map(str::to_string).unwrap_or(body);
                $crate::prompt::titled($crate::prompt::section!(@title $($title)?), body)
            }
        }
    };
}

pub(crate) use section;

/// How values become prompt text. Nothing is escaped, trimmed or reformatted implicitly: each
/// renderer does exactly what its documentation says, and nothing else.
pub mod render {
    /// Text as it is.
    pub fn text(value: &impl AsRef<str>) -> String {
        value.as_ref().to_string()
    }

    /// Text as it is, or `fallback` when there is none or it is empty, so Claude reads that
    /// something is unknown instead of a blank.
    ///
    /// | value             | `or("(unnamed)")` |
    /// | ----------------- | ----------------- |
    /// | `Some("Jane")`    | `"Jane"`          |
    /// | `Some("")`        | `"(unnamed)"`     |
    /// | `None`            | `"(unnamed)"`     |
    pub fn or<T: AsRef<str>>(fallback: &'static str) -> impl Fn(&Option<T>) -> String {
        move |value| match value.as_ref().map(AsRef::as_ref) {
            Some(text) if !text.is_empty() => text.to_string(),
            _ => fallback.to_string(),
        }
    }

    /// At most `limit` characters of a text, cut with "…", so one long post cannot crowd out
    /// the rest of a prompt. Counts characters, not bytes, so Arabic is cut as fairly as
    /// English and never mid-letter.
    ///
    /// | value          | `clip(5)`    |
    /// | -------------- | ------------ |
    /// | `"Hello"`      | `"Hello"`    |
    /// | `"Hello world"`| `"Hello…"`   |
    /// | `"مرحبا بكم"`  | `"مرحبا…"`   |
    /// | `""`           | `""`         |
    pub fn clip<S: AsRef<str>>(limit: usize) -> impl Fn(&S) -> String {
        move |value| {
            let text = value.as_ref();
            match text.char_indices().nth(limit) {
                None => text.to_string(),
                Some((end, _)) => format!("{}…", &text[..end]),
            }
        }
    }

    /// Each item on its own line, rendered by `item`, or `empty` for an empty list, so Claude
    /// reads "(none)" instead of nothing.
    ///
    /// | items           | `list(\|n\| format!("- {n}"), "(none)")` |
    /// | --------------- | ---------------------------------------- |
    /// | `[1, 2]`        | `"- 1\n- 2"`                             |
    /// | `[]`            | `"(none)"`                               |
    pub fn list<T, L: AsRef<[T]>>(
        item: impl Fn(&T) -> String,
        empty: &'static str,
    ) -> impl Fn(&L) -> String {
        move |items| match items.as_ref() {
            [] => empty.to_string(),
            items => items.iter().map(&item).collect::<Vec<_>>().join("\n"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    section! {
        struct Identity {
            body: "
                You are a careful writer.
            ",
        }
    }

    section! {
        struct Lead<'a> {
            title: "The lead",
            body: "
                Name: {name}
                Headline: {headline}
                Said: {said}
            ",
            name: &'a str => render::text,
            headline: Option<&'a str> => render::or("(unknown)"),
            said: &'a str => render::clip(5),
        }
    }

    section! {
        struct Recent<'a> {
            title: "Recent",
            body: "
                Before
                {posts}
                After
            ",
            posts: &'a [&'a str] => render::list(|post: &&str| format!("- {post}"), "(none)"),
        }
    }

    section! {
        struct Example {
            title: "Output",
            body: r#"
                Answer as {{"text": "…"}}.
            "#,
        }
    }

    #[test]
    fn renders_an_untitled_section_as_its_text_alone() {
        assert_eq!(Identity {}.render(), "You are a careful writer.");
    }

    #[test]
    fn renders_a_titled_section_under_its_heading_with_each_value_rendered() {
        let lead = Lead {
            name: "Jane Doe",
            headline: None,
            said: "Hello world",
        };

        assert_eq!(
            lead.render(),
            "# The lead\n\nName: Jane Doe\nHeadline: (unknown)\nSaid: Hello…"
        );
    }

    #[test]
    fn keeps_a_multiline_value_as_it_is() {
        let recent = Recent {
            posts: &["one\n  indented", "two"],
        };

        assert_eq!(
            recent.render(),
            "# Recent\n\nBefore\n- one\n  indented\n- two\nAfter"
        );
    }

    #[test]
    fn says_so_when_a_list_is_empty() {
        assert_eq!(
            Recent { posts: &[] }.render(),
            "# Recent\n\nBefore\n(none)\nAfter"
        );
    }

    #[test]
    fn reads_doubled_braces_as_literal_ones() {
        assert_eq!(
            Example {}.render(),
            "# Output\n\nAnswer as {\"text\": \"…\"}."
        );
    }

    #[test]
    fn composes_sections_in_order_one_blank_line_apart() {
        let recent = Recent { posts: &["hi"] };

        assert_eq!(
            compose(&[&Identity {}, &recent]),
            "You are a careful writer.\n\n# Recent\n\nBefore\n- hi\nAfter"
        );
        assert_eq!(compose(&[]), "");
    }

    #[test]
    fn accepts_only_one_line_titles() {
        assert!(valid_title("Tone"));
        assert!(valid_title("Output rules"));
        assert!(!valid_title(""));
        assert!(!valid_title(" Tone"));
        assert!(!valid_title("Tone "));
        assert!(!valid_title("# Tone"));
        assert!(!valid_title("Two\nlines"));
    }

    #[test]
    fn falls_back_when_text_is_missing_or_empty() {
        let unnamed = render::or::<&str>("(unnamed)");

        assert_eq!(unnamed(&Some("Jane")), "Jane");
        assert_eq!(unnamed(&Some("")), "(unnamed)");
        assert_eq!(unnamed(&None), "(unnamed)");
    }

    #[test]
    fn clips_by_characters_not_bytes() {
        let five = render::clip::<&str>(5);

        assert_eq!(five(&"Hello"), "Hello");
        assert_eq!(five(&"Hello world"), "Hello…");
        assert_eq!(five(&"مرحبا بكم"), "مرحبا…");
        assert_eq!(five(&""), "");
    }
}
