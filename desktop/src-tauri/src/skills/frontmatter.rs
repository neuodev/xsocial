//! The frontmatter of a SKILL.md: the YAML between its first two `---` lines, then the body.
//!
//! ```text
//! ---
//! name: brand-carousel
//! description: >
//!   Lays out a LinkedIn carousel in the org's brand.
//!   Use when asked for a carousel or slides.
//! metadata:
//!   author: acme
//! ---
//! # Brand carousel
//! …
//! ```
//!
//! Only the YAML skills write is read, not all of YAML: top-level `key: value` lines whose value
//! is plain, quoted (`"…"`, `'…'`), a block (`|`, `>`), a list (`- item` lines or `[a, b]`), or
//! nested deeper (`metadata:` with keys of its own), which is kept unread. A skill's fields
//! (src/skills/manifest.rs) are all text, so a YAML library, and its anchors, tags and types,
//! would add a dependency for nothing they use.

/// A frontmatter value, as far as a skill's fields read one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Text, however written: `name: pdf`, `name: "pdf"`, or a `|` or `>` block.
    Text(String),
    /// A list of texts: `- Read` lines, or `[Read, Grep]`.
    List(Vec<String>),
    /// Anything nested deeper, such as `metadata:` with keys of its own.
    Nested,
}

/// A SKILL.md read: its frontmatter's fields, in order, and the Markdown after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontmatter {
    pub fields: Vec<(String, Value)>,
    pub body: String,
}

impl Frontmatter {
    /// Reads a SKILL.md's text. Why it can't, in words for the user: no frontmatter, one that
    /// never ends, a line that is no `key: value`, a key given twice, or a quoted value that
    /// never ends.
    pub fn read(text: &str) -> Result<Self, String> {
        let (yaml, body) = split(text)?;
        let entries = entries(&yaml)?;
        let mut fields: Vec<(String, Value)> = Vec::new();
        for entry in entries {
            if fields.iter().any(|(key, _)| key == entry.key) {
                return Err(format!(
                    "SKILL.md's frontmatter gives `{}` twice",
                    entry.key
                ));
            }
            let value = value(entry.rest, &entry.more)
                .map_err(|problem| format!("SKILL.md's `{}`: {problem}", entry.key))?;
            fields.push((entry.key.to_string(), value));
        }
        Ok(Self { fields, body })
    }

    /// The value of `key`, if the frontmatter gives it.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.fields
            .iter()
            .find(|(each, _)| each == key)
            .map(|(_, value)| value)
    }
}

/// The frontmatter's YAML and the body after it, the body's leading blank lines dropped. A
/// byte-order mark and Windows line ends are read as if they were not there.
///
/// | text                                   | yaml        | body     |
/// | -------------------------------------- | ----------- | -------- |
/// | `---\nname: pdf\n---\n\n# PDF\n`       | `name: pdf\n` | `# PDF\n` |
/// | `\u{feff}---\r\nname: pdf\r\n---\r\n`  | `name: pdf\n` | ``       |
/// | `# PDF`                                | error: no frontmatter      |
/// | `---\nname: pdf\n`                     | error: it never ends       |
fn split(text: &str) -> Result<(String, String), String> {
    let text = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n");
    // The opening line, `---` and nothing else but trailing spaces.
    let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
    if first.trim_end() != "---" {
        return Err(
            "SKILL.md must start with its frontmatter: a line of `---`, its name and \
             description, and another `---`"
                .to_string(),
        );
    }
    // The closing line, found by where each line starts: `at` is the byte it starts at.
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            let body = rest[at + line.len()..].trim_start_matches('\n');
            return Ok((rest[..at].to_string(), body.to_string()));
        }
        at += line.len();
    }
    Err("SKILL.md's frontmatter never ends: close it with a line of `---`".to_string())
}

/// One top-level `key: value` of the frontmatter, with the lines that go on it: indented ones
/// (a block's, a list's, a nested map's) and blank ones (a block's paragraph breaks).
#[derive(Debug)]
struct Entry<'a> {
    key: &'a str,
    /// What follows the `key:` on its own line, `""` when nothing does.
    rest: &'a str,
    more: Vec<&'a str>,
}

/// The frontmatter's entries, in order; its comment lines (`# …`) left out. A line that is no
/// `key: value` is refused, by its line number in the SKILL.md (the frontmatter starts on
/// line 2).
fn entries(yaml: &str) -> Result<Vec<Entry<'_>>, String> {
    let mut entries: Vec<Entry> = Vec::new();
    for (index, line) in yaml.lines().enumerate() {
        let number = index + 2;
        // A blank line, or an indented one, goes on the entry above; blank lines before the
        // first entry are nothing.
        let indented = line.starts_with([' ', '\t']) && !line.trim().is_empty();
        if line.trim().is_empty() || indented {
            match entries.last_mut() {
                Some(entry) => entry.more.push(line),
                None if indented => {
                    return Err(format!(
                        "line {number} of SKILL.md's frontmatter is indented, under no key"
                    ));
                }
                None => {}
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let (key, rest) = key_value(line).ok_or_else(|| {
            format!("line {number} of SKILL.md's frontmatter is no `key: value`: {line}")
        })?;
        entries.push(Entry {
            key,
            rest,
            more: Vec::new(),
        });
    }
    Ok(entries)
}

/// A top-level line's key and what follows it; `None` for a line that is no `key: value`.
///
/// | line                         | key           | rest              |
/// | ---------------------------- | ------------- | ----------------- |
/// | `name: pdf`                  | `name`        | `pdf`             |
/// | `description: Use when: x`   | `description` | `Use when: x`     |
/// | `metadata:`                  | `metadata`    | ``                |
/// | `"name": pdf`                | `name`        | `pdf`             |
/// | `just words`, `a b: c`       | `None`                            |
fn key_value(line: &str) -> Option<(&str, &str)> {
    let (key, rest) = match line.split_once(": ") {
        Some(pair) => pair,
        None => (line.strip_suffix(':')?, ""),
    };
    let key = key.trim().trim_matches(['"', '\'']);
    let named = !key.is_empty() && !key.contains(char::is_whitespace);
    named.then_some((key, rest))
}

/// An entry's value, from what follows its key and the lines that go on it.
///
/// | rest           | more                    | value                          |
/// | -------------- | ----------------------- | ------------------------------ |
/// | `pdf`          |                         | `Text("pdf")`                  |
/// | `"a: b"`       |                         | `Text("a: b")`                 |
/// | `>`            | `  one`, `  two`        | `Text("one two")`              |
/// | `[Read, Grep]` |                         | `List(["Read", "Grep"])`       |
/// | ``             | `  - Read`, `  - Grep`  | `List(["Read", "Grep"])`       |
/// | ``             | `  author: acme`        | `Nested`                       |
/// | ``             |                         | `Text("")`                     |
fn value(rest: &str, more: &[&str]) -> Result<Value, String> {
    let rest = rest.trim();
    match rest.chars().next() {
        Some('|' | '>') => block(rest, more).map(Value::Text),
        Some('"' | '\'') => quoted(&joined(rest, more)).map(Value::Text),
        Some('[') => flow(&joined(rest, more)).map(Value::List),
        Some('{') => Ok(Value::Nested),
        None => Ok(under(more)),
        Some(_) => Ok(Value::Text(fold(
            std::iter::once(rest)
                .chain(more.iter().copied())
                .map(|line| uncommented(line).trim()),
        ))),
    }
}

/// A `|` (literal: its lines as they are) or `>` (folded: its lines joined by spaces, a blank
/// line a line break) block, less the indent its lines share, trimmed. Its indicators
/// (`|-`, `>+`, `|2`) only say how to end it, which trimming makes moot.
///
/// | rest | more                          | text                 |
/// | ---- | ----------------------------- | -------------------- |
/// | `|`  | `  one`, `    two`            | "one\n  two"         |
/// | `>-` | `  one`, `  two`, ``, `  three` | "one two\nthree"   |
fn block(rest: &str, more: &[&str]) -> Result<String, String> {
    let after =
        rest[1..].trim_start_matches(['-', '+', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9']);
    if !uncommented(after).trim().is_empty() {
        return Err("a `|` or `>` block starts on the line after it".to_string());
    }
    // The indent every non-blank line has: "  one", "    two" → 2.
    let indent = more
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    let lines = more.iter().map(|line| line.get(indent..).unwrap_or(""));
    if rest.starts_with('|') {
        return Ok(lines.collect::<Vec<_>>().join("\n").trim().to_string());
    }
    Ok(fold(lines))
}

/// Lines folded as YAML folds them: joined by spaces, each blank line a line break, trimmed.
/// "one", "two", "", "three" → "one two\nthree".
fn fold<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut text = String::new();
    for line in lines {
        if line.trim().is_empty() {
            text.push('\n');
            continue;
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push(' ');
        }
        text.push_str(line);
    }
    text.trim().to_string()
}

/// What follows a key and the lines that go on it, as one line: a quoted value or a `[…]` list
/// may go on over several. `"one`, `  two"` → `"one two"`.
fn joined(rest: &str, more: &[&str]) -> String {
    std::iter::once(rest)
        .chain(more.iter().map(|line| line.trim()))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A quoted value's text, and nothing but a comment after it.
///
/// | text                 | read            |
/// | -------------------- | --------------- |
/// | `"Reads \"PDFs\""`   | `Reads "PDFs"`  |
/// | `"one\ntwo"`         | "one" a line break "two" |
/// | `'it''s'  # note`    | `it's`          |
/// | `"open`              | error           |
/// | `"a" b`              | error           |
fn quoted(text: &str) -> Result<String, String> {
    let (read, after) = unquote(text)?;
    if !uncommented(after).trim().is_empty() {
        return Err(format!("it goes on after its closing quote: {after}"));
    }
    Ok(read)
}

/// The quoted text at the start of `text`, and what follows its closing quote. In double
/// quotes, `\` escapes (`\"`, `\\`, `\n`, `\t`, `\uXXXX`); in single quotes, `''` is a quote.
fn unquote(text: &str) -> Result<(String, &str), String> {
    let mut chars = text.char_indices();
    let quote = chars.next().map(|(_, quote)| quote);
    let mut read = String::new();
    while let Some((at, c)) = chars.next() {
        match (quote, c) {
            (Some('"'), '\\') => read.push(escaped(&mut chars)),
            (Some('\''), '\'') if text[at + 1..].starts_with('\'') => {
                chars.next();
                read.push('\'');
            }
            (Some(quote), c) if c == quote => return Ok((read, &text[at + 1..])),
            (_, c) => read.push(c),
        }
    }
    Err("its quotes never close".to_string())
}

/// The character a `\` escape in double quotes stands for, its letters taken from `chars`; an
/// escape YAML has that skills never write (`\x41`, `\N`) is kept as its letter.
fn escaped(chars: &mut std::str::CharIndices) -> char {
    match chars.next().map(|(_, c)| c) {
        Some('n') => '\n',
        Some('t') => '\t',
        Some('u') => {
            let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
            u32::from_str_radix(&hex, 16)
                .ok()
                .and_then(char::from_u32)
                .unwrap_or(char::REPLACEMENT_CHARACTER)
        }
        Some(other) => other,
        None => '\\',
    }
}

/// A `[a, "b, c"]` list's texts, each unquoted when quoted: `["a", "b, c"]`. Commas inside quotes
/// are text.
fn flow(text: &str) -> Result<Vec<String>, String> {
    let inner = uncommented(text)
        .trim()
        .strip_prefix('[')
        .and_then(|text| text.strip_suffix(']'))
        .ok_or("a `[…]` list never closes")?;
    let mut items = Vec::new();
    let mut rest = inner.trim_start();
    while !rest.is_empty() {
        let (item, after) = if rest.starts_with(['"', '\'']) {
            let (item, after) = unquote(rest)?;
            (item, after.trim_start())
        } else {
            let end = rest.find(',').unwrap_or(rest.len());
            (rest[..end].trim().to_string(), &rest[end..])
        };
        items.push(item);
        rest = after.strip_prefix(',').unwrap_or(after).trim_start();
    }
    Ok(items)
}

/// What a key with nothing after it holds: the `- item` lines under it as a list, anything
/// else under it as nested, and nothing as empty text.
fn under(more: &[&str]) -> Value {
    let lines: Vec<&str> = more
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    if lines.is_empty() {
        return Value::Text(String::new());
    }
    let items: Option<Vec<String>> = lines
        .iter()
        .map(|line| {
            let item = line.strip_prefix('-')?.trim();
            Some(quoted(item).unwrap_or_else(|_| uncommented(item).trim().to_string()))
        })
        .collect();
    items.map_or(Value::Nested, Value::List)
}

/// A line up to its comment, which starts at a `#` after a space: "pdf  # the name" → "pdf  ".
/// A `#` inside a word ("C#") is text.
fn uncommented(line: &str) -> &str {
    if line.starts_with('#') {
        return "";
    }
    line.find(" #").map_or(line, |at| &line[..at])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Frontmatter {
        Frontmatter::read(text).unwrap()
    }

    fn text(value: &str) -> Value {
        Value::Text(value.to_string())
    }

    #[test]
    fn splits_the_frontmatter_from_the_body() {
        let skill = read("---\nname: pdf\ndescription: Reads PDFs.\n---\n\n# PDF\n\nSteps.\n");

        assert_eq!(skill.get("name"), Some(&text("pdf")));
        assert_eq!(skill.get("description"), Some(&text("Reads PDFs.")));
        assert_eq!(skill.body, "# PDF\n\nSteps.\n");
        assert_eq!(skill.get("license"), None);
    }

    #[test]
    fn reads_a_file_from_windows_as_any_other() {
        let skill = read("\u{feff}---\r\nname: pdf\r\n---\r\nSteps.\r\n");

        assert_eq!(skill.get("name"), Some(&text("pdf")));
        assert_eq!(skill.body, "Steps.\n");
    }

    #[test]
    fn refuses_a_file_without_a_whole_frontmatter() {
        let problem = |text: &str| Frontmatter::read(text).unwrap_err();

        assert!(problem("# PDF\n").starts_with("SKILL.md must start with its frontmatter"));
        assert!(problem("---\nname: pdf\n").contains("never ends"));
        assert!(problem("---\nname pdf\n---\n").contains("line 2"));
        assert!(problem("---\n  name: pdf\n---\n").contains("under no key"));
        assert!(problem("---\nname: a\nname: b\n---\n").contains("`name` twice"));
        assert!(problem("---\nname: \"pdf\n---\n").contains("never close"));
    }

    #[test]
    fn reads_plain_and_quoted_values() {
        let skill = read(
            "---\n\
             a: Use when: the user asks  # a comment\n\
             b: \"Reads \\\"PDFs\\\"\\n and forms\"\n\
             c: 'it''s'\n\
             d: \"caf\\u00e9\" # a comment\n\
             e: C# and F#\n\
             f:\n\
             ---\n",
        );

        assert_eq!(skill.get("a"), Some(&text("Use when: the user asks")));
        assert_eq!(skill.get("b"), Some(&text("Reads \"PDFs\"\n and forms")));
        assert_eq!(skill.get("c"), Some(&text("it's")));
        assert_eq!(skill.get("d"), Some(&text("café")));
        assert_eq!(skill.get("e"), Some(&text("C# and F#")));
        assert_eq!(skill.get("f"), Some(&text("")));
        assert!(Frontmatter::read("---\na: \"x\" y\n---\n").is_err());
    }

    #[test]
    fn folds_values_over_several_lines() {
        let skill = read(
            "---\n\
             plain: Lays out a carousel\n  in the org's brand.\n\
             folded: >-\n  One line,\n  the same line.\n\n  Another.\n\
             literal: |\n  Step 1\n    indented\n  Step 2\n\
             quoted: \"One\n  and two\"\n\
             ---\n",
        );

        assert_eq!(
            skill.get("plain"),
            Some(&text("Lays out a carousel in the org's brand."))
        );
        assert_eq!(
            skill.get("folded"),
            Some(&text("One line, the same line.\nAnother."))
        );
        assert_eq!(
            skill.get("literal"),
            Some(&text("Step 1\n  indented\nStep 2"))
        );
        assert_eq!(skill.get("quoted"), Some(&text("One and two")));
    }

    #[test]
    fn reads_lists_and_keeps_nested_maps_unread() {
        let skill = read(
            "---\n\
             flow: [Read, \"Bash(git add, commit)\", 'Grep']\n\
             listed:\n  - Read\n  - \"Bash(python *)\"  # to run its scripts\n\
             metadata:\n  author: acme\n  version: \"1.0\"\n\
             inline: { author: acme }\n\
             ---\n",
        );
        let list =
            |items: &[&str]| Value::List(items.iter().map(|item| item.to_string()).collect());

        assert_eq!(
            skill.get("flow"),
            Some(&list(&["Read", "Bash(git add, commit)", "Grep"]))
        );
        assert_eq!(
            skill.get("listed"),
            Some(&list(&["Read", "Bash(python *)"]))
        );
        assert_eq!(skill.get("metadata"), Some(&Value::Nested));
        assert_eq!(skill.get("inline"), Some(&Value::Nested));
    }

    #[test]
    fn skips_comment_lines_and_blank_lines() {
        let skill =
            read("---\n\n# who it is\nname: pdf\n\n# what it does\ndescription: Reads.\n---\n");

        assert_eq!(skill.fields.len(), 2);
        assert_eq!(skill.get("description"), Some(&text("Reads.")));
    }
}
