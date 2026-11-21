//! Assets (routes.rs): the org's library of images, videos and files (docs/content.md, §4.3),
//! their bytes in R2 ([`file_key`]), their rows in D1. Each says what it is for, given when it
//! is added: the org's `content`, its `design-system`, or someone else's `reference` (packages/
//! core, `Purpose`); and when it first shipped (went out in a published post). The org's: any
//! member adds one, reads it, changes what it says of it, or removes it. Every route enters the
//! org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! ```text
//! POST   /v1/orgs/<org>/assets?name=team.png&purpose=content&source=&sourceUrl=
//!                                          the file's bytes, its type as Content-Type → 201
//! GET    /v1/orgs/<org>/assets?kind=&purpose=&shipped=&tag=&search=&from=&limit=
//! GET    /v1/orgs/<org>/assets/<id>
//! GET    /v1/orgs/<org>/assets/<id>/file   its bytes; a `Range: bytes=…` gives a part (206)
//! GET    /v1/orgs/<org>/assets/<id>/link   an address of its bytes needing no session, for a while
//! PUT   /v1/orgs/<org>/assets/<id>        { "name", "purpose", "shipped", "note", "alt", "tagIds" }
//! DELETE /v1/orgs/<org>/assets/<id>
//! ```

pub mod uploads;

use worker::{FixedLengthStream, Headers, HttpMetadata, Range, Request, Response};
use xsocial_core::assets::{AssetChange, FileLink, MAX_REQUEST_BYTES};
use xsocial_core::refs::filled;

use crate::Call;
use crate::content::ids_problem;
use crate::http::{self, Refusal, sentence};
use crate::models::assets::{Change, Filter, Kind, NewAsset, Purpose, Source};
use crate::{orgs, random, signing};

/// The longest name, in characters, as the table's CHECK allows.
const MAX_NAME: usize = 200;

/// The longest alt text, and note, in characters, as the table's CHECKs allow.
const MAX_ALT: usize = 1000;
const MAX_NOTE: usize = 2000;

/// The most content tags an asset has.
const MAX_TAGS: usize = 20;

/// How long a link to an asset's file opens it, in milliseconds: 12 hours, so a draft left open
/// a working day still plays its video.
const LINK_LIFETIME_MS: i64 = 12 * 60 * 60 * 1000;

/// One org's asset, as a link to its file names it.
struct Linked<'a> {
    org: &'a str,
    asset: &'a str,
}

impl Linked<'_> {
    /// What a link signs: the asset and when the link expires, after a prefix that keeps it from
    /// passing for anything else signed under the same key.
    /// `("o-1", "a-1", 1767229200000)` → `"asset-file:o-1:a-1:1767229200000"`.
    fn message(&self, expires: i64) -> String {
        format!("asset-file:{}:{}:{expires}", self.org, self.asset)
    }

    /// A link to the file, signed with the API's `SECRETS_KEY`, expiring [`LINK_LIFETIME_MS`]
    /// from now.
    fn link(&self, call: &Call<'_>) -> Result<FileLink, Refusal> {
        let expires = call.now + LINK_LIFETIME_MS;
        let signature = signing::sign(key_of(call)?, self.message(expires).as_bytes())
            .ok_or_else(|| Refusal::internal("a link to an asset's file could not be signed"))?;
        let path = format!(
            "/v1/orgs/{}/assets/{}/file?expires={expires}&signature={signature}",
            self.org, self.asset
        );
        Ok(FileLink { path, expires })
    }

    /// Lets `request` read the file: by a link's `expires` and `signature`, when it has them, else
    /// as a member of the org (orgs.rs, `enter`). A 404 for a link signed for another asset, or
    /// tampered with; a 410 for one expired.
    async fn admit(&self, request: &Request, call: &Call<'_>) -> Result<(), Refusal> {
        let Some(signature) = http::query(request, "signature")? else {
            orgs::enter(request, call, self.org).await?;
            return Ok(());
        };
        let expires = http::query(request, "expires")?
            .and_then(|expires| expires.parse::<i64>().ok())
            .ok_or_else(Refusal::not_found)?;
        if !signing::signed(key_of(call)?, self.message(expires).as_bytes(), &signature) {
            return Err(Refusal::not_found());
        }
        if expires <= call.now {
            return Err(Refusal::new(
                410,
                "This link has expired: ask for a new one.",
            ));
        }
        Ok(())
    }
}

/// The API's own key, `SECRETS_KEY`, which signs the links to assets' files; a 500 without it.
fn key_of<'a>(call: &'a Call<'_>) -> Result<&'a str, Refusal> {
    call.secrets_key
        .as_deref()
        .ok_or_else(|| Refusal::internal("SECRETS_KEY is not set"))
}

/// `POST /v1/orgs/<org>/assets?name=&purpose=&source=&sourceUrl=`: adds a file to the library,
/// by the member: its bytes as the body, its type as `Content-Type`, its size as
/// `Content-Length`, and what it is for as its `purpose`, never guessed; it came from an upload
/// unless `source` says otherwise (`url`, with the `sourceUrl` it was fetched from). Its bytes go
/// to R2, then its row to D1. A 400 for no name or a name over 200 characters, no purpose, no
/// type, or a `url` source with no address; a 411 with no size, a 413 for over 100 MB, what one
/// request carries (a bigger file goes in parts: assets/uploads.rs).
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let name = named(http::query(request, "name")?)
        .map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
    let purpose: Purpose = http::query_as(request, "purpose")?.ok_or_else(|| {
        Refusal::bad_request(
            "Say what it is for as its purpose: content, design-system or reference.",
        )
    })?;
    let mime = request
        .headers()
        .get("Content-Type")?
        .and_then(|header| mime(&header))
        .ok_or_else(|| Refusal::bad_request("Give the file's type as its Content-Type."))?;
    let bytes = request
        .headers()
        .get("Content-Length")?
        .and_then(|header| header.trim().parse::<u64>().ok())
        .filter(|bytes| *bytes > 0)
        .ok_or_else(|| Refusal::new(411, "Give the file's size as its Content-Length."))?;
    if bytes > MAX_REQUEST_BYTES {
        return Err(Refusal::new(
            413,
            "A file sent whole is at most 100 MB: send a bigger one in parts.",
        ));
    }
    let source: Source = http::query_as(request, "source")?.unwrap_or(Source::Upload);
    let source_url = filled(http::query(request, "sourceUrl")?);
    if source == Source::Url && source_url.is_none() {
        return Err(Refusal::bad_request(
            "Give the address it was fetched from as its sourceUrl.",
        ));
    }

    let id = random::id()?;
    let stream = FixedLengthStream::wrap(request.stream()?, bytes);
    call.files
        .put(file_key(org, &id), stream)
        .http_metadata(HttpMetadata {
            content_type: Some(mime.clone()),
            ..HttpMetadata::default()
        })
        .execute()
        .await?;
    let asset = NewAsset {
        id: &id,
        member: &entered.user,
        name: &name,
        mime: &mime,
        bytes: bytes as i64,
        purpose,
        source,
        source_url: source_url.as_deref(),
    };
    let added = call.db.assets().add(org, &asset, call.now).await?;
    Ok(http::json(201, &added)?)
}

/// `GET /v1/orgs/<org>/assets`: a page of the org's library, the latest added first, kept to a
/// `kind`, a `purpose`, those `shipped` (`true`) or not (`false`), a content `tag`, and those
/// holding every word of `search` in their name, note or alt text, each when given.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let kind: Option<Kind> = http::query_as(request, "kind")?;
    let purpose: Option<Purpose> = http::query_as(request, "purpose")?;
    let shipped = match http::query(request, "shipped")?.as_deref() {
        None => None,
        Some("true") => Some(true),
        Some("false") => Some(false),
        Some(_) => return Err(Refusal::bad_request("`shipped` is true or false.")),
    };
    let tag = http::query(request, "tag")?;
    let words = http::words(request, "search")?;
    let filter = Filter {
        kind,
        purpose,
        shipped,
        tag: tag.as_deref(),
        words: &words,
    };
    let asked = http::page(request)?;
    let page = call
        .db
        .assets()
        .page(org, &filter, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/assets/<id>`: one asset.
pub async fn get(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let asset = call
        .db
        .assets()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &asset)?)
}

/// `GET /v1/orgs/<org>/assets/<id>/file`: the asset's bytes, of its type; with a `Range` of one
/// span of bytes, only those (206), so a video plays from anywhere. Never changing, they may be
/// kept as long as wanted. Read as a member, or through a link (`…/link`) with no session. A 416
/// for a range past its end.
pub async fn file(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    Linked { org, asset: id }.admit(request, call).await?;
    let asset = call
        .db
        .assets()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let size = asset.bytes as u64;
    let asked = request.headers().get("Range")?;
    let span = match asked.as_deref() {
        None => None,
        Some(asked) => Some(span(asked, size).ok_or_else(|| {
            Refusal::new(
                416,
                format!("The file has {size} bytes: ask for some of them."),
            )
        })?),
    };
    let mut get = call.files.get(file_key(org, id));
    if let Some((start, end)) = span {
        get = get.range(Range::OffsetWithLength {
            offset: start,
            length: end - start + 1,
        });
    }
    let object = get
        .execute()
        .await?
        .ok_or_else(|| Refusal::internal(format!("asset {id}'s file is not in R2")))?;
    let body = object
        .body()
        .ok_or_else(|| Refusal::internal(format!("asset {id}'s file has no body")))?;
    let headers = Headers::new();
    headers.set("Content-Type", &asset.mime)?;
    headers.set("Accept-Ranges", "bytes")?;
    headers.set("Cache-Control", "private, max-age=31536000, immutable")?;
    let status = match span {
        Some((start, end)) => {
            headers.set("Content-Length", &(end - start + 1).to_string())?;
            headers.set("Content-Range", &format!("bytes {start}-{end}/{size}"))?;
            206
        }
        None => {
            headers.set("Content-Length", &size.to_string())?;
            200
        }
    };
    Ok(Response::from_body(body.response_body()?)?
        .with_headers(headers)
        .with_status(status))
}

/// `GET /v1/orgs/<org>/assets/<id>/link`: an address of the asset's file needing no session, for
/// a player that can't send one (a `<video>` streams by its `src` alone): `{ "path":
/// "/v1/orgs/o-1/assets/a-1/file?expires=…&signature=…", "expires": 1767229200000 }`, from the
/// API's own address, which the caller knows (the Worker may not: `wrangler dev` sees
/// `http://localhost`, its port dropped). A 404 for no such asset.
pub async fn link(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    call.db
        .assets()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let link = Linked { org, asset: id }.link(call)?;
    Ok(http::json(200, &link)?)
}

/// `PUT /v1/orgs/<org>/assets/<id>`: renames an asset, changes what it is for, marks it shipped
/// (gone out in a post before Xsocial knew) or not, writes or takes off its note or its alt
/// text, or gives it content tags in place of those it had; each part left out stays. A 404 for
/// no such asset; a 400 for a blank name, one over 200 characters, a note over 2,000 or alt text
/// over 1,000, a reference that would be shipped, or a tag that isn't the org's, given twice, or
/// past 20.
pub async fn update(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: AssetChange = http::body(request).await?;
    let current = call
        .db
        .assets()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let refused = |problem: String| Refusal::bad_request(sentence(&problem));
    let name = body
        .name
        .map(|name| named(Some(name)))
        .transpose()
        .map_err(refused)?;
    let note = body
        .note
        .map(|note| bounded(note, "a note", MAX_NOTE))
        .transpose()
        .map_err(refused)?;
    let alt = body
        .alt
        .map(|alt| bounded(alt, "alt text", MAX_ALT))
        .transpose()
        .map_err(refused)?;
    let shipped_now = current.shipped_at.is_some();
    if let Some(problem) = shipping_problem(
        body.purpose.unwrap_or(current.purpose),
        body.shipped.unwrap_or(shipped_now),
        body.shipped == Some(true),
    ) {
        return Err(Refusal::bad_request(sentence(problem)));
    }
    if let Some(tags) = &body.tag_ids {
        if let Some(problem) = ids_problem(tags, "tags", MAX_TAGS, "an asset") {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        if let Some(tag) = call.db.content_tags().missing(org, tags).await?.first() {
            return Err(Refusal::bad_request(format!("No such tag: {tag}.")));
        }
    }
    let change = Change {
        name: name.as_deref(),
        purpose: body.purpose,
        shipped: body.shipped,
        note: note.as_ref().map(Option::as_deref),
        alt: alt.as_ref().map(Option::as_deref),
        tags: body.tag_ids.as_deref(),
    };
    let changed = call
        .db
        .assets()
        .update(org, id, &change, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &changed)?)
}

/// `DELETE /v1/orgs/<org>/assets/<id>`: forgets an asset, and its bytes with it. An idea that
/// shows it shows it missing. A 409 saying why for one something holds (its `inUse`): shipped
/// in a published post, in a post on Publora, or a ref's file, which deleting it would take it
/// out of.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let assets = call.db.assets();
    if !assets.remove(org, id).await? {
        // None deleted: there is none (a 404), or something holds it (a 409 saying what).
        let held = assets
            .find(org, id)
            .await?
            .ok_or_else(Refusal::not_found)?
            .in_use;
        return Err(match held {
            Some(held) => Refusal::new(409, held.why()),
            None => Refusal::not_found(),
        });
    }
    call.files.delete(file_key(org, id)).await?;
    Ok(http::done()?)
}

// --- What the routes share -----------------------------------------------------------------

/// Where in R2 an asset's bytes are: `orgs/<org>/assets/<asset>`.
pub fn file_key(org: &str, asset: &str) -> String {
    format!("orgs/{org}/assets/{asset}")
}

/// Why an asset can't be `purpose` and `shipped` together, or `None` when it can: someone
/// else's (a reference) never goes out in the org's posts. `marking` says the change marks it
/// shipped, rather than it having shipped already.
///
/// | purpose         | shipped | marking | problem                                    |
/// | --------------- | ------- | ------- | ------------------------------------------ |
/// | content         | yes     | any     | `None`                                     |
/// | reference       | no      | no      | `None`                                     |
/// | reference       | yes     | yes     | "a reference never ships: …"               |
/// | reference       | yes     | no      | "it has shipped, so it is the org's own: …" |
fn shipping_problem(purpose: Purpose, shipped: bool, marking: bool) -> Option<&'static str> {
    if purpose != Purpose::Reference || !shipped {
        return None;
    }
    if marking {
        return Some("a reference never ships: it is someone else's, kept to learn from");
    }
    Some("it has shipped, so it is the org's own: it can't be a reference")
}

/// Words that may be taken off, as kept: trimmed, none when blank; why they can't be: over
/// `max` characters ("a note is at most 2000 characters").
fn bounded(words: Option<String>, what: &str, max: usize) -> Result<Option<String>, String> {
    let words = filled(words);
    if words
        .as_ref()
        .is_some_and(|words| words.chars().count() > max)
    {
        return Err(format!("{what} is at most {max} characters"));
    }
    Ok(words)
}

/// A file's name as kept, trimmed; why it can't be: none, or over 200 characters.
fn named(name: Option<String>) -> Result<String, String> {
    let name = filled(name).ok_or("give the file's name")?;
    if name.chars().count() > MAX_NAME {
        return Err(format!("a file's name is at most {MAX_NAME} characters"));
    }
    Ok(name)
}

/// A file's MIME type from a `Content-Type`, lower-cased, without its parameters; `None` for one
/// that isn't a type/subtype.
///
/// | Content-Type                 | type              |
/// | ---------------------------- | ----------------- |
/// | `image/PNG`                  | `image/png`       |
/// | `text/plain; charset=utf-8`  | `text/plain`      |
/// | `png`, `/png`, ``            | `None`            |
fn mime(header: &str) -> Option<String> {
    let mime = header.split(';').next()?.trim().to_ascii_lowercase();
    let (top, sub) = mime.split_once('/')?;
    (!top.is_empty() && !sub.is_empty() && mime.len() <= 200).then_some(mime)
}

/// The first and last byte a `Range` header asks of a file of `size` bytes, inclusive; `None`
/// for one this route can't give: not of bytes, of several spans, or starting past the end. An
/// end past the end is the end.
///
/// | Range            | size | span          |
/// | ---------------- | ---- | ------------- |
/// | `bytes=0-99`     | 1000 | 0–99          |
/// | `bytes=900-`     | 1000 | 900–999       |
/// | `bytes=-100`     | 1000 | 900–999       |
/// | `bytes=0-5000`   | 1000 | 0–999         |
/// | `bytes=1000-`    | 1000 | `None`        |
/// | `bytes=0-1,5-9`  | 1000 | `None`        |
fn span(range: &str, size: u64) -> Option<(u64, u64)> {
    let asked = range.trim().strip_prefix("bytes=")?;
    if asked.contains(',') || size == 0 {
        return None;
    }
    let (start, end) = asked.split_once('-')?;
    let last = size - 1;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let suffix: u64 = suffix.parse().ok()?;
            (size.saturating_sub(suffix), last)
        }
        (start, "") => (start.parse().ok()?, last),
        (start, end) => (start.parse().ok()?, end.parse::<u64>().ok()?.min(last)),
    };
    (start <= end && start <= last).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_files_type_without_its_parameters() {
        assert_eq!(mime("image/PNG").as_deref(), Some("image/png"));
        assert_eq!(
            mime("text/plain; charset=utf-8").as_deref(),
            Some("text/plain")
        );
        for refused in ["png", "/png", "image/", ""] {
            assert_eq!(mime(refused), None, "{refused}");
        }
    }

    #[test]
    fn gives_the_span_of_bytes_a_range_asks() {
        assert_eq!(span("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(span("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(span("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(span("bytes=-5000", 1000), Some((0, 999)));
        assert_eq!(span("bytes=0-5000", 1000), Some((0, 999)));
        for refused in [
            "bytes=1000-",
            "bytes=0-1,5-9",
            "bytes=9-1",
            "items=0-9",
            "bytes=a-",
        ] {
            assert_eq!(span(refused, 1000), None, "{refused}");
        }
    }

    #[test]
    fn never_ships_someone_elses_asset() {
        assert_eq!(shipping_problem(Purpose::Content, true, true), None);
        assert_eq!(shipping_problem(Purpose::DesignSystem, true, false), None);
        assert_eq!(shipping_problem(Purpose::Reference, false, false), None);
        assert!(
            shipping_problem(Purpose::Reference, true, true)
                .is_some_and(|problem| problem.starts_with("a reference never ships"))
        );
        assert!(
            shipping_problem(Purpose::Reference, true, false)
                .is_some_and(|problem| problem.starts_with("it has shipped"))
        );
    }

    #[test]
    fn names_a_file_trimmed_up_to_200_characters() {
        assert_eq!(
            named(Some(" team.png ".to_string())),
            Ok("team.png".to_string())
        );
        assert!(named(Some("  ".to_string())).is_err());
        assert!(named(None).is_err());
        assert!(named(Some("x".repeat(201))).is_err());
    }
}
