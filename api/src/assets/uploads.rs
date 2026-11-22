//! Uploads in parts (routes.rs): a file over what one request carries (packages/core's
//! `MAX_REQUEST_BYTES`, 100 MB) up to an asset's most (`MAX_BYTES`, 1 GB), sent as an R2
//! multipart upload, a part of `PART_BYTES` (50 MB) a request, its bytes streamed into R2 and
//! never held by the Worker. What the library will say of it is checked once, when it begins,
//! and kept on the upload itself (its custom metadata), so the API keeps no state between the
//! requests; its row goes to D1 only when it ends. One begun and never ended R2 drops itself
//! after 7 days. Every route enters the org first (orgs.rs, `enter`): a 404 for anyone outside.
//!
//! ```text
//! POST   /v1/orgs/<org>/assets/uploads   { "name", "mime", "bytes", "purpose" }  → 201 { asset, upload }
//! PUT    /v1/orgs/<org>/assets/uploads/<asset>/<part>?upload=   the part's bytes → 200 { part, etag }
//! POST   /v1/orgs/<org>/assets/uploads/<asset>   { "upload", "parts" }        → 201 the asset
//! DELETE /v1/orgs/<org>/assets/uploads/<asset>?upload=                         → 204
//! ```
//!
//! A 144 MB video: begun, then parts 1 and 2 of 50 MB and part 3 of 44 MB, then ended.

use std::collections::HashMap;

use worker::{FixedLengthStream, HttpMetadata, MultipartUpload, Request, Response, UploadedPart};
use xsocial_core::assets::{
    MAX_BYTES, NewUpload, PART_BYTES, SentPart, StartedUpload, UploadEnd, parts_of,
};

use super::{file_key, mime, named};
use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::assets::{NewAsset, Source};
use crate::{orgs, random};

/// The upload's custom metadata holding what [`start`] checked of it, as [`NewUpload`]'s JSON.
const DESCRIBED_KEY: &str = "upload";

/// The upload's custom metadata holding the member who began it, who adds the asset.
const MEMBER_KEY: &str = "member";

/// An upload begun, as a route's path names it: the org's, of the asset it will add.
pub struct Upload<'a> {
    pub org: &'a str,
    pub asset: &'a str,
}

impl Upload<'_> {
    /// Where in R2 its file goes: the asset's own place (assets.rs, `file_key`).
    fn key(&self) -> String {
        file_key(self.org, self.asset)
    }
}

/// A part of an upload, as `PUT …/uploads/<asset>/<part>` names it.
pub struct Part<'a> {
    pub upload: Upload<'a>,
    /// Its number as the path gives it, checked by [`part_number`]: "2".
    pub number: &'a str,
}

/// `POST /v1/orgs/<org>/assets/uploads`: begins an upload in parts of a file of the user's, by
/// the member, its asset's id given now. A 400 for no name or one over 200 characters, or no
/// type; a 413 for none or over 1 GB.
pub async fn start(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: NewUpload = http::body(request).await?;
    let described = described(body).map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
    if described.bytes == 0 || described.bytes > MAX_BYTES {
        return Err(Refusal::new(413, "A file is at most 1 GB, and not empty."));
    }
    let id = random::id()?;
    let metadata = HashMap::from([
        (
            DESCRIBED_KEY.to_string(),
            serde_json::to_string(&described).map_err(Refusal::internal)?,
        ),
        (MEMBER_KEY.to_string(), entered.user.clone()),
    ]);
    let upload = call
        .files
        .create_multipart_upload(file_key(org, &id))
        .http_metadata(HttpMetadata {
            content_type: Some(described.mime),
            ..HttpMetadata::default()
        })
        .custom_metadata(metadata)
        .execute()
        .await?;
    let started = StartedUpload {
        asset: id,
        upload: upload.upload_id().await,
    };
    Ok(http::json(201, &started)?)
}

/// `PUT /v1/orgs/<org>/assets/uploads/<asset>/<part>?upload=`: sends part `part` (from 1) of the
/// upload, its bytes as the body, its size as `Content-Length`, streamed into R2. A part may be
/// sent again, the last sent kept. A 400 for no `upload` or a part past a 1 GB file's 21st; a
/// 411 with no size; a 413 for one over 50 MB.
pub async fn part(
    sent: &Part<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, sent.upload.org).await?;
    let number = part_number(sent.number)
        .ok_or_else(|| Refusal::bad_request("A part is numbered from 1 to 21."))?;
    let upload = resumed(&sent.upload, request, call)?;
    let bytes = request
        .headers()
        .get("Content-Length")?
        .and_then(|header| header.trim().parse::<u64>().ok())
        .filter(|bytes| *bytes > 0)
        .ok_or_else(|| Refusal::new(411, "Give the part's size as its Content-Length."))?;
    if bytes > PART_BYTES {
        return Err(Refusal::new(413, "A part is at most 50 MB."));
    }
    let stream = FixedLengthStream::wrap(request.stream()?, bytes);
    let uploaded = upload.upload_part(number, stream).await?;
    let answer = SentPart {
        part: uploaded.part_number(),
        etag: uploaded.etag(),
    };
    Ok(http::json(200, &answer)?)
}

/// `POST /v1/orgs/<org>/assets/uploads/<asset>`: ends the upload, its parts joined into the
/// asset's file, and adds the asset to the library as [`start`] described it. A 400 for no
/// parts; a 413, the file dropped, for one that came to over 1 GB.
pub async fn end(
    upload: &Upload<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, upload.org).await?;
    let body: UploadEnd = http::body(request).await?;
    if body.parts.is_empty() {
        return Err(Refusal::bad_request("Give the parts sent."));
    }
    let asset = upload.asset;
    let multipart = call
        .files
        .resume_multipart_upload(upload.key(), &body.upload)?;
    let parts = body
        .parts
        .into_iter()
        .map(|sent| UploadedPart::new(sent.part, sent.etag));
    multipart.complete(parts).await?;
    // The file read back, as the object `complete` answers holds no custom metadata on R2 itself
    // (wrangler dev's does): a 144 MB video ended there with a 500, its file left in R2.
    let file = call
        .files
        .head(upload.key())
        .await?
        .ok_or_else(|| Refusal::internal(format!("upload {asset} left no file")))?;
    // Each part was checked, but not how many: 22 parts of 50 MB pass them, not the file.
    if file.size() > MAX_BYTES {
        call.files.delete(upload.key()).await?;
        return Err(Refusal::new(413, "A file is at most 1 GB."));
    }
    let metadata = file.custom_metadata()?;
    let Some((described, member)) = told_by(&metadata) else {
        call.files.delete(upload.key()).await?;
        return Err(Refusal::internal(format!(
            "upload {asset} says nothing of its file"
        )));
    };
    let new = NewAsset {
        id: asset,
        member,
        name: &described.name,
        mime: &described.mime,
        bytes: file.size() as i64,
        purpose: described.purpose,
        source: Source::Upload,
        source_url: None,
    };
    // Its row refused, its file goes too, never left in R2 with no asset to reach it.
    let added = match call.db.assets().add(upload.org, &new, call.now).await {
        Ok(added) => added,
        Err(error) => {
            call.files.delete(upload.key()).await?;
            return Err(error.into());
        }
    };
    Ok(http::json(201, &added)?)
}

/// `DELETE /v1/orgs/<org>/assets/uploads/<asset>?upload=`: drops an upload not ended, with the
/// parts sent. A 400 for no `upload`.
pub async fn abort(
    upload: &Upload<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, upload.org).await?;
    resumed(upload, request, call)?.abort().await?;
    Ok(http::done()?)
}

/// R2's upload of `upload`, by the id the request's `?upload=` gives. R2 checks it exists only
/// when it is used. A 400 for none.
fn resumed(
    upload: &Upload<'_>,
    request: &Request,
    call: &Call<'_>,
) -> Result<MultipartUpload, Refusal> {
    let id = http::query(request, "upload")?
        .ok_or_else(|| Refusal::bad_request("Give the upload's id as `upload`."))?;
    Ok(call.files.resume_multipart_upload(upload.key(), id)?)
}

/// What [`start`] kept on an upload's file: what it said of the file, and the member who began
/// it; `None` when either is missing or unreadable.
///
/// `{"upload": "{\"name\":\"final.mp4\",\"mime\":\"video/mp4\",\"bytes\":126152736,\"purpose\":\"content\"}", "member": "e57c…"}`
/// → `Some((final.mp4's NewUpload, "e57c…"))`; `{}` → `None`.
fn told_by(metadata: &HashMap<String, String>) -> Option<(NewUpload, &str)> {
    let described = serde_json::from_str(metadata.get(DESCRIBED_KEY)?).ok()?;
    let member = metadata.get(MEMBER_KEY)?;
    Some((described, member))
}

/// `upload` as the library keeps it: its name trimmed, its type lower-cased without its
/// parameters; why it can't be: no name or one over 200 characters, or no type.
fn described(upload: NewUpload) -> Result<NewUpload, String> {
    let name = named(Some(upload.name))?;
    let mime = mime(&upload.mime).ok_or("give the file's type")?;
    Ok(NewUpload {
        name,
        mime,
        ..upload
    })
}

/// The number of the part `part` names: from 1 to a 1 GB file's last, 21; `None` past them.
///
/// | part | number |
/// | ---- | ------ |
/// | `1`  | 1      |
/// | `21` | 21     |
/// | `0`, `22`, `x` | `None` |
fn part_number(part: &str) -> Option<u16> {
    let number: u16 = part.parse().ok()?;
    (number >= 1 && u64::from(number) <= parts_of(MAX_BYTES)).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::assets::Purpose;

    #[test]
    fn numbers_the_parts_of_a_file_up_to_1_gb() {
        assert_eq!(part_number("1"), Some(1));
        assert_eq!(part_number("21"), Some(21));
        for refused in ["0", "22", "x", "-1", ""] {
            assert_eq!(part_number(refused), None, "{refused}");
        }
    }

    #[test]
    fn reads_what_an_upload_was_told_from_its_metadata() {
        let described =
            r#"{"name":"final.mp4","mime":"video/mp4","bytes":126152736,"purpose":"content"}"#;
        let metadata = HashMap::from([
            (DESCRIBED_KEY.to_string(), described.to_string()),
            (MEMBER_KEY.to_string(), "e57cfda2".to_string()),
        ]);
        let (upload, member) = told_by(&metadata).unwrap();
        assert_eq!(upload.name, "final.mp4");
        assert_eq!(upload.bytes, 126_152_736);
        assert_eq!(member, "e57cfda2");
        assert!(told_by(&HashMap::new()).is_none());
        let unreadable = HashMap::from([
            (DESCRIBED_KEY.to_string(), "{".to_string()),
            (MEMBER_KEY.to_string(), "e57cfda2".to_string()),
        ]);
        assert!(told_by(&unreadable).is_none());
    }

    #[test]
    fn describes_an_upload_as_the_library_keeps_it() {
        let upload = |name: &str, mime: &str| NewUpload {
            name: name.to_string(),
            mime: mime.to_string(),
            bytes: 150_994_944,
            purpose: Purpose::Content,
        };
        let kept = described(upload(" demo.mp4 ", "Video/MP4")).unwrap();
        assert_eq!(kept.name, "demo.mp4");
        assert_eq!(kept.mime, "video/mp4");
        assert_eq!(kept.bytes, 150_994_944);
        assert!(described(upload(" ", "video/mp4")).is_err());
        assert!(described(upload("demo.mp4", "mp4")).is_err());
    }
}
