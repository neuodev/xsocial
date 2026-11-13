//! Users' pictures (migrations/0051_pictures.sql): what one may be, and where it is kept. Its type
//! is read from its first bytes, never taken from the request, so what is served as a PNG is
//! one:
//!
//! ```text
//! 89 50 4E 47 0D 0A 1A 0A …           → image/png
//! FF D8 FF …                          → image/jpeg
//! 47 49 46 38 …  ("GIF8")             → image/gif
//! 52 49 46 46 … 57 45 42 50 ("RIFF…WEBP") → image/webp
//! 25 50 44 46 …  ("%PDF")             → Problem::NotAnImage
//! ```

use worker::{Headers, Request, Response};

use crate::Call;
use crate::http::Refusal;
use crate::orgs;

/// `GET /v1/orgs/<org>/members/<user>/picture`: the picture of `user`, a member of `org`, for
/// another member of it to show; its type as it was read when set. Its address carries when it
/// was set (`?v=1767225600000`, ignored here), so a new picture has a new one, and each may be
/// kept forever. A 404 for no such member, or one with no picture.
pub async fn get(
    org: &str,
    user: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;

    // Only a member of this org, with a picture: anyone else's is not found here.
    if call.db.members().role(org, user).await?.is_none() {
        return Err(Refusal::not_found());
    }
    let has_one = call
        .db
        .users()
        .by_id(user)
        .await?
        .and_then(|found| found.picture_at)
        .is_some();
    if !has_one {
        return Err(Refusal::not_found());
    }

    let object = call
        .files
        .get(key(user))
        .execute()
        .await?
        .ok_or_else(Refusal::not_found)?;
    let mime = object
        .http_metadata()
        .content_type
        .ok_or_else(|| Refusal::internal(format!("user {user}'s picture has no type")))?;
    let body = object
        .body()
        .ok_or_else(|| Refusal::internal(format!("user {user}'s picture has no body")))?;
    let headers = Headers::new();
    headers.set("Content-Type", &mime)?;
    headers.set("Cache-Control", "private, max-age=31536000, immutable")?;
    Ok(Response::from_body(body.response_body()?)?.with_headers(headers))
}

/// The most bytes a picture may have: 2 MB, plenty for the small square the app sends (a
/// 512 × 512 JPEG is about 60 KB).
pub const MAX_BYTES: usize = 2 * 1024 * 1024;

/// Why a picture can't be used.
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    Empty,
    TooLarge,
    NotAnImage,
}

impl Problem {
    /// What to tell the user.
    pub fn message(&self) -> &'static str {
        match self {
            Problem::Empty => "Send the picture's bytes.",
            Problem::TooLarge => "A picture is at most 2 MB.",
            Problem::NotAnImage => "A picture is a PNG, JPEG, GIF or WebP image.",
        }
    }

    /// The HTTP status it answers: 413 for too large, else 400.
    pub fn status(&self) -> u16 {
        match self {
            Problem::TooLarge => 413,
            Problem::Empty | Problem::NotAnImage => 400,
        }
    }
}

/// The MIME type of `bytes` as a picture, by its first bytes, if it is a picture that may be
/// kept: not empty, at most [`MAX_BYTES`], and a PNG, JPEG, GIF or WebP.
pub fn check(bytes: &[u8]) -> Result<&'static str, Problem> {
    if bytes.is_empty() {
        return Err(Problem::Empty);
    }
    if bytes.len() > MAX_BYTES {
        return Err(Problem::TooLarge);
    }
    mime_of(bytes).ok_or(Problem::NotAnImage)
}

/// The image type `bytes` start as, by their signature; `None` for anything else.
fn mime_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    // "RIFF", the file's size in 4 bytes, then "WEBP": bytes 0–3 and 8–11.
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        return Some("image/webp");
    }
    None
}

/// Where user `user`'s picture is kept in R2: "users/jane/picture". One a user, replaced by
/// each new one.
pub fn key(user: &str) -> String {
    format!("users/{user}/picture")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `signature` followed by enough bytes to look like a file.
    fn file(signature: &[u8]) -> Vec<u8> {
        [signature, &[0; 32]].concat()
    }

    #[test]
    fn reads_each_kind_of_picture_by_its_first_bytes() {
        let png = file(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(check(&png), Ok("image/png"));
        assert_eq!(check(&file(&[0xFF, 0xD8, 0xFF, 0xE0])), Ok("image/jpeg"));
        assert_eq!(check(&file(b"GIF89a")), Ok("image/gif"));
        assert_eq!(check(&file(b"RIFF\x24\0\0\0WEBPVP8 ")), Ok("image/webp"));
    }

    #[test]
    fn refuses_what_is_not_a_picture() {
        assert_eq!(check(&file(b"%PDF-1.7")), Err(Problem::NotAnImage));
        assert_eq!(
            check(&file(b"RIFF\x24\0\0\0WAVEfmt ")),
            Err(Problem::NotAnImage)
        );
        assert_eq!(
            check(b"RIFF"),
            Err(Problem::NotAnImage),
            "too short for WEBP"
        );
    }

    #[test]
    fn refuses_no_bytes_or_over_2_mb() {
        assert_eq!(check(&[]), Err(Problem::Empty));
        let mut large = file(&[0xFF, 0xD8, 0xFF]);
        large.resize(MAX_BYTES + 1, 0);
        assert_eq!(check(&large), Err(Problem::TooLarge));
        large.truncate(MAX_BYTES);
        assert_eq!(check(&large), Ok("image/jpeg"), "2 MB exactly");
    }

    #[test]
    fn keeps_one_picture_a_user() {
        assert_eq!(key("jane"), "users/jane/picture");
    }
}
