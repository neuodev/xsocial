//! What every route answers with: JSON bodies in and out, and refusals, each a status and a
//! message for the user, as `{"error": "…"}`:
//!
//! ```json
//! { "error": "The email or password is incorrect." }
//! ```
//!
//! A failure of our own (D1 unreachable, no randomness) is a 500 whose message says only that
//! something went wrong on our side; what went wrong goes to the Worker's logs, never to the
//! client.

use serde::Serialize;
use serde::de::DeserializeOwned;
use worker::{Request, Response, console_error};

use crate::random;

/// Why a request was refused.
#[derive(Debug, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub message: String,
    /// For 429: how many seconds until another attempt may go ahead (`Retry-After`).
    pub retry_after: Option<i64>,
}

impl Refusal {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            retry_after: None,
        }
    }

    /// 400: the request itself is wrong, as `message` says.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(400, message)
    }

    /// 401: no session, or one that has ended.
    pub fn signed_out() -> Self {
        Self::new(401, "You're signed out. Sign in again.")
    }

    /// 404: nothing here, or nothing of the user's.
    pub fn not_found() -> Self {
        Self::new(404, "Not found.")
    }

    /// 405: the path doesn't take this method.
    pub fn method_not_allowed() -> Self {
        Self::new(405, "Method not allowed.")
    }

    /// 429: too many failed attempts; another may go ahead after `wait_ms`, rounded up to the
    /// second (and the minute, in the message): 61,000 ms → `Retry-After: 61`, "in 2 minutes".
    pub fn too_many_attempts(wait_ms: i64) -> Self {
        let seconds = (wait_ms + 999) / 1000;
        let minutes = (seconds + 59) / 60;
        let when = if minutes == 1 {
            "a minute".to_string()
        } else {
            format!("{minutes} minutes")
        };
        Self {
            status: 429,
            message: format!("Too many failed attempts. Try again in {when}."),
            retry_after: Some(seconds),
        }
    }

    /// 500: a failure of our own; `detail` goes to the logs only.
    pub fn internal(detail: impl std::fmt::Display) -> Self {
        console_error!("{detail}");
        Self::new(500, "Something went wrong on our side. Try again.")
    }

    /// The response the client gets.
    pub fn response(&self) -> worker::Result<Response> {
        let mut response = json(
            self.status,
            &Message {
                error: &self.message,
            },
        )?;
        if let Some(seconds) = self.retry_after {
            response
                .headers_mut()
                .set("Retry-After", &seconds.to_string())?;
        }
        Ok(response)
    }
}

/// The body of a refusal.
#[derive(Serialize)]
struct Message<'a> {
    error: &'a str,
}

impl From<worker::Error> for Refusal {
    fn from(error: worker::Error) -> Self {
        Self::internal(format!("worker: {error}"))
    }
}

impl From<random::Error> for Refusal {
    fn from(error: random::Error) -> Self {
        Self::internal(format!("randomness: {error}"))
    }
}

impl From<argon2::password_hash::Error> for Refusal {
    fn from(error: argon2::password_hash::Error) -> Self {
        Self::internal(format!("argon2: {error}"))
    }
}

/// A rule's lower-case reason (packages/core's) as a refusal's sentence: "a tag needs a name" →
/// "A tag needs a name."
pub fn sentence(problem: &str) -> String {
    let mut chars = problem.chars();
    let first = chars
        .next()
        .map(|first| first.to_uppercase().collect::<String>());
    format!("{}{}.", first.unwrap_or_default(), chars.as_str())
}

/// `value` as a JSON response with `status`.
pub fn json<T: Serialize>(status: u16, value: &T) -> worker::Result<Response> {
    Ok(Response::from_json(value)?.with_status(status))
}

/// 204: done, with nothing to say.
pub fn done() -> worker::Result<Response> {
    Ok(Response::empty()?.with_status(204))
}

/// The header a write's answer carries when it changed nothing, for `fetch` (lib.rs) to tell no
/// desktop: `X-Unchanged: 1`.
const UNCHANGED: &str = "X-Unchanged";

/// `response`, marked as having changed nothing when `nothing` is true: a write the extension
/// makes every time it sees a page (the replies a post shows, who viewed a profile), which, told
/// each time, had every desktop read its screens again every second or two.
///
/// | nothing | response               | answered                              |
/// | ------- | ---------------------- | ------------------------------------- |
/// | true    | 200 `{"activities":[]}` | the same, with `X-Unchanged: 1`       |
/// | false   | 200 `{"activities":[…]}` | the same: the org's desktops are told |
pub fn unchanged_if(nothing: bool, mut response: Response) -> Result<Response, Refusal> {
    if nothing {
        response.headers_mut().set(UNCHANGED, "1")?;
    }
    Ok(response)
}

/// Whether `response` says it changed nothing (`unchanged_if`): its org's desktops aren't told.
pub fn changed_nothing(response: &Response) -> bool {
    response.headers().has(UNCHANGED).unwrap_or(false)
}

/// The words of the search in the query parameter `name`, lower-cased, at most
/// [`MAX_WORDS`](crate::models::leads::MAX_WORDS): `?search=%20Hiring%20%20AI` → ["hiring",
/// "ai"]; none when it isn't there or is blank.
pub fn words(request: &Request, name: &str) -> Result<Vec<String>, Refusal> {
    Ok(query(request, name)?
        .unwrap_or_default()
        .to_lowercase()
        .split_whitespace()
        .take(crate::models::leads::MAX_WORDS)
        .map(str::to_string)
        .collect())
}

/// The query parameter `name` of the request's URL, decoded: `?search=jane%20doe` →
/// `Some("jane doe")`; `None` when it isn't there.
pub fn query(request: &Request, name: &str) -> Result<Option<String>, Refusal> {
    let url = request.url()?;
    Ok(url
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned()))
}

/// The query parameter `name` read as one of `T`'s values, a kebab-case enum's text:
/// `?kind=post` → `Some(Kind::Post)`; `None` when it isn't there; a 400 naming it for any other
/// text (`?kind=Post`).
pub fn query_as<T: DeserializeOwned>(request: &Request, name: &str) -> Result<Option<T>, Refusal> {
    query(request, name)?
        .map(|text| {
            serde_json::from_value(serde_json::Value::String(text))
                .map_err(|_| Refusal::bad_request(format!("`{name}` isn't one this route takes.")))
        })
        .transpose()
}

/// The query parameter `name` read as a comma-separated list of `T`'s values, each as
/// [`query_as`] reads one: `?importance=high,low` → `[High, Low]`; empty when it isn't there or
/// holds nothing; a 400 naming it for any piece that isn't one of them (`?importance=high,huge`).
pub fn query_list_as<T: DeserializeOwned>(
    request: &Request,
    name: &str,
) -> Result<Vec<T>, Refusal> {
    let Some(text) = query(request, name)? else {
        return Ok(Vec::new());
    };
    text.split(',')
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .map(|piece| {
            serde_json::from_value(serde_json::Value::String(piece.to_string()))
                .map_err(|_| Refusal::bad_request(format!("`{name}` isn't one this route takes.")))
        })
        .collect()
}

/// A page's size when none is asked for, and the largest one asked for that is taken.
const DEFAULT_PAGE: usize = 50;
const MAX_PAGE: usize = 100;

/// Which page a list route is asked for: from the item `from` on (the previous page's `next`;
/// the first page when `None`), `limit` items at most.
pub struct PageAsked {
    pub from: Option<String>,
    pub limit: usize,
}

/// The page asked for with `?from=` and `?limit=` (1 to 100, 50 when not given), or a 400.
pub fn page(request: &Request) -> Result<PageAsked, Refusal> {
    Ok(PageAsked {
        from: query(request, "from")?,
        limit: page_size(query(request, "limit")?.as_deref())?,
    })
}

/// A page's size from `limit`: 50 when not given, else 1 to 100, or a 400.
fn page_size(limit: Option<&str>) -> Result<usize, Refusal> {
    let Some(limit) = limit else {
        return Ok(DEFAULT_PAGE);
    };
    limit
        .parse::<usize>()
        .ok()
        .filter(|size| (1..=MAX_PAGE).contains(size))
        .ok_or_else(|| Refusal::bad_request(format!("A page holds 1 to {MAX_PAGE} items.")))
}

/// The request's JSON body as `T`, or a 400 if it isn't one: not JSON, a field missing, of the
/// wrong type, or one `T` doesn't take.
pub async fn body<T: DeserializeOwned>(request: &mut Request) -> Result<T, Refusal> {
    let text = request.text().await?;
    serde_json::from_str(&text)
        .map_err(|_| Refusal::bad_request("The request's body isn't what this route takes."))
}

/// A field of a body that may be cleared: absent leaves it, `null` clears it, a value sets it.
/// `{}` → `None`; `{ "assigneeId": null }` → `Some(None)`; `{ "assigneeId": "u" }` →
/// `Some(Some("u"))`. Declared `#[serde(default, deserialize_with = "http::change")]`.
pub type Change<T> = Option<Option<T>>;

/// Reads a present field, `null` included, as a [`Change`]; serde gives an absent one its
/// default, `None`. Core's, shared with the desktop's changes (`xsocial_core::given`).
pub use xsocial_core::given::given as change;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_as_a_sentence() {
        assert_eq!(sentence("a tag needs a name"), "A tag needs a name.");
        assert_eq!(sentence(""), ".");
    }

    #[test]
    fn takes_a_page_of_1_to_100() {
        assert_eq!(page_size(None).unwrap(), 50);
        assert_eq!(page_size(Some("100")).unwrap(), 100);
        for limit in ["0", "101", "-1", "ten"] {
            assert_eq!(page_size(Some(limit)).unwrap_err().status, 400, "{limit}");
        }
    }

    #[test]
    fn rounds_a_wait_up_to_the_second_and_the_minute() {
        let refusal = Refusal::too_many_attempts(61_000);

        assert_eq!(refusal.status, 429);
        assert_eq!(refusal.retry_after, Some(61));
        assert_eq!(
            refusal.message,
            "Too many failed attempts. Try again in 2 minutes."
        );
        assert_eq!(
            Refusal::too_many_attempts(50_001).message,
            "Too many failed attempts. Try again in a minute."
        );
        assert_eq!(Refusal::too_many_attempts(1).retry_after, Some(1));
    }
}
