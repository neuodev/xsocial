//! What each member keeps for the agent to know them by (routes.rs): the files they uploaded and
//! the pages they linked to, each saved once as a file, their bytes in R2. The member's desktop
//! fetches the pages and reads the files from disk; each of the member's desktops mirrors them
//! into its own knowledge folder, which Claude Code reads (desktop/src-tauri/src/knowledge.rs).
//! A file or link of another member's is a 404.
//!
//! ```text
//! GET    /v1/orgs/<org>/knowledge             { "files": [{ "name", "bytes", "updatedAt" }],
//!                                               "links": [{ "id", "url", "title", "file", … }] }
//! PUT    /v1/orgs/<org>/files                 { "name": "cv.pdf", "data": "JVBE…" }  an upload
//! GET    /v1/orgs/<org>/files?name=cv.pdf     { "data": "JVBE…" }
//! DELETE /v1/orgs/<org>/files?name=cv.pdf
//! POST   /v1/orgs/<org>/links                 { "url", "title", "extension": "md", "fetchedAt",
//!                                               "data" }                    a page, saved
//! GET    /v1/orgs/<org>/links/<id>/body       { "data": "IyBBYm91dA…" }
//! DELETE /v1/orgs/<org>/links/<id>
//! ```

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use worker::{Request, Response};

use crate::Call;
use crate::http::{self, Refusal};
use crate::models::knowledge::{File, Link, NewLink};
use crate::orgs;
use crate::random;

/// The largest file, or saved page: 10 MB, as the desktop takes them (its knowledge.rs).
const MAX_BYTES: usize = 10 * 1024 * 1024;

#[derive(Serialize)]
struct Kept {
    files: Vec<File>,
    links: Vec<Link>,
}

/// A file's bytes, in base64.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Data {
    data: String,
}

/// `PUT /v1/orgs/<org>/files`: a file, by its name, and its bytes in base64.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Upload {
    name: String,
    data: String,
}

/// `POST /v1/orgs/<org>/links`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Fetched {
    url: String,
    #[serde(default)]
    title: Option<String>,
    /// `md` for a page read as Markdown, `pdf` for a PDF kept as it was.
    extension: String,
    fetched_at: i64,
    data: String,
}

/// `GET /v1/orgs/<org>/knowledge`: the member's files, by name, and links, the latest first.
pub async fn show(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let knowledge = call.db.knowledge();
    let kept = Kept {
        files: knowledge.files(org, &entered.user).await?,
        links: knowledge.links(org, &entered.user).await?,
    };
    Ok(http::json(200, &kept)?)
}

/// `PUT /v1/orgs/<org>/files`: the member's file, uploaded, in the place of one of its name. A
/// 400 for a name that is no plain file's, an empty file or one over 10 MB.
pub async fn put_file(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Upload = http::body(request).await?;
    let name = plain(&body.name)?;
    let bytes = sized(&body.data)?;
    let size = bytes.len();
    call.files
        .put(file_key(org, &entered.user, name), bytes)
        .execute()
        .await?;
    let file = call
        .db
        .knowledge()
        .put_file(org, &entered.user, name, size, call.now)
        .await?;
    Ok(http::json(200, &file)?)
}

/// `GET /v1/orgs/<org>/files?name=`: the member's file `name`, its bytes in base64.
pub async fn file(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let name = named(request)?;
    let name = name.as_str();
    if !call
        .db
        .knowledge()
        .has_file(org, &entered.user, name)
        .await?
    {
        return Err(Refusal::not_found());
    }
    body(call, &file_key(org, &entered.user, name)).await
}

/// `DELETE /v1/orgs/<org>/files?name=`: forgets the member's file `name`.
pub async fn remove_file(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let name = named(request)?;
    let name = name.as_str();
    if !call
        .db
        .knowledge()
        .remove_file(org, &entered.user, name)
        .await?
    {
        return Err(Refusal::not_found());
    }
    call.files
        .delete(file_key(org, &entered.user, name))
        .await?;
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/links`: a page the member linked to, as their desktop fetched it, saved:
/// a new link, or the one of the same address fetched again, keeping its id. A 400 for an
/// address that is no web page's, a kind of file other than Markdown or PDF, an empty page or
/// one over 10 MB.
pub async fn save_link(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Fetched = http::body(request).await?;
    let url = body.url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(Refusal::bad_request("A link is a web page's address."));
    }
    if body.extension != "md" && body.extension != "pdf" {
        return Err(Refusal::bad_request(
            "A page is saved as Markdown or a PDF.",
        ));
    }
    let bytes = sized(&body.data)?;
    let id = random::id()?;
    let title = body
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty());
    let new = NewLink {
        id: &id,
        url,
        title,
        extension: &body.extension,
        fetched_at: body.fetched_at,
    };
    let link = call
        .db
        .knowledge()
        .save_link(org, &entered.user, &new, call.now)
        .await?;
    call.files
        .put(link_key(org, &entered.user, &link.file), bytes)
        .execute()
        .await?;
    Ok(http::json(200, &link)?)
}

/// `GET /v1/orgs/<org>/links/<id>/body`: the saved page of the member's link `id`, in base64.
pub async fn link_body(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let link = call
        .db
        .knowledge()
        .link(org, &entered.user, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    body(call, &link_key(org, &entered.user, &link.file)).await
}

/// `DELETE /v1/orgs/<org>/links/<id>`: forgets the member's link `id`, and its saved page.
pub async fn remove_link(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let knowledge = call.db.knowledge();
    let link = knowledge
        .link(org, &entered.user, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    knowledge.remove_link(org, &entered.user, id).await?;
    call.files
        .delete(link_key(org, &entered.user, &link.file))
        .await?;
    Ok(http::done()?)
}

// --- What the actions share -----------------------------------------------------------------

/// Where a member's uploaded file is in R2: `orgs/<org>/members/<member>/files/<name>`.
pub fn file_key(org: &str, member: &str, name: &str) -> String {
    format!("orgs/{org}/members/{member}/files/{name}")
}

/// Where a member's saved page is in R2: `orgs/<org>/members/<member>/links/<file>`.
pub fn link_key(org: &str, member: &str, file: &str) -> String {
    format!("orgs/{org}/members/{member}/links/{file}")
}

/// The `?name=` of a file asked for; a 400 without one.
fn named(request: &Request) -> Result<String, Refusal> {
    http::query(request, "name")?.ok_or_else(|| Refusal::bad_request("Say which file: `name`."))
}

/// `name` as a plain file's: 1 to 255 characters, no folder, nothing hidden; else a 400.
/// "cv.pdf" → "cv.pdf"; "../cv.pdf", ".env" → refused.
fn plain(name: &str) -> Result<&str, Refusal> {
    let plain = !name.is_empty()
        && name.chars().count() <= 255
        && !name.contains('/')
        && !name.contains('\\')
        && !name.starts_with('.');
    if !plain {
        return Err(Refusal::bad_request(
            "A file has a plain name: no folder, not hidden.",
        ));
    }
    Ok(name)
}

/// `data`'s bytes: valid base64, of 1 byte to 10 MB; else a 400.
fn sized(data: &str) -> Result<Vec<u8>, Refusal> {
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| Refusal::bad_request("The file is not valid base64."))?;
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err(Refusal::bad_request("A file holds 1 byte to 10 MB."));
    }
    Ok(bytes)
}

/// The bytes at `key` in R2, answered in base64; a 404 when they are gone.
async fn body(call: &Call<'_>, key: &str) -> Result<Response, Refusal> {
    let object = call
        .files
        .get(key)
        .execute()
        .await?
        .ok_or_else(Refusal::not_found)?;
    let bytes = match object.body() {
        Some(body) => body.bytes().await?,
        None => Vec::new(),
    };
    Ok(http::json(
        200,
        &Data {
            data: STANDARD.encode(bytes),
        },
    )?)
}
