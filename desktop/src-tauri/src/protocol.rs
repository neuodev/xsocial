//! `xsocial://`: how the window shows the org's assets (an idea's images, videos and files) and
//! its members' pictures, whose bytes are on the API behind the user's session, which never
//! reaches the webview. The window asks `xsocial://localhost/<asset id>`, or
//! `xsocial://localhost/pictures/<user id>?v=<pictureAt>` (`http://xsocial.localhost/…` on
//! Windows: `convertFileSrc(path, "xsocial")` makes either), and the app fetches it from the API
//! as the signed-in user and answers with its bytes; a `Range` the webview sends (a video
//! seeking) goes to the API as it is, and its part comes back (206). A picture's `v` is only for
//! the webview's cache: a new picture has a new one, so each address's bytes never change.
//!
//! Only the app's own webview can ask it: a custom scheme is no network address.

use std::sync::Arc;

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::cloud::Fetched;
use crate::state::AppState;

/// The scheme's name, as the window's `convertFileSrc(id, SCHEME)` names it.
pub const SCHEME: &str = "xsocial";

/// Answers one request of the window's, in a task of its own, so a large file never holds up
/// the app.
pub fn serve<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    // Answered in a task of the app's runtime, the protocol's own thread let go at once.
    let app = context.app_handle().clone();
    tauri::async_runtime::spawn(async move {
        responder.respond(answer(&app, &request).await);
    });
}

/// What an address's path names.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// "/0192f3a1": the org's asset.
    Asset(String),
    /// "/pictures/0192f3a1": the picture of a member of the org.
    Picture(String),
}

/// The answer to `request`: the asset's bytes, whole or in part, or the member's picture; a 404
/// for an address that names neither, or one the API doesn't give (signed out, another org's,
/// removed, no picture).
async fn answer<R: Runtime>(app: &AppHandle<R>, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let Some(asked) = asked(request.uri().path()) else {
        return refusal(StatusCode::NOT_FOUND, "nothing at that address");
    };
    let Some(state) = app.try_state::<Arc<AppState>>() else {
        return refusal(StatusCode::SERVICE_UNAVAILABLE, "Xsocial is still opening");
    };
    // The part a player asks ("bytes=0-1023"), passed on as it is; none for the whole file.
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    let fetched = match asked {
        Asked::Asset(id) => state.asset_file(&id, range).await,
        Asked::Picture(user) => state.member_picture(&user).await,
    };
    match fetched {
        Ok(fetched) => response(fetched),
        Err(error) => refusal(StatusCode::NOT_FOUND, &error.to_string()),
    }
}

/// What an address's path names: "/0192f3a1" → an asset; "/pictures/0192f3a1" → a member's
/// picture; `None` for a path that names neither ("/", "/a/b", "/pictures/").
fn asked(path: &str) -> Option<Asked> {
    let path = path.trim_start_matches('/');
    match path.split_once('/') {
        None => plain(path).map(Asked::Asset),
        Some(("pictures", user)) => plain(user).map(Asked::Picture),
        Some(_) => None,
    }
}

/// `id` if it is one id, as the API makes them (letters, digits, `-` and `_`); `None` if empty
/// or anything else ("a%2Fb", "a/b").
fn plain(id: &str) -> Option<String> {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    (!id.is_empty() && id.bytes().all(allowed)).then(|| id.to_string())
}

/// The webview's answer for `fetched`: its status, type and part, with the bytes; kept as long
/// as wanted, as an asset's bytes never change. Readable by the window's own scripts too (a text
/// file previewed as text), whose page is another origin (`tauri://localhost`, or the dev
/// server's): only the app's webview reaches this scheme, so any origin asking is the app.
fn response(fetched: Fetched) -> Response<Vec<u8>> {
    let mut built = Response::builder()
        .status(fetched.status)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(
            header::CACHE_CONTROL,
            "private, max-age=31536000, immutable",
        )
        .header(header::CONTENT_LENGTH, fetched.bytes.len());
    if let Some(mime) = &fetched.mime {
        built = built.header(header::CONTENT_TYPE, mime);
    }
    if let Some(range) = &fetched.content_range {
        built = built.header(header::CONTENT_RANGE, range);
    }
    built
        .body(fetched.bytes)
        .unwrap_or_else(|_| refusal(StatusCode::BAD_GATEWAY, "the file came back unreadable"))
}

/// A refusal's answer: its status and why, as text.
fn refusal(status: StatusCode, why: &str) -> Response<Vec<u8>> {
    let mut answer = Response::new(why.as_bytes().to_vec());
    *answer.status_mut() = status;
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_asset_an_address_names() {
        assert_eq!(
            asked("/0192f3a1-b2"),
            Some(Asked::Asset("0192f3a1-b2".to_string()))
        );
        assert_eq!(asked("/"), None);
        assert_eq!(asked("/a/b"), None);
        assert_eq!(asked("/a%2Fb"), None);
    }

    #[test]
    fn reads_the_member_whose_picture_an_address_names() {
        assert_eq!(
            asked("/pictures/u-1"),
            Some(Asked::Picture("u-1".to_string()))
        );
        assert_eq!(asked("/pictures/"), None);
        assert_eq!(asked("/pictures/u/1"), None);
        assert_eq!(
            asked("/pictures"),
            Some(Asked::Asset("pictures".to_string()))
        );
    }

    #[test]
    fn answers_a_part_with_its_range() {
        let answer = response(Fetched {
            status: 206,
            mime: Some("video/mp4".to_string()),
            content_range: Some("bytes 0-9/100".to_string()),
            bytes: vec![0; 10],
        });
        assert_eq!(answer.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(answer.headers()[header::CONTENT_TYPE], "video/mp4");
        assert_eq!(answer.headers()[header::CONTENT_RANGE], "bytes 0-9/100");
        assert_eq!(answer.headers()[header::CONTENT_LENGTH], "10");
        assert_eq!(answer.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
    }
}
