//! The in-app browser's addresses: where it first opens, what the Browser screen's address field
//! opens for what the user typed, and which addresses are web pages', the only ones it reopens
//! on and opens in the system browser. Pure, so each case is a test.

/// Where the browser opens the first time, before it has an address of its own to reopen on.
pub const FIRST_ADDRESS: &str = "https://www.linkedin.com/feed/";

/// Where words that are no address are searched: the query is appended to it, encoded.
const SEARCH_ADDRESS: &str = "https://www.google.com/search?q=";

/// The schemes an address can name without `//` after them, which a page could be opened by.
const SCHEMES_WITHOUT_SLASHES: [&str; 5] = ["about", "data", "file", "javascript", "mailto"];

/// The address to open for what the user typed in the address field, as a browser reads it: a
/// web address as it is; a host, with or without a path, over https; anything else (words, a
/// question) searched. None for blank text, or an address of another scheme (`file:`,
/// `javascript:`), which the browser never opens.
///
/// | typed                   | opens                                             |
/// | ----------------------- | ------------------------------------------------- |
/// | `https://example.com/a` | `https://example.com/a`                           |
/// | `linkedin.com/in/jane`  | `https://linkedin.com/in/jane`                    |
/// | `localhost:8080`        | `https://localhost:8080/`                         |
/// | `who is jane doe`       | `https://www.google.com/search?q=who+is+jane+doe` |
/// | `javascript:alert(1)`   | none                                              |
/// | `   `                   | none                                              |
pub fn address_to_open(typed: &str) -> Option<String> {
    let trimmed_text = typed.trim();
    if trimmed_text.is_empty() {
        return None;
    }
    // A whole address: opened when it is a web page's, refused when it is any other scheme's.
    // A host and port (`localhost:8080`) parses as the scheme `localhost`, so a scheme counts
    // only when the text names it itself (`names_its_scheme`).
    if let Ok(parsed_address) = url::Url::parse(trimmed_text)
        && names_its_scheme(trimmed_text, parsed_address.scheme())
    {
        return is_web_page(&parsed_address).then(|| parsed_address.to_string());
    }
    // A host, maybe with a port and a path: opened over https.
    if reads_as_host(trimmed_text)
        && let Ok(https_address) = url::Url::parse(&format!("https://{trimmed_text}"))
    {
        return Some(https_address.to_string());
    }
    let encoded_query: String =
        url::form_urlencoded::byte_serialize(trimmed_text.as_bytes()).collect();
    Some(format!("{SEARCH_ADDRESS}{encoded_query}"))
}

/// Whether an address is a web page's (http or https, with a host): the only kind the browser
/// reopens on and opens in the system browser, never a blank page (`about:blank`) or a file.
///
/// | address                          | web |
/// | -------------------------------- | --- |
/// | `https://www.linkedin.com/feed/` | yes |
/// | `about:blank`                    | no  |
/// | `file:///etc/hosts`              | no  |
pub fn is_web_address(address: &str) -> bool {
    url::Url::parse(address).is_ok_and(|parsed_address| is_web_page(&parsed_address))
}

/// Whether a parsed address is a web page's: http or https, with a host.
fn is_web_page(parsed_address: &url::Url) -> bool {
    matches!(parsed_address.scheme(), "http" | "https")
        && parsed_address
            .host_str()
            .is_some_and(|host| !host.is_empty())
}

/// Whether `text` names `scheme` itself, as `https://…`, `about:blank` or `javascript:…` do,
/// rather than being a host and port the parser read as a scheme (`localhost:8080`).
///
/// | text                  | scheme        | names it |
/// | --------------------- | ------------- | -------- |
/// | `https://example.com` | `https`       | yes      |
/// | `javascript:alert(1)` | `javascript`  | yes      |
/// | `localhost:8080`      | `localhost`   | no       |
/// | `example.com:443/a`   | `example.com` | no       |
fn names_its_scheme(text: &str, scheme: &str) -> bool {
    // The parser lower-cases the scheme, so `text` is read past its length, not matched to it.
    let after_scheme = text.get(scheme.len()..).unwrap_or_default();
    after_scheme.starts_with("://") || SCHEMES_WITHOUT_SLASHES.contains(&scheme)
}

/// Whether `text` reads as a host, maybe with a port and a path, rather than words: no space,
/// and a dot inside its host, or the host `localhost`.
///
/// | text                | host |
/// | ------------------- | ---- |
/// | `linkedin.com/in/x` | yes  |
/// | `localhost:1420`    | yes  |
/// | `jane doe`          | no   |
/// | `notes`             | no   |
fn reads_as_host(text: &str) -> bool {
    if text.contains(char::is_whitespace) {
        return false;
    }
    // The host is what comes before the path (`/`, `?` or `#`) and the port's `:`:
    // `localhost:1420/a` → `localhost:1420` → `localhost`.
    let host_and_port = text.split(['/', '?', '#']).next().unwrap_or(text);
    let host = host_and_port.split(':').next().unwrap_or(host_and_port);
    host == "localhost" || (host.contains('.') && !host.starts_with('.') && !host.ends_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_a_web_address_as_it_is() {
        assert_eq!(
            address_to_open("https://example.com/a").as_deref(),
            Some("https://example.com/a")
        );
        assert_eq!(
            address_to_open("  http://example.com  ").as_deref(),
            Some("http://example.com/")
        );
    }

    #[test]
    fn opens_a_host_over_https() {
        assert_eq!(
            address_to_open("linkedin.com/in/jane").as_deref(),
            Some("https://linkedin.com/in/jane")
        );
        assert_eq!(
            address_to_open("localhost:8080").as_deref(),
            Some("https://localhost:8080/")
        );
        assert_eq!(
            address_to_open("example.com:443/a").as_deref(),
            Some("https://example.com/a")
        );
    }

    #[test]
    fn searches_words() {
        assert_eq!(
            address_to_open("who is jane doe").as_deref(),
            Some("https://www.google.com/search?q=who+is+jane+doe")
        );
        assert_eq!(
            address_to_open("notes").as_deref(),
            Some("https://www.google.com/search?q=notes")
        );
        assert_eq!(
            address_to_open("c++ & rust").as_deref(),
            Some("https://www.google.com/search?q=c%2B%2B+%26+rust")
        );
    }

    #[test]
    fn opens_no_other_scheme_and_no_blank() {
        assert_eq!(address_to_open("javascript:alert(1)"), None);
        assert_eq!(address_to_open("file:///etc/hosts"), None);
        assert_eq!(address_to_open("about:blank"), None);
        assert_eq!(address_to_open("   "), None);
    }

    #[test]
    fn tells_web_addresses_from_the_rest() {
        assert!(is_web_address(FIRST_ADDRESS));
        assert!(!is_web_address("about:blank"));
        assert!(!is_web_address("file:///etc/hosts"));
        assert!(!is_web_address(""));
    }
}
