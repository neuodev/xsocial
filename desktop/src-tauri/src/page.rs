//! The web page the user has open in Chrome, sent by the extension's panel with each chat
//! message, for the Xsocial agent to read and search: to answer a question about it, or to
//! update the app from it (add the people it lists as leads, note what a lead's profile says).
//!
//! A page is megabytes of HTML, far too much to hand Claude whole, so the app keeps it and the
//! agent reads it a little at a time through the page tools (src/mcp.rs), each answer capped:
//!
//! - its outline ([`outline`]): its address, title, sizes and first lines;
//! - its text ([`text`]), as Chrome laid it out (`innerText`), in numbered lines;
//! - a regular expression over its text, its links or its HTML ([`grep`]);
//! - its links ([`links`]), each its text and its address;
//! - its HTML between two positions ([`html`]), e.g. around what a search found.
//!
//! Only the last [`KEPT`] pages are kept, in memory: a page belongs to the message it came with,
//! and the agent reads it while it answers that message.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use regex::{Regex, RegexBuilder};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::new_id;

/// How many pages are kept: the latest few messages', which is all a chat reads.
pub const KEPT: usize = 10;

/// The longest line shown, in characters; a longer one is cut, ending in "…". A post's text is
/// one line however long it is, so this is generous.
pub const MAX_LINE_CHARS: usize = 2_000;

/// The most characters any one answer holds, so no search fills Claude's context: about 5,000
/// tokens.
pub const MAX_ANSWER_CHARS: usize = 20_000;

/// The most lines [`text`] shows at once, and how many when not told.
pub const MAX_LINES: usize = 500;
pub const LINES: usize = 150;

/// The most matches [`grep`] shows, and how many when not told.
pub const MAX_MATCHES: usize = 100;
pub const MATCHES: usize = 20;

/// The most links [`links`] shows at once, and how many when not told.
pub const MAX_LINKS: usize = 500;
pub const LINKS: usize = 100;

/// The most HTML [`html`] shows at once, and how much when not told, in bytes.
pub const MAX_HTML: usize = 20_000;
pub const HTML: usize = 4_000;

/// How many lines the outline starts with.
const START_LINES: usize = 40;

/// A page as the panel sends it (extension/src/page.ts).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Page {
    /// "https://www.linkedin.com/in/jane-doe/".
    pub url: String,
    /// "Jane Doe | LinkedIn".
    pub title: String,
    /// All of it, as rendered: `document.documentElement.outerHTML`.
    pub html: String,
    /// What it shows, as Chrome lays it out, one line per block: `document.body.innerText`.
    pub text: String,
    /// Every link on it, its address made absolute by Chrome.
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Link {
    /// What it shows, "Jane Doe"; empty for an icon.
    pub text: String,
    /// "https://www.linkedin.com/in/jane-doe/".
    pub href: String,
}

/// A page as the agent reads it, under the id it is given by: its text in lines, and its links
/// once each, both tidied ([`lines`], [`tidy_links`]).
#[derive(Debug)]
pub struct Kept {
    pub id: String,
    pub url: String,
    pub title: String,
    pub html: String,
    pub lines: Vec<String>,
    pub links: Vec<Link>,
}

impl Kept {
    fn new(id: String, page: Page) -> Self {
        Self {
            id,
            lines: lines(&page.text),
            links: tidy_links(page.links),
            url: page.url,
            title: page.title,
            html: page.html,
        }
    }
}

/// A page's text as lines worth reading: each line's spaces collapsed, blank lines dropped, and a
/// line the same as the one before dropped too, as LinkedIn writes many names twice (once to
/// show, once for screen readers).
///
/// | text                                              | lines                             |
/// | ------------------------------------------------- | --------------------------------- |
/// | `"Jane Doe\nJane Doe\n\n  Founder at\tAcme \n"`   | `["Jane Doe", "Founder at Acme"]` |
/// | `"Like\nComment\nLike"`                           | `["Like", "Comment", "Like"]`     |
/// | `""`, `"\n \n"`                                   | `[]`                              |
pub fn lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    lines.dedup();
    lines
}

/// A page's links as worth reading: each text's spaces collapsed, each link once (the same text
/// and address), in the order they appear, leaving out those that go nowhere (no address, or a
/// `javascript:` one).
///
/// | links                                                      | kept                        |
/// | ---------------------------------------------------------- | --------------------------- |
/// | `(" Jane\n Doe ", "/in/jane")`, `("Jane Doe", "/in/jane")` | `("Jane Doe", "/in/jane")`  |
/// | `("Jane", "/in/jane")`, `("", "/in/jane")`                 | both: an icon to the same   |
/// | `("Menu", "javascript:void(0)")`, `("Top", "")`            | none                        |
pub fn tidy_links(links: Vec<Link>) -> Vec<Link> {
    let mut seen = HashSet::new();
    links
        .into_iter()
        .map(|link| Link {
            text: link.text.split_whitespace().collect::<Vec<_>>().join(" "),
            href: link.href.trim().to_string(),
        })
        .filter(|link| !link.href.is_empty() && !link.href.starts_with("javascript:"))
        .filter(|link| seen.insert(link.clone()))
        .collect()
}

/// The pages kept, the latest last.
#[derive(Default)]
pub struct Pages {
    kept: Mutex<VecDeque<Arc<Kept>>>,
}

impl Pages {
    /// Keeps a page, under a new id, forgetting the oldest past [`KEPT`].
    pub fn keep(&self, page: Page) -> Arc<Kept> {
        let kept = Arc::new(Kept::new(new_id(), page));
        let mut pages = self.pages();
        pages.push_back(kept.clone());
        while pages.len() > KEPT {
            pages.pop_front();
        }
        kept
    }

    /// The page kept under this id; `None` when there is none, or it was forgotten.
    pub fn get(&self, id: &str) -> Option<Arc<Kept>> {
        self.pages().iter().find(|page| page.id == id).cloned()
    }

    fn pages(&self) -> MutexGuard<'_, VecDeque<Arc<Kept>>> {
        // A thread that panicked holding the lock leaves the pages as they were; still usable.
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the agent is told after a message a page came with: that it can read the page, and by
/// which id, in the user's voice as the message is.
///
///   "(The page I have open in Chrome: \"Jane Doe | LinkedIn\", https://www.linkedin.com/in/jane/;
///   read it with the page tools, page id 0b5c….)"
pub fn mention(page: &Kept) -> String {
    format!(
        "(The page I have open in Chrome: \"{}\", {}; read it with the page tools, page id {}.)",
        page.title, page.url, page.id
    )
}

/// What a page is, at a glance, to decide how to read it.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Outline {
    pub url: String,
    pub title: String,
    /// How many lines of text it has (read_page_text).
    pub lines: usize,
    /// How many links it has (list_page_links).
    pub links: usize,
    /// How long its HTML is, in bytes (read_page_html).
    pub html_length: usize,
    /// Its first lines, numbered: "1: Jane Doe\n2: Founder at Acme".
    pub start: String,
}

/// A page's outline: its address, title and sizes, and its first [`START_LINES`] lines.
pub fn outline(page: &Kept) -> Outline {
    let start = fit(numbered(&page.lines, 0, START_LINES));
    Outline {
        url: page.url.clone(),
        title: page.title.clone(),
        lines: page.lines.len(),
        links: page.links.len(),
        html_length: page.html.len(),
        start: start.text,
    }
}

/// Some lines of a page's text.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TextPart {
    /// The first line shown and the last, counted from 1; read on from `to + 1`.
    pub from: usize,
    pub to: usize,
    /// How many lines the text has.
    pub total: usize,
    /// The lines, numbered: "41: Experience\n42: Founder · Acme".
    pub text: String,
}

/// `limit` lines of a page's text from line `from` (counted from 1), fewer when they would pass
/// [`MAX_ANSWER_CHARS`]. Refused past the last line.
///
/// For a page of 300 lines: from 1, 150 lines → lines 1 to 150; from 280 → 280 to 300; from 301
/// → refused, "the page's text has 300 lines".
pub fn text(page: &Kept, from: usize, limit: usize) -> Result<TextPart, String> {
    let total = page.lines.len();
    let from = from.max(1);
    if from > total {
        return Err(format!("the page's text has {total} lines"));
    }
    let shown = fit(numbered(&page.lines, from - 1, limit.clamp(1, MAX_LINES)));
    Ok(TextPart {
        from,
        to: from - 1 + shown.count,
        total,
        text: shown.text,
    })
}

// The lines from index `start`, at most `count`, each "n: line", numbered from 1.
fn numbered(lines: &[String], start: usize, count: usize) -> Vec<String> {
    lines
        .iter()
        .enumerate()
        .skip(start)
        .take(count)
        .map(|(index, line)| format!("{}: {}", index + 1, cut(line)))
        .collect()
}

/// Some links of a page.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LinksPart {
    /// The first link shown and the last, counted from 1; read on from `to + 1`.
    pub from: usize,
    pub to: usize,
    /// How many links the page has.
    pub total: usize,
    /// The links, numbered, each its text and its address: "3. Jane Doe → https://…/in/jane/".
    pub links: String,
}

/// `limit` of a page's links from link `from` (counted from 1), fewer when they would pass
/// [`MAX_ANSWER_CHARS`]; none for a page without links. Refused past the last link.
pub fn links(page: &Kept, from: usize, limit: usize) -> Result<LinksPart, String> {
    let total = page.links.len();
    let from = from.max(1);
    if total > 0 && from > total {
        return Err(format!("the page has {total} links"));
    }
    let shown = fit(page
        .links
        .iter()
        .enumerate()
        .skip(from - 1)
        .take(limit.clamp(1, MAX_LINKS))
        .map(|(index, link)| link_line(index, link))
        .collect());
    Ok(LinksPart {
        from,
        to: from - 1 + shown.count,
        total,
        links: shown.text,
    })
}

// "3. Jane Doe → https://…", numbered from 1; an icon's link, which shows no text, "3. → https://…".
fn link_line(index: usize, link: &Link) -> String {
    let text = cut(&link.text);
    let gap = if text.is_empty() { "" } else { " " };
    format!("{}. {text}{gap}→ {}", index + 1, link.href)
}

/// Part of a page's HTML.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HtmlPart {
    /// Where it starts and ends, in bytes; read on from `to`.
    pub from: usize,
    pub to: usize,
    /// How long the whole HTML is.
    pub total: usize,
    pub html: String,
}

/// `length` bytes of a page's HTML from position `from`, at most [`MAX_HTML`], moved out to the
/// nearest whole characters, so a letter is never cut in two. Refused past the end.
///
/// For HTML of 10,000 bytes: from 0, 4,000 bytes → 0 to 4,000; from 9,000 → 9,000 to 10,000;
/// from 10,000 → refused, "the page's HTML is 10000 bytes long".
pub fn html(page: &Kept, from: usize, length: usize) -> Result<HtmlPart, String> {
    let total = page.html.len();
    if from >= total {
        return Err(format!("the page's HTML is {total} bytes long"));
    }
    let start = page.html.floor_char_boundary(from);
    let end = page
        .html
        .ceil_char_boundary(from.saturating_add(length.clamp(1, MAX_HTML)).min(total));
    Ok(HtmlPart {
        from: start,
        to: end,
        total,
        html: page.html.get(start..end).unwrap_or_default().to_string(),
    })
}

/// What [`grep`] searches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Within {
    /// The text, line by line.
    Text,
    /// Each link's text and address.
    Links,
    /// The HTML, all of it, tags, attributes and the data in its scripts included.
    Html,
}

impl Within {
    /// How much context a search shows around each match when not told: two lines of text
    /// either side, or 150 bytes of HTML, about a tag and its attributes; none for a link.
    pub fn context(self) -> usize {
        match self {
            Self::Text => 2,
            Self::Links => 0,
            Self::Html => 150,
        }
    }
}

/// A search of a page.
pub struct Search<'a> {
    /// A regular expression (Rust's syntax, like JavaScript's without lookaround):
    /// "(?i)founder|ceo", "linkedin\\.com/in/[^\"?]+".
    pub pattern: &'a str,
    pub within: Within,
    /// Whether "Acme" misses "ACME".
    pub case_sensitive: bool,
    /// Around each match: for text, how many lines before and after it; for HTML, how many bytes.
    /// Links show each match alone.
    pub context: usize,
    /// How many matches to show.
    pub limit: usize,
}

/// What a search found.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// How many matches the page has: lines of text, links, or places in its HTML.
    pub matches: usize,
    /// How many of them are shown: the first, up to the limit, fewer when they would pass the
    /// answer's size. In HTML, a match inside the one before's context shows in it.
    pub shown: usize,
    /// Text: the lines, numbered, a match's "12: …", its context's "11- …", "--" between
    /// passages. Links: as list_page_links shows them. HTML: each passage after its position,
    /// for read_page_html, its spaces collapsed: "@48120: <a href=\"…\">Jane Doe</a>".
    pub found: String,
}

/// The most bytes of HTML around a match.
pub const MAX_HTML_CONTEXT: usize = 1_000;

/// The most lines of text around a match.
pub const MAX_LINE_CONTEXT: usize = 10;

/// Searches a page with a regular expression. Refused for one that is not valid.
///
/// For the lines "1: Jane Doe", "2: Founder at Acme", "3: Paris", "4: About", "5: Acme builds…":
///
/// | pattern | context | found                                                    |
/// | ------- | ------- | -------------------------------------------------------- |
/// | `acme`  | 0       | `2: Founder at Acme\n--\n5: Acme builds…`                |
/// | `acme`  | 1       | `1- Jane Doe\n2: Founder at Acme\n3- Paris\n4- About\n5: Acme builds…` (the passages meet, so merge) |
pub fn grep(page: &Kept, search: &Search) -> Result<Found, String> {
    let pattern = RegexBuilder::new(search.pattern)
        .case_insensitive(!search.case_sensitive)
        .build()
        .map_err(|error| format!("not a valid regular expression: {error}"))?;
    let limit = search.limit.clamp(1, MAX_MATCHES);
    Ok(match search.within {
        Within::Text => grep_text(
            &page.lines,
            &pattern,
            search.context.min(MAX_LINE_CONTEXT),
            limit,
        ),
        Within::Links => grep_links(&page.links, &pattern, limit),
        Within::Html => grep_html(
            &page.html,
            &pattern,
            search.context.min(MAX_HTML_CONTEXT),
            limit,
        ),
    })
}

// The matching lines, each with `context` lines around it; passages that overlap or meet merge
// into one, and "--" goes between the others.
fn grep_text(lines: &[String], pattern: &Regex, context: usize, limit: usize) -> Found {
    let hits: Vec<usize> = (0..lines.len())
        .filter(|&index| lines.get(index).is_some_and(|line| pattern.is_match(line)))
        .collect();
    let shown_hits: HashSet<usize> = hits.iter().take(limit).copied().collect();
    let passages = merge(hits.iter().take(limit).map(|&index| {
        let last = (index + context).min(lines.len().saturating_sub(1));
        (index.saturating_sub(context), last)
    }));
    let items: Vec<(bool, String)> = passages
        .iter()
        .enumerate()
        .flat_map(|(nth, &(first, last))| {
            let gap = (nth > 0).then(|| (false, "--".to_string()));
            let passage = (first..=last).filter_map(|index| {
                let line = lines.get(index)?;
                let hit = shown_hits.contains(&index);
                let mark = if hit { ':' } else { '-' };
                Some((hit, format!("{}{mark} {}", index + 1, cut(line))))
            });
            gap.into_iter().chain(passage)
        })
        .collect();
    let (texts, hit_flags): (Vec<String>, Vec<bool>) =
        items.into_iter().map(|(hit, text)| (text, hit)).unzip();
    let shown = fit(texts);
    Found {
        matches: hits.len(),
        shown: hit_flags
            .iter()
            .take(shown.count)
            .filter(|&&hit| hit)
            .count(),
        found: shown.text,
    }
}

/// Ranges of line indices, in order, with those that overlap or meet merged.
///
/// | ranges                     | merged             |
/// | -------------------------- | ------------------ |
/// | `(0, 2)`, `(1, 3)`         | `(0, 3)`           |
/// | `(0, 2)`, `(3, 4)`         | `(0, 4)`: they meet |
/// | `(0, 1)`, `(4, 5)`         | both, apart        |
fn merge(ranges: impl Iterator<Item = (usize, usize)>) -> Vec<(usize, usize)> {
    ranges.fold(
        Vec::new(),
        |mut merged: Vec<(usize, usize)>, (first, last)| {
            match merged.last_mut() {
                Some(previous) if first <= previous.1 + 1 => previous.1 = previous.1.max(last),
                _ => merged.push((first, last)),
            }
            merged
        },
    )
}

// The links whose text or address matches, numbered as list_page_links numbers them.
fn grep_links(links: &[Link], pattern: &Regex, limit: usize) -> Found {
    let hits: Vec<String> = links
        .iter()
        .enumerate()
        .filter(|(_, link)| pattern.is_match(&link.text) || pattern.is_match(&link.href))
        .map(|(index, link)| link_line(index, link))
        .collect();
    let matches = hits.len();
    let shown = fit(hits.into_iter().take(limit).collect());
    Found {
        matches,
        shown: shown.count,
        found: shown.text,
    }
}

// Each place the HTML matches, with `context` bytes either side, after its position; a match
// inside the passage before shows in it rather than again.
fn grep_html(html: &str, pattern: &Regex, context: usize, limit: usize) -> Found {
    let mut matches = 0;
    let mut covered = 0;
    let mut passages = Vec::new();
    for found in pattern.find_iter(html) {
        matches += 1;
        if passages.len() >= limit || (found.start() < covered && !passages.is_empty()) {
            continue;
        }
        let start = html.floor_char_boundary(found.start().saturating_sub(context));
        let end = html.ceil_char_boundary(found.end().saturating_add(context).min(html.len()));
        covered = end;
        let passage = html.get(start..end).unwrap_or_default();
        passages.push(format!("@{start}: {}", squeeze(passage)));
    }
    let shown = fit(passages);
    Found {
        matches,
        shown: shown.count,
        found: shown.text,
    }
}

/// Lines joined, as many as fit in [`MAX_ANSWER_CHARS`] (at least the first, so an answer is
/// never empty while there is something to show), and how many that is.
struct Fitted {
    text: String,
    count: usize,
}

fn fit(lines: Vec<String>) -> Fitted {
    let mut text = String::new();
    let mut count = 0;
    for line in lines {
        let size = text.len() + 1 + line.len();
        if count > 0 && size > MAX_ANSWER_CHARS {
            break;
        }
        if count > 0 {
            text.push('\n');
        }
        text.push_str(&line);
        count += 1;
    }
    Fitted { text, count }
}

/// A line cut to [`MAX_LINE_CHARS`] characters, ending in "…" when it was longer.
fn cut(line: &str) -> String {
    match line.char_indices().nth(MAX_LINE_CHARS) {
        Some((end, _)) => format!("{}…", line.get(..end).unwrap_or_default()),
        None => line.to_string(),
    }
}

/// Every run of spaces, tabs and line breaks as one space: `"<a\n    href>"` → `"<a href>"`.
fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(text: &str, href: &str) -> Link {
        Link {
            text: text.to_string(),
            href: href.to_string(),
        }
    }

    // A profile page, its text laid out as Chrome would.
    fn profile() -> Page {
        Page {
            url: "https://www.linkedin.com/in/jane-doe/".to_string(),
            title: "Jane Doe | LinkedIn".to_string(),
            html: r#"<html><body><h1>Jane Doe</h1>
                <p>Founder at <a href="/company/acme/">Acme</a></p>
                <p>Paris</p><h2>About</h2><p>Acme builds rockets.</p></body></html>"#
                .to_string(),
            text: "Jane Doe\nJane Doe\nFounder at Acme\n\nParis\nAbout\nAcme builds rockets."
                .to_string(),
            links: vec![
                link("Acme", "https://www.linkedin.com/company/acme/"),
                link("Acme", "https://www.linkedin.com/company/acme/"),
                link("", "https://www.linkedin.com/in/jane-doe/overlay/photo/"),
                link("More", "javascript:void(0)"),
            ],
        }
    }

    fn kept() -> Arc<Kept> {
        Pages::default().keep(profile())
    }

    fn search(pattern: &str, within: Within, context: usize) -> Search<'_> {
        Search {
            pattern,
            within,
            case_sensitive: false,
            context,
            limit: MATCHES,
        }
    }

    #[test]
    fn tidies_the_text_into_lines_worth_reading() {
        assert_eq!(
            lines("Jane Doe\nJane Doe\n\n  Founder at\tAcme \n"),
            ["Jane Doe", "Founder at Acme"]
        );
        assert_eq!(lines("Like\nComment\nLike"), ["Like", "Comment", "Like"]);
        assert!(lines("\n \n").is_empty());
    }

    #[test]
    fn keeps_each_link_once_and_only_those_that_go_somewhere() {
        let tidied = tidy_links(vec![
            link(" Jane\n Doe ", "/in/jane"),
            link("Jane Doe", "/in/jane"),
            link("", "/in/jane"),
            link("Menu", "javascript:void(0)"),
            link("Top", " "),
        ]);

        assert_eq!(tidied, [link("Jane Doe", "/in/jane"), link("", "/in/jane")]);
    }

    #[test]
    fn keeps_the_latest_pages_and_forgets_the_oldest() {
        let pages = Pages::default();
        let first = pages.keep(profile());
        let rest: Vec<Arc<Kept>> = (0..KEPT).map(|_| pages.keep(profile())).collect();

        assert!(pages.get(&first.id).is_none());
        assert!(rest.iter().all(|page| pages.get(&page.id).is_some()));
        assert!(pages.get("nope").is_none());
    }

    #[test]
    fn tells_the_agent_which_page_it_can_read() {
        let page = kept();

        assert_eq!(
            mention(&page),
            format!(
                "(The page I have open in Chrome: \"Jane Doe | LinkedIn\", \
                 https://www.linkedin.com/in/jane-doe/; read it with the page tools, page id {}.)",
                page.id
            )
        );
    }

    #[test]
    fn outlines_a_page() {
        let found = outline(&kept());

        assert_eq!(found.title, "Jane Doe | LinkedIn");
        assert_eq!((found.lines, found.links), (5, 2));
        assert!(found.start.starts_with("1: Jane Doe\n2: Founder at Acme\n"));
    }

    #[test]
    fn reads_the_text_in_numbered_parts() {
        let page = kept();

        let first = text(&page, 1, 2).unwrap();
        let rest = text(&page, 4, LINES).unwrap();

        assert_eq!(
            first,
            TextPart {
                from: 1,
                to: 2,
                total: 5,
                text: "1: Jane Doe\n2: Founder at Acme".to_string(),
            }
        );
        assert_eq!((rest.from, rest.to), (4, 5));
        assert_eq!(
            text(&page, 6, 1).unwrap_err(),
            "the page's text has 5 lines"
        );
    }

    #[test]
    fn stops_a_part_before_it_fills_the_answer() {
        let long = "x".repeat(MAX_LINE_CHARS + 10);
        let page = Pages::default().keep(Page {
            text: vec![long; 20].join("\n- \n"),
            ..profile()
        });

        let part = text(&page, 1, MAX_LINES).unwrap();

        // Each long line cut to 2,000 characters and an ellipsis: nine fit in 20,000, with the
        // "-" lines between them, and the tenth would not.
        assert_eq!((part.to, part.total), (18, 39));
        assert!(part.text.len() <= MAX_ANSWER_CHARS);
        assert!(
            part.text
                .starts_with(&format!("1: {}…\n", "x".repeat(MAX_LINE_CHARS)))
        );
    }

    #[test]
    fn lists_the_links_numbered() {
        let part = links(&kept(), 1, LINKS).unwrap();

        assert_eq!(
            part.links,
            "1. Acme → https://www.linkedin.com/company/acme/\n\
             2. → https://www.linkedin.com/in/jane-doe/overlay/photo/"
        );
        assert_eq!((part.to, part.total), (2, 2));
        assert!(links(&kept(), 3, LINKS).is_err());
    }

    #[test]
    fn greps_the_text_merging_passages_that_meet() {
        let page = kept();

        let alone = grep(&page, &search("acme", Within::Text, 0)).unwrap();
        let around = grep(&page, &search("acme", Within::Text, 1)).unwrap();

        assert_eq!(
            alone.found,
            "2: Founder at Acme\n--\n5: Acme builds rockets."
        );
        assert_eq!((alone.matches, alone.shown), (2, 2));
        assert_eq!(
            around.found,
            "1- Jane Doe\n2: Founder at Acme\n3- Paris\n4- About\n5: Acme builds rockets."
        );
    }

    #[test]
    fn shows_only_as_many_matches_as_asked_but_counts_them_all() {
        let found = grep(
            &kept(),
            &Search {
                limit: 1,
                ..search("a", Within::Text, 0)
            },
        )
        .unwrap();

        assert_eq!((found.matches, found.shown), (5, 1));
        assert_eq!(found.found, "1: Jane Doe");
    }

    #[test]
    fn greps_the_links_by_their_text_or_address() {
        let found = grep(&kept(), &search("photo", Within::Links, 0)).unwrap();

        assert_eq!(
            found.found,
            "2. → https://www.linkedin.com/in/jane-doe/overlay/photo/"
        );
    }

    #[test]
    fn greps_the_html_showing_each_place_with_its_position() {
        let page = kept();

        let found = grep(&page, &search(r#"href="[^"]+""#, Within::Html, 5)).unwrap();

        let position = page.html.find("href").unwrap() - 5;
        assert_eq!(
            found.found,
            format!(r#"@{position}: t <a href="/company/acme/">Acme"#)
        );
        // Read from the position the search gave.
        let read = html(&page, position, 12).unwrap();
        assert_eq!(read.html, "t <a href=\"/");
    }

    #[test]
    fn shows_a_match_inside_the_passage_before_in_it() {
        let found = grep(&kept(), &search("acme", Within::Html, 40)).unwrap();

        // "/company/acme/" and its link's text "Acme" are 2 bytes apart; "Acme builds" is far.
        assert_eq!((found.matches, found.shown), (3, 2));
    }

    #[test]
    fn matches_case_only_when_asked() {
        let exact = Search {
            case_sensitive: true,
            ..search("ACME", Within::Text, 0)
        };

        assert_eq!(grep(&kept(), &exact).unwrap().matches, 0);
    }

    #[test]
    fn refuses_a_pattern_that_is_not_valid() {
        let error = grep(&kept(), &search("(acme", Within::Text, 0)).unwrap_err();

        assert!(
            error.starts_with("not a valid regular expression"),
            "{error}"
        );
    }

    #[test]
    fn reads_the_html_without_cutting_a_letter_in_two() {
        let page = Pages::default().keep(Page {
            html: "<p>café</p>".to_string(),
            ..profile()
        });

        // "é" is bytes 6 and 7: a part ending inside it ends after it instead.
        let part = html(&page, 0, 7).unwrap();
        let from_inside = html(&page, 7, 100).unwrap();

        assert_eq!(part.html, "<p>café");
        assert_eq!(from_inside.html, "é</p>");
        assert_eq!(
            html(&page, 12, 1).unwrap_err(),
            "the page's HTML is 12 bytes long"
        );
    }

    #[test]
    fn cuts_a_long_line_by_characters() {
        let arabic = "ع".repeat(MAX_LINE_CHARS + 1);

        assert_eq!(cut(&arabic), format!("{}…", "ع".repeat(MAX_LINE_CHARS)));
        assert_eq!(cut("short"), "short");
    }
}
