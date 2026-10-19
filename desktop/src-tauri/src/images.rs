//! Downloading a post's images (src/media.rs) for Claude to look at: the proposal writer attaches
//! them to its question (src/engagement.rs), and the `view_activity_media` MCP tool returns them
//! to the Xsocial agent and Claude Desktop (src/mcp.rs).
//!
//! The app downloads them itself, rather than handing Claude their links, so an image that cannot
//! be had (its post deleted, its link expired early) is only left out: given a link it cannot
//! open, the Anthropic API refuses the whole question ("Unable to download the file").
//!
//! Also the images the user sends the agent with a chat message, checked as they arrive
//! ([`receive`]).

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::models::images::Image;

/// The most images one chat message carries.
pub const MAX_SENT: usize = 10;

/// The largest image a chat message carries, in bytes. The chat shows it again later, and the
/// extension's panel reads it through Chrome's native messaging, which takes at most 1 MB from the
/// app per message: 700 KB is about 930 KB in base64, with room for the JSON around it. The
/// composer shrinks each image well under it (1568 pixels on its longer side).
pub const MAX_SENT_BYTES: usize = 700 * 1024;

/// An image as the window and the extension's panel send it with a chat message.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sent {
    /// "image/jpeg", "image/png", "image/gif" or "image/webp".
    pub media_type: String,
    /// Its bytes, in base64 (no "data:" prefix).
    pub data: String,
}

/// The images sent with a chat message, checked: at most [`MAX_SENT`], each a type Claude reads,
/// valid base64 and at most [`MAX_SENT_BYTES`]; or why not, naming the image by its place.
///
/// | sent                                    | result                                         |
/// | --------------------------------------- | ---------------------------------------------- |
/// | a PNG and a JPEG                        | both, as given                                 |
/// | 11 images                               | `Err("a message carries at most 10 images")`   |
/// | `image/svg+xml` second                  | `Err("image 2 is image/svg+xml: …")`           |
/// | `"not base64!"` first                   | `Err("image 1 is not valid base64")`           |
/// | a JPEG of 800 KB third                  | `Err("image 3 is 800 KB; at most 700 KB")`     |
pub fn receive(sent: Vec<Sent>) -> Result<Vec<(Picture, Image)>, String> {
    if sent.len() > MAX_SENT {
        return Err(format!("a message carries at most {MAX_SENT} images"));
    }
    (1..)
        .zip(sent)
        .map(|(place, image)| {
            let media_type = media_type(&image.media_type).ok_or_else(|| {
                format!(
                    "image {place} is {}: send a JPEG, PNG, GIF or WebP",
                    image.media_type
                )
            })?;
            let bytes = STANDARD
                .decode(&image.data)
                .map_err(|_| format!("image {place} is not valid base64"))?;
            if bytes.len() > MAX_SENT_BYTES {
                return Err(format!(
                    "image {place} is {} KB; at most {} KB",
                    // Rounded up, so a byte over never reads as the limit itself.
                    bytes.len().div_ceil(1024),
                    MAX_SENT_BYTES / 1024
                ));
            }
            let picture = Picture {
                media_type,
                data: image.data,
            };
            let kept = Image {
                media_type: media_type.to_string(),
                data: bytes,
            };
            Ok((picture, kept))
        })
        .collect()
}

/// An image kept with a message, as Claude and MCP take it: its bytes in base64.
pub fn encode(image: &Image) -> String {
    STANDARD.encode(&image.data)
}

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

    fn sent(media_type: &str, bytes: &[u8]) -> Sent {
        Sent {
            media_type: media_type.to_string(),
            data: STANDARD.encode(bytes),
        }
    }

    #[test]
    fn receives_the_images_sent_with_a_message() {
        let received =
            receive(vec![sent("image/png", b"png"), sent("image/JPEG", b"jpg")]).unwrap();

        let types: Vec<&str> = received
            .iter()
            .map(|(picture, _)| picture.media_type)
            .collect();
        assert_eq!(types, ["image/png", "image/jpeg"]);
        let (picture, kept) = &received[1];
        assert_eq!(kept.data, b"jpg");
        assert_eq!(picture.data, encode(kept));
    }

    #[test]
    fn refuses_images_claude_cannot_take_naming_which() {
        let too_many = vec![sent("image/png", b"x"); MAX_SENT + 1];
        let svg = vec![sent("image/png", b"x"), sent("image/svg+xml", b"<svg/>")];
        let garbled = vec![Sent {
            media_type: "image/png".to_string(),
            data: "not base64!".to_string(),
        }];
        let large = vec![sent("image/jpeg", &vec![0; MAX_SENT_BYTES + 1])];

        assert_eq!(
            receive(too_many).unwrap_err(),
            "a message carries at most 10 images"
        );
        assert_eq!(
            receive(svg).unwrap_err(),
            "image 2 is image/svg+xml: send a JPEG, PNG, GIF or WebP"
        );
        assert_eq!(receive(garbled).unwrap_err(), "image 1 is not valid base64");
        assert_eq!(
            receive(large).unwrap_err(),
            "image 1 is 701 KB; at most 700 KB"
        );
        assert!(receive(Vec::new()).unwrap().is_empty());
    }

    #[test]
    fn takes_only_the_image_types_claude_reads() {
        assert_eq!(media_type("image/jpeg"), Some("image/jpeg"));
        assert_eq!(media_type("image/PNG; charset=binary"), Some("image/png"));
        assert_eq!(media_type("image/svg+xml"), None);
        assert_eq!(media_type("text/html"), None);
    }
}
