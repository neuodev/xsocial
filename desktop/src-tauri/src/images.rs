//! Downloading a post's images (src/media.rs) for Claude to look at: the proposal writer attaches
//! them to its question (src/engagement.rs), and the `view_activity_media` MCP tool returns them
//! to the Xsocial agent and Claude Desktop (src/mcp.rs).
//!
//! The app downloads them itself, rather than handing Claude their links, so an image that cannot
//! be had (its post deleted, its link expired early) is only left out: given a link it cannot
//! open, the Anthropic API refuses the whole question ("Unable to download the file").

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// How long one image may take to download before it is left out.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The largest image the Anthropic API takes, in bytes; a bigger one is left out. LinkedIn's
/// are far smaller: a 1280-pixel photo is a few hundred kilobytes.
const MAX_BYTES: usize = 5 * 1024 * 1024;

/// One image, downloaded: its type and its bytes as base64, as the API and MCP take them.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// "image/jpeg", "image/png", "image/gif" or "image/webp", the types Claude reads.
    pub media_type: &'static str,
    pub data: String,
}

/// Downloads these images, in order, leaving out each that fails, is too large or is not a type
/// Claude reads. One at a time: a post has a handful, and LinkedIn's image host answers fast.
pub async fn fetch(urls: &[&str]) -> Vec<Picture> {
    let Ok(client) = reqwest::Client::builder().timeout(TIMEOUT).build() else {
        return Vec::new();
    };
    let mut pictures = Vec::new();
    for url in urls {
        if let Some(picture) = download(&client, url).await {
            pictures.push(picture);
        }
    }
    pictures
}

// One image, or `None` when it cannot be had.
async fn download(client: &reqwest::Client, url: &str) -> Option<Picture> {
    let response = client.get(url).send().await.ok()?.error_for_status().ok()?;
    let media_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(media_type)?;
    let bytes = response.bytes().await.ok()?;
    (bytes.len() <= MAX_BYTES).then(|| Picture {
        media_type,
        data: STANDARD.encode(&bytes),
    })
}

/// The type of an image Claude reads, from a response's `Content-Type`; `None` for any other.
///
/// | Content-Type                | type         |
/// | --------------------------- | ------------ |
/// | `image/jpeg`                | `image/jpeg` |
/// | `image/PNG; charset=binary` | `image/png`  |
/// | `image/svg+xml`, `text/html`| none         |
fn media_type(content_type: &str) -> Option<&'static str> {
    let essence = content_type.split(';').next()?.trim().to_ascii_lowercase();
    ["image/jpeg", "image/png", "image/gif", "image/webp"]
        .into_iter()
        .find(|known| *known == essence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_image_types_claude_reads() {
        assert_eq!(media_type("image/jpeg"), Some("image/jpeg"));
        assert_eq!(media_type("image/PNG; charset=binary"), Some("image/png"));
        assert_eq!(media_type("image/svg+xml"), None);
        assert_eq!(media_type("text/html"), None);
    }
}
