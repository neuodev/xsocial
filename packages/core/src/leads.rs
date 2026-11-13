//! The people an org monitors, one per LinkedIn profile: the one form a profile is stored in, so
//! the desktop and the API recognise the same person pasted in different ways as one.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use url::Url;

// Characters kept as they are in a slug, as JavaScript's encodeURIComponent keeps them; every
// other byte is percent-encoded.
const SLUG_KEEPS: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// A person's profile in the one form we store it in, `https://www.linkedin.com/in/<slug>`, so
/// the same person pasted in different ways is recognised as one. `None` for anything that is
/// not a person's profile.
///
/// | input                                                  | result                                    |
/// | ------------------------------------------------------ | ----------------------------------------- |
/// | `https://www.linkedin.com/in/jane-doe/`                | `https://www.linkedin.com/in/jane-doe`    |
/// | `linkedin.com/in/Jane-Doe?utm_source=share`            | `https://www.linkedin.com/in/jane-doe`    |
/// | `http://eg.linkedin.com/in/jane-doe/recent-activity/`  | `https://www.linkedin.com/in/jane-doe`    |
/// | `https://www.linkedin.com/in/%d8%b3%d8%a7%d8%b1%d8%a9` | the same, escapes upper-cased             |
/// | `https://www.linkedin.com/company/neuodev`             | `None`: a company, not a person           |
/// | `https://example.com/in/jane-doe`, `jane`, empty       | `None`                                    |
pub fn canonical_url(input: &str) -> Option<String> {
    let text = input.trim();
    let lower = text.to_ascii_lowercase();
    let has_scheme = lower.starts_with("http://") || lower.starts_with("https://");
    let with_scheme = if has_scheme {
        text.to_string()
    } else {
        format!("https://{text}")
    };
    // Url lower-cases the scheme and host, so "HTTPS://LinkedIn.com" passes too.
    let url = Url::parse(&with_scheme).ok()?;
    if !is_linkedin(url.host_str()?) {
        return None;
    }

    // "/in/jane-doe/recent-activity/" -> "in", "jane-doe", "recent-activity"
    let mut segments = url.path_segments()?.filter(|segment| !segment.is_empty());
    if segments.next()? != "in" {
        return None;
    }
    let slug = canonical_slug(segments.next()?)?;
    Some(format!("https://www.linkedin.com/in/{slug}"))
}

/// The entries of a pasted list: one per line, or separated by spaces or commas, as from a
/// spreadsheet; blanks left out. `"a, b\n\nc"` → `["a", "b", "c"]`.
pub fn entries(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|entry| !entry.is_empty())
}

// linkedin.com, www.linkedin.com, and the country subdomains it redirects from (eg., uk., …);
// not a look-alike such as linkedin.com.evil.io. Companies' pages share it (companies.rs).
pub(crate) fn is_linkedin(host: &str) -> bool {
    let Some(subdomain) = host.strip_suffix("linkedin.com") else {
        return false;
    };
    match subdomain.strip_suffix('.') {
        None => subdomain.is_empty(),
        Some("www") => true,
        Some(country) => {
            (2..=3).contains(&country.len()) && country.bytes().all(|b| b.is_ascii_lowercase())
        }
    }
}

// Slugs are case-insensitive on LinkedIn, so they are lower-cased. One with non-Latin letters
// arrives percent-encoded, so it is decoded, lower-cased and encoded again, which also makes
// "%d8" and "%D8" one. `None` when the escapes do not decode to UTF-8 text. Companies' slugs
// are read alike (companies.rs).
pub(crate) fn canonical_slug(slug: &str) -> Option<String> {
    let decoded = percent_decode_str(slug).decode_utf8().ok()?;
    Some(utf8_percent_encode(&decoded.to_lowercase(), SLUG_KEEPS).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalises_profile_urls() {
        let cases = [
            ("https://www.linkedin.com/in/jane-doe", "jane-doe"),
            ("https://www.linkedin.com/in/jane-doe/", "jane-doe"),
            ("  linkedin.com/in/Jane-Doe?utm_source=share  ", "jane-doe"),
            (
                "http://eg.linkedin.com/in/jane-doe/recent-activity/",
                "jane-doe",
            ),
            ("HTTPS://LinkedIn.com/in/jane-doe#about", "jane-doe"),
            ("https://www.linkedin.com/in/john.smith_99", "john.smith_99"),
            (
                "https://www.linkedin.com/in/%d8%b3%d8%a7%d8%b1%d8%a9",
                "%D8%B3%D8%A7%D8%B1%D8%A9",
            ),
        ];
        for (input, slug) in cases {
            let expected = format!("https://www.linkedin.com/in/{slug}");
            assert_eq!(canonical_url(input), Some(expected), "{input}");
        }
    }

    #[test]
    fn rejects_anything_but_a_profile() {
        let cases = [
            "https://www.linkedin.com/company/neuodev",
            "https://www.linkedin.com/in/",
            "https://example.com/in/jane-doe",
            "https://linkedin.com.evil.io/in/jane-doe",
            "https://notlinkedin.com/in/jane-doe",
            "https://abcd.linkedin.com/in/jane-doe",
            "https://www.linkedin.com/in/%FF",
            "jane doe",
            "",
        ];
        for input in cases {
            assert_eq!(canonical_url(input), None, "{input}");
        }
    }

    #[test]
    fn splits_what_was_pasted_into_entries() {
        assert_eq!(entries("a, b\n c,,").collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(entries(" ,\n").count(), 0);
    }
}
