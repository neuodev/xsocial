//! A web page read into what a link ref keeps (docs/content.md, §4.2): what it names itself
//! (its title, site, picture and the line it describes itself in, from its `<meta>` tags, as a
//! link preview reads them) and its readable text, to read again later. Pure: the page is
//! fetched elsewhere (state/refs.rs) and handed in, so this is tested without a network.

use std::sync::LazyLock;

use regex::Regex;
use url::Url;

use crate::knowledge::{markdown, title};
use crate::models::refs::NewLink;

/// The most characters of a page kept, as the API keeps (api/src/refs.rs).
pub const MAX_PAGE: usize = 500_000;

/// The least text worth keeping, in characters other than spaces: less is usually a page that
/// shows itself with JavaScript, or only to those signed in.
const MIN_TEXT: usize = 200;

/// The longest title, site, picture or description, in characters, as the API keeps.
const MAX_LINE: usize = 2048;

/// A `<meta …>` tag.
static META: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<meta\s[^>]*>").expect("a valid pattern"));

/// One of a tag's attributes, `name="value"` or `name='value'`.
static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)([a-z][a-z0-9:_-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')"#)
        .expect("a valid pattern")
});

/// What the page at `url` names itself and says, by its type (`content_type`, as the site gave
/// it), with no note:
///
/// | type                 | title, site, picture, description           | page                  |
/// | -------------------- | ------------------------------------------- | --------------------- |
/// | `text/html`          | its `og:` tags, else `<title>` and `description`; the site its host | its text, as Markdown |
/// | `text/plain`         | none; the site its host                     | the text              |
/// | anything else (PDF)  | none; the site its host                     | none                  |
///
/// A page with less than 200 characters of text keeps none (it shows itself with JavaScript, or
/// only to those signed in), and one longer than 500,000 is cut there.
pub fn read_link(url: &Url, content_type: &str, body: &[u8]) -> NewLink {
    let kind = content_type
        .split(';')
        .next()
        .map(|kind| kind.trim().to_ascii_lowercase());
    let site = url
        .host_str()
        .map(|host| host.trim_start_matches("www.").to_string());
    let bare = NewLink {
        url: url.to_string(),
        title: None,
        site: site.clone(),
        image_url: None,
        description: None,
        page: None,
        note: None,
    };
    match kind.as_deref() {
        Some("text/html" | "application/xhtml+xml") => {
            let html = String::from_utf8_lossy(body);
            let tags = metas(&html);
            let meta = |keys: &[&str]| -> Option<String> {
                keys.iter()
                    .find_map(|key| tags.iter().find(|(name, _)| name == key))
                    .map(|(_, content)| content.clone())
                    .and_then(line)
            };
            NewLink {
                title: meta(&["og:title", "twitter:title"]).or_else(|| title(&html).and_then(line)),
                site: meta(&["og:site_name"]).or(site),
                image_url: meta(&["og:image", "og:image:url", "twitter:image"])
                    .and_then(|image| url.join(&image).ok())
                    .filter(|image| matches!(image.scheme(), "http" | "https"))
                    .map(String::from)
                    .and_then(line),
                description: meta(&["og:description", "description", "twitter:description"]),
                page: markdown(&html).ok().and_then(kept),
                ..bare
            }
        }
        Some("text/plain" | "text/markdown") => NewLink {
            page: kept(String::from_utf8_lossy(body).into_owned()),
            ..bare
        },
        _ => bare,
    }
}

/// The `<meta>` tags of `html`, as (its `property` or `name`, lower-cased; its `content`, its
/// entities decoded), in order; those with neither left out.
///
/// | tag                                                      | pair                         |
/// | -------------------------------------------------------- | ---------------------------- |
/// | `<meta property="og:title" content="Hiring &amp; you">`  | (`og:title`, `Hiring & you`) |
/// | `<meta content='A page' name='Description'>`             | (`description`, `A page`)    |
/// | `<meta charset="utf-8">`                                 | none                         |
fn metas(html: &str) -> Vec<(String, String)> {
    META.find_iter(html)
        .filter_map(|tag| {
            let mut key = None;
            let mut content = None;
            for attribute in ATTRIBUTE.captures_iter(tag.as_str()) {
                let value = attribute
                    .get(2)
                    .or_else(|| attribute.get(3))
                    .map(|value| value.as_str());
                match attribute[1].to_ascii_lowercase().as_str() {
                    "property" | "name" => key = value.map(str::to_ascii_lowercase),
                    "content" => content = value.map(decoded),
                    _ => {}
                }
            }
            Some((key?, content?))
        })
        .collect()
}

/// `text` with its HTML entities decoded: "Hiring &amp; you" → "Hiring & you".
fn decoded(text: &str) -> String {
    htmd::convert(text).unwrap_or_else(|_| text.to_string())
}

/// A line as kept: its spaces tidied; none when blank or too long to be a line.
///
/// | words               | line            |
/// | ------------------- | --------------- |
/// | " Hiring\n at Acme" | "Hiring at Acme" |
/// | "  "                | none            |
fn line(words: String) -> Option<String> {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    (!words.is_empty() && words.chars().count() <= MAX_LINE).then_some(words)
}

/// A page's text as kept: trimmed, none when it has under [`MIN_TEXT`] characters other than
/// spaces, and cut at [`MAX_PAGE`].
fn kept(text: String) -> Option<String> {
    let text = text.trim();
    if text.chars().filter(|c| !c.is_whitespace()).count() < MIN_TEXT {
        return None;
    }
    Some(text.chars().take(MAX_PAGE).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    // An article's text, long enough to keep.
    fn article() -> String {
        "We hire slowly, and we say why. ".repeat(20)
    }

    #[test]
    fn reads_what_a_page_names_itself_from_its_meta_tags() {
        let html = format!(
            r#"<html><head><title>Ignored</title>
            <meta property="og:title" content="Hiring &amp; you">
            <meta property="og:site_name" content="Acme">
            <meta property="og:image" content="/media/team.png">
            <meta name="Description" content=" How we hire ">
            </head><body><nav>Menu</nav><p>{}</p></body></html>"#,
            article()
        );
        let link = read_link(
            &url("https://www.acme.com/blog/hiring"),
            "text/html; charset=utf-8",
            html.as_bytes(),
        );
        assert_eq!(link.url, "https://www.acme.com/blog/hiring");
        assert_eq!(link.title.as_deref(), Some("Hiring & you"));
        assert_eq!(link.site.as_deref(), Some("Acme"));
        assert_eq!(
            link.image_url.as_deref(),
            Some("https://www.acme.com/media/team.png")
        );
        assert_eq!(link.description.as_deref(), Some("How we hire"));
        let page = link.page.unwrap();
        assert!(page.starts_with("We hire slowly"));
        assert!(!page.contains("Menu"));
        assert_eq!(link.note, None);
    }

    #[test]
    fn falls_back_to_the_pages_title_and_host() {
        let html = format!("<title>About\n Acme</title><p>{}</p>", article());
        let link = read_link(
            &url("https://www.acme.com/about"),
            "text/html",
            html.as_bytes(),
        );
        assert_eq!(link.title.as_deref(), Some("About Acme"));
        assert_eq!(link.site.as_deref(), Some("acme.com"));
        assert_eq!(link.image_url, None);
        assert_eq!(link.description, None);
    }

    #[test]
    fn keeps_no_text_of_a_page_with_almost_none() {
        let html = "<title>App</title><div id=root></div>";
        let link = read_link(&url("https://app.acme.com/"), "text/html", html.as_bytes());
        assert_eq!(link.title.as_deref(), Some("App"));
        assert_eq!(link.page, None);
    }

    #[test]
    fn keeps_a_text_files_text_and_nothing_of_a_pdf() {
        let text = article();
        let plain = read_link(
            &url("https://acme.com/a.txt"),
            "text/plain",
            text.as_bytes(),
        );
        assert_eq!(plain.page.as_deref(), Some(text.trim()));
        let pdf = read_link(
            &url("https://acme.com/a.pdf"),
            "application/pdf",
            b"%PDF-1.7",
        );
        assert_eq!(pdf.page, None);
        assert_eq!(pdf.site.as_deref(), Some("acme.com"));
    }

    #[test]
    fn cuts_a_long_page_at_the_most_kept() {
        let long = "word ".repeat(MAX_PAGE);
        let link = read_link(
            &url("https://acme.com/a.txt"),
            "text/plain",
            long.as_bytes(),
        );
        assert_eq!(link.page.unwrap().chars().count(), MAX_PAGE);
    }

    #[test]
    fn reads_meta_tags_in_any_order_and_quotes() {
        assert_eq!(
            metas(r#"<meta content='A page' name='Description'><meta charset="utf-8">"#),
            [("description".to_string(), "A page".to_string())]
        );
    }
}
