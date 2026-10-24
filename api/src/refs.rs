//! Refs (routes.rs): what the org's members save to learn from for their own posts
//! (docs/content.md, §4.2), of four kinds: LinkedIn posts, from a page the Chrome extension's
//! panel lists or from the leads' activities; links, whose pages' text is kept in R2
//! ([`page_key`]) to read again; texts; and images of the library, with what the user says of
//! them (a title, an address, a source), which they change. The org's: any member saves one,
//! brings it up to date, notes it, tags it or removes it. Every route enters the org first (orgs.rs, `enter`): a 404
//! for anyone outside it. The shapes are packages/core's (`refs`), as on the desktop.
//!
//! ```text
//! GET    /v1/orgs/<org>/refs?kind=&tag=&search=&from=&limit=   a page, the latest saved first
//! POST   /v1/orgs/<org>/refs              { "urn": "urn:li:activity:…", "url": "…", "author": { … }, … }
//! POST   /v1/orgs/<org>/refs/add          { "activities": [{ "id": "…" }], "links": [ … ], "texts": [ … ], "images": [ … ], "tagIds": [ … ] }
//! POST   /v1/orgs/<org>/refs/among        { "urns": ["urn:li:activity:…", …] }
//! GET    /v1/orgs/<org>/refs/<id>
//! GET    /v1/orgs/<org>/refs/<id>/page    a link's page, as text
//! PUT    /v1/orgs/<org>/refs/<id>         { "title": "Stripe's pricing page", "url": "", "source": "Stripe's blog" }
//! PUT    /v1/orgs/<org>/refs/<id>/note    { "note": "Open with a question, like this." }
//! PUT    /v1/orgs/<org>/refs/<id>/tags    { "tagIds": ["…"] }
//! DELETE /v1/orgs/<org>/refs/<id>
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::activities::Kind as ActivityKind;
use xsocial_core::assets::Kind as AssetKind;
use xsocial_core::refs::{
    Author, Counts, NewActivityRef, NewImage, NewLink, NewRefs, NewText, Post, Posted, RefChange,
    filled, media_of, post_urn_in,
};

use crate::Call;
use crate::content::ids_problem;
use crate::http::{self, Refusal, sentence};
use crate::models::activities::Activity;
use crate::models::refs::{Change, Filter, Kind, NewPost, Ref};
use crate::orgs;
use crate::random;

/// The most posts a page is asked about at once.
const MAX_URNS: usize = 100;

/// The longest note, in characters.
const MAX_NOTE: usize = 2000;

/// The most refs one request saves, of every kind together.
const MAX_ADDED: usize = 50;

/// The most content tags a ref has.
const MAX_TAGS: usize = 20;

/// The longest text saved as a ref, in characters, as an idea's.
const MAX_TEXT: usize = 20_000;

/// The longest address, title, site or description of a link, in characters.
const MAX_LINE: usize = 2048;

/// The most characters of a link's page kept: a long article's, with room to spare.
const MAX_PAGE: usize = 500_000;

/// How precisely a lead's post's time is known: to the second, as the scrape gives it.
const SECOND: i64 = 1000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Urns {
    urns: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Note {
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Tags {
    tag_ids: Vec<String>,
}

#[derive(Serialize)]
struct Refs {
    refs: Vec<Ref>,
}

/// A link's page as text: `{ "text": "Hiring at Acme\n\nWe…" }`.
#[derive(Serialize)]
struct Page {
    text: String,
}

/// `POST /v1/orgs/<org>/refs`: saves a post a page shows as a ref of the org's, or, saved
/// already, brings it up to date with what the page shows now. Its words are trimmed, a blank
/// one none. A 400 for a URN that is not a LinkedIn post's, or a time not rounded to a positive
/// unit.
pub async fn save(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let post: Post = http::body(request).await?;
    if let Some(problem) = post.problem() {
        return Err(Refusal::bad_request(problem));
    }
    let post = NewPost::from(post.tidy());
    let id = random::id()?;
    let id = call
        .db
        .refs()
        .save_post(org, &id, &entered.user, &post, call.now)
        .await?;
    Ok(http::json(200, &saved(call, org, &id).await?)?)
}

/// `GET /v1/orgs/<org>/refs`: a page of the org's refs, the latest saved first, kept to a
/// `kind`, a content `tag`, and those holding every word of `search` (in their text, title,
/// site, author, note or address), each when given.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let kind: Option<Kind> = http::query_as(request, "kind")?;
    let tag = http::query(request, "tag")?;
    let words = http::words(request, "search")?;
    let filter = Filter {
        kind,
        tag: tag.as_deref(),
        words: &words,
    };
    let asked = http::page(request)?;
    let page = call
        .db
        .refs()
        .page(org, &filter, asked.from.as_deref(), asked.limit)
        .await?;
    Ok(http::json(200, &page)?)
}

/// `GET /v1/orgs/<org>/refs/<id>`: one ref.
pub async fn get(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let found = call
        .db
        .refs()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &found)?)
}

/// `GET /v1/orgs/<org>/refs/<id>/page`: a link's page as the text it was saved with, to read
/// again. A 404 for no such ref, or one with no page kept (a post, a text, a page that could not
/// be read).
pub async fn page(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let found = call
        .db
        .refs()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    if found.page_length.is_none() {
        return Err(Refusal::not_found());
    }
    let object = call
        .files
        .get(page_key(org, id))
        .execute()
        .await?
        .ok_or_else(Refusal::not_found)?;
    let body = object
        .body()
        .ok_or_else(|| Refusal::internal(format!("ref {id}'s page has no body")))?;
    let text = body.text().await?;
    Ok(http::json(200, &Page { text })?)
}

/// `POST /v1/orgs/<org>/refs/add`: saves many refs at once, by the member: leads' activities
/// (a post as itself; a comment or reaction as the post it was on, a comment as its note when
/// none is given), links whose pages were read (their text kept in R2), texts, and images of the
/// library, with the content tags given on each. One saved already (a post by its URN, a link by
/// its address, an image by its asset) is brought up to date, and keeps its tags. The refs
/// saved, in the order given (once each).
///
/// A 400, saving none, for more than 50 at once, an activity, an asset, or a tag, that isn't
/// the org's, an activity whose post isn't known, an asset that isn't an image, a link or an
/// image's address that isn't http(s), a blank text, or anything too long (a text over 20,000
/// characters, a note over 2,000, a page over 500,000, an image's title or source over 2,048).
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: NewRefs = http::body(request).await?;
    let asked = body.activities.len() + body.links.len() + body.texts.len() + body.images.len();
    if asked > MAX_ADDED {
        return Err(Refusal::bad_request(format!(
            "Save at most {MAX_ADDED} refs at once."
        )));
    }
    if let Some(problem) = ids_problem(&body.tag_ids, "tags", MAX_TAGS, "a ref") {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    if let Some(tag) = call
        .db
        .content_tags()
        .missing(org, &body.tag_ids)
        .await?
        .first()
    {
        return Err(Refusal::bad_request(format!("No such tag: {tag}.")));
    }
    let posts = posts(call, org, &body.activities).await?;
    let links = body
        .links
        .into_iter()
        .map(link)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
    let texts = body
        .texts
        .into_iter()
        .map(text)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
    let images = body
        .images
        .into_iter()
        .map(image)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
    for image in &images {
        let asset = call.db.assets().find(org, &image.asset_id).await?;
        if let Some(problem) = picture_problem(&image.asset_id, asset.map(|asset| asset.kind)) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
    }

    let refs = call.db.refs();
    let mut ids: Vec<String> = Vec::with_capacity(asked);
    for post in &posts {
        let id = random::id()?;
        ids.push(
            refs.save_post(org, &id, &entered.user, post, call.now)
                .await?,
        );
    }
    for link in &links {
        let id = random::id()?;
        let length = link.page.as_deref().map(|page| page.chars().count() as i64);
        let id = refs
            .save_link(org, &id, &entered.user, link, length, call.now)
            .await?;
        if let Some(page) = &link.page {
            call.files
                .put(page_key(org, &id), page.clone())
                .execute()
                .await?;
        }
        ids.push(id);
    }
    for text in &texts {
        let id = random::id()?;
        ids.push(
            refs.save_text(org, &id, &entered.user, text, call.now)
                .await?,
        );
    }
    for image in &images {
        let id = random::id()?;
        ids.push(
            refs.save_image(org, &id, &entered.user, image, call.now)
                .await?,
        );
    }
    let mut once: Vec<String> = Vec::with_capacity(ids.len());
    for id in ids {
        if !once.contains(&id) {
            once.push(id);
        }
    }
    refs.add_tags(org, &once, &body.tag_ids).await?;
    let mut found = refs.found(org, &once).await?;
    found.sort_by_key(|saved| once.iter().position(|id| *id == saved.id));
    Ok(http::json(200, &Refs { refs: found })?)
}

/// `POST /v1/orgs/<org>/refs/among`: the refs among the posts a page shows, by their URNs, in
/// the page's order; none for posts never saved. What the extension's panel marks "Saved".
pub async fn among(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Urns = http::body(request).await?;
    if body.urns.len() > MAX_URNS {
        return Err(Refusal::bad_request(format!(
            "Ask about at most {MAX_URNS} posts at once."
        )));
    }
    let mut refs = call.db.refs().among(org, &body.urns).await?;
    refs.sort_by_key(|saved| {
        body.urns
            .iter()
            .position(|urn| Some(urn) == saved.urn.as_ref())
    });
    Ok(http::json(200, &Refs { refs })?)
}

/// `PUT /v1/orgs/<org>/refs/<id>/note`: writes the note on a ref: why it was saved, what to take
/// from it. Trimmed; a blank one, or none, takes it off. A 400 for one over 2,000 characters.
pub async fn note(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Note = http::body(request).await?;
    let note = noted(body.note).map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
    let noted = call
        .db
        .refs()
        .set_note(org, id, note.as_deref())
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &noted)?)
}

/// `PUT /v1/orgs/<org>/refs/<id>/tags`: gives a ref these content tags, in place of those it
/// had. A 404 for no such ref; a 400 for a tag that isn't the org's, one given twice, or more
/// than 20.
pub async fn tags(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Tags = http::body(request).await?;
    if let Some(problem) = ids_problem(&body.tag_ids, "tags", MAX_TAGS, "a ref") {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    if let Some(tag) = call
        .db
        .content_tags()
        .missing(org, &body.tag_ids)
        .await?
        .first()
    {
        return Err(Refusal::bad_request(format!("No such tag: {tag}.")));
    }
    let tagged = call
        .db
        .refs()
        .set_tags(org, id, &body.tag_ids, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &tagged)?)
}

/// `DELETE /v1/orgs/<org>/refs/<id>`: forgets a ref, and a link's page with it.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if !call.db.refs().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    call.files.delete(page_key(org, id)).await?;
    Ok(http::done()?)
}

// --- What the routes share -----------------------------------------------------------------

/// Where in R2 a link's page is kept, as text: `orgs/<org>/refs/<ref>.txt`.
pub fn page_key(org: &str, saved: &str) -> String {
    format!("orgs/{org}/refs/{saved}.txt")
}

/// `org`'s ref `id`, just saved.
async fn saved(call: &Call<'_>, org: &str, id: &str) -> Result<Ref, Refusal> {
    call.db
        .refs()
        .find(org, id)
        .await?
        .ok_or_else(|| Refusal::internal(format!("ref {id} was saved but is not there")))
}

/// The posts the org's activities `asked` are, or were on, to save; a 400 for one that isn't the
/// org's, or whose post isn't known.
async fn posts(
    call: &Call<'_>,
    org: &str,
    asked: &[NewActivityRef],
) -> Result<Vec<NewPost>, Refusal> {
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<&str> = asked.iter().map(|activity| activity.id.as_str()).collect();
    let ids = serde_json::to_string(&ids)
        .map_err(|error| Refusal::internal(format!("activity ids: {error}")))?;
    let found = call.db.activities().among(org, &ids, call.now).await?;
    asked
        .iter()
        .map(|activity| {
            let held = found
                .iter()
                .find(|held| held.id == activity.id)
                .ok_or_else(|| {
                    Refusal::bad_request(format!("No such activity: {}.", activity.id))
                })?;
            let note = noted(activity.note.clone())
                .map_err(|problem| Refusal::bad_request(sentence(&problem)))?;
            post_of(held, note).map_err(|problem| Refusal::bad_request(sentence(&problem)))
        })
        .collect()
}

/// The post a lead's activity saves as a ref, with `note` (checked) if given: a post as itself,
/// the lead its author; a comment or reaction as the post it was on, by its author, saying what
/// the lead did with it, a comment as its note when none is given. Why it can't be saved when
/// its post isn't known (no link names it).
///
/// | activity                              | ref                                                    |
/// | ------------------------------------- | ------------------------------------------------------ |
/// | Jane's post `…activity-7348…`, 9 likes | `urn:li:activity:7348…`, by Jane, 9 reactions         |
/// | Jane's comment "Great point" on Bob's  | Bob's post, "Jane Doe commented on this", note "Jane Doe commented: Great point" |
/// | Jane's reaction to Bob's post          | Bob's post, "Jane Doe reacted to this", no note        |
pub fn post_of(activity: &Activity, note: Option<String>) -> Result<NewPost, String> {
    let lead = activity.lead_name.as_deref().unwrap_or("A lead");
    let target = activity.target.as_ref();
    let url = match activity.kind {
        ActivityKind::Post => Some(activity.url.as_str()),
        ActivityKind::Comment | ActivityKind::Reaction => target.map(|target| target.url.as_str()),
    };
    let urn = url
        .and_then(post_urn_in)
        .or_else(|| post_urn_in(&activity.url))
        .ok_or_else(|| format!("activity {}'s post isn't known", activity.id))?;
    let url = url.unwrap_or(&activity.url).to_string();
    let media = media_of(&activity.media);
    let activity_id = Some(activity.id.clone());
    match activity.kind {
        ActivityKind::Post => Ok(NewPost {
            urn,
            url,
            author: Author {
                name: activity.lead_name.clone(),
                url: Some(activity.lead_url.clone()),
                picture_url: activity.lead_picture.clone(),
                headline: None,
            },
            context: None,
            text: filled(activity.text.clone()),
            media,
            counts: activity
                .engagement
                .as_ref()
                .map_or_else(Counts::default, |counted| Counts {
                    reactions: Some(counted.reactions),
                    comments: Some(counted.comments),
                    reposts: Some(counted.shares),
                }),
            posted: activity.occurred_at.map(|at| Posted {
                at,
                precision: SECOND,
            }),
            page_url: None,
            activity_id,
            note,
        }),
        ActivityKind::Comment | ActivityKind::Reaction => {
            let commented = activity.kind == ActivityKind::Comment;
            let did = if commented {
                "commented on"
            } else {
                "reacted to"
            };
            let comment = filled(activity.text.clone())
                .filter(|_| commented)
                .map(|comment| format!("{lead} commented: {comment}"));
            Ok(NewPost {
                urn,
                url,
                author: Author {
                    name: filled(target.and_then(|target| target.author.clone())),
                    url: filled(target.and_then(|target| target.author_url.clone())),
                    picture_url: filled(target.and_then(|target| target.author_picture.clone())),
                    headline: None,
                },
                context: Some(format!("{lead} {did} this")),
                text: filled(target.and_then(|target| target.text.clone())),
                media,
                counts: Counts::default(),
                posted: None,
                page_url: None,
                activity_id,
                note: note.or(comment),
            })
        }
    }
}

/// A link to save, its words trimmed (blank ones none); why it can't be: an address that isn't
/// http(s), or anything too long.
///
/// | link                                   | result                                     |
/// | -------------------------------------- | ------------------------------------------ |
/// | `https://acme.com/a`, title " Hiring " | saved, title "Hiring"                      |
/// | `ftp://acme.com/a`                     | "ftp://acme.com/a isn't a web page's address" |
/// | a 500,001-character page               | "a page is kept to 500000 characters"      |
fn link(link: NewLink) -> Result<NewLink, String> {
    let url = link.url.trim().to_string();
    if !(url.starts_with("https://") || url.starts_with("http://"))
        || url.contains(char::is_whitespace)
    {
        return Err(format!("{url} isn't a web page's address"));
    }
    let line = |words: Option<String>, what: &str| -> Result<Option<String>, String> {
        let words = filled(words);
        if words
            .as_ref()
            .is_some_and(|words| words.chars().count() > MAX_LINE)
        {
            return Err(format!("a link's {what} is at most {MAX_LINE} characters"));
        }
        Ok(words)
    };
    if url.chars().count() > MAX_LINE {
        return Err(format!("a link's address is at most {MAX_LINE} characters"));
    }
    let page = filled(link.page);
    if page
        .as_ref()
        .is_some_and(|page| page.chars().count() > MAX_PAGE)
    {
        return Err(format!("a page is kept to {MAX_PAGE} characters"));
    }
    Ok(NewLink {
        url,
        title: line(link.title, "title")?,
        site: line(link.site, "site")?,
        image_url: line(link.image_url, "picture")?,
        description: line(link.description, "description")?,
        page,
        note: noted(link.note)?,
    })
}

/// A text to save, trimmed; why it can't be: blank, over 20,000 characters, or a source that
/// isn't an http(s) address.
fn text(text: NewText) -> Result<NewText, String> {
    let words = filled(Some(text.text)).ok_or("a text ref needs its words")?;
    if words.chars().count() > MAX_TEXT {
        return Err(format!("a text ref is at most {MAX_TEXT} characters"));
    }
    let url = filled(text.url);
    if let Some(url) = &url
        && !(url.starts_with("https://") || url.starts_with("http://"))
    {
        return Err(format!("{url} isn't a web page's address"));
    }
    Ok(NewText {
        text: words,
        url,
        note: noted(text.note)?,
    })
}

/// An image to save, what the user says of it trimmed (a blank part none); why it can't be: an
/// address that isn't http(s), or a part over 2,048 characters (a note, 2,000).
///
/// | image                                      | result                                       |
/// | ------------------------------------------ | -------------------------------------------- |
/// | title " Stripe's pricing ", source "  "    | saved, title "Stripe's pricing", no source   |
/// | url "stripe.com/pricing"                   | "stripe.com/pricing isn't a web page's address" |
fn image(image: NewImage) -> Result<NewImage, String> {
    Ok(NewImage {
        asset_id: image.asset_id,
        title: lined(image.title, "an image's title")?,
        url: addressed(image.url)?,
        source: lined(image.source, "an image's source")?,
        note: noted(image.note)?,
    })
}

/// Why the library's `asset` (its kind; `None` when the org has no such asset) can't be saved as
/// an image ref: none of that id, or not an image.
///
/// | asset            | problem                         |
/// | ---------------- | ------------------------------- |
/// | an image         | none                            |
/// | a video, a file  | "<id> is a video, not an image" |
/// | none             | "no such asset: <id>"           |
fn picture_problem(id: &str, asset: Option<AssetKind>) -> Option<String> {
    match asset {
        Some(AssetKind::Image) => None,
        Some(kind) => Some(format!("{id} is a {}, not an image", kind.as_str())),
        None => Some(format!("no such asset: {id}")),
    }
}

/// `PUT /v1/orgs/<org>/refs/<id>`: changes what the user says of an image ref: its title (what
/// it is), an address it goes with and where it comes from (`RefChange`), each part given
/// replacing what it had, an empty one taking it off. A 404 for no such ref, or one that isn't
/// an image's (a post, a link and a text are as they were saved); a 400 as for saving one.
pub async fn change(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: RefChange = http::body(request).await?;
    let refused = |problem: String| Refusal::bad_request(sentence(&problem));
    let title = body
        .title
        .map(|title| lined(Some(title), "an image's title"))
        .transpose()
        .map_err(refused)?;
    let url = body
        .url
        .map(|url| addressed(Some(url)))
        .transpose()
        .map_err(refused)?;
    let source = body
        .source
        .map(|source| lined(Some(source), "an image's source"))
        .transpose()
        .map_err(refused)?;
    let change = Change {
        title: title.as_ref().map(Option::as_deref),
        url: url.as_ref().map(Option::as_deref),
        source: source.as_ref().map(Option::as_deref),
    };
    let changed = call
        .db
        .refs()
        .change(org, id, &change, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &changed)?)
}

/// A line the user wrote (`what` it is, for the refusal), trimmed, none when blank; why it can't
/// be: over 2,048 characters.
fn lined(words: Option<String>, what: &str) -> Result<Option<String>, String> {
    let words = filled(words);
    if words
        .as_ref()
        .is_some_and(|words| words.chars().count() > MAX_LINE)
    {
        return Err(format!("{what} is at most {MAX_LINE} characters"));
    }
    Ok(words)
}

/// An address the user gave, trimmed, none when blank; why it can't be: not http(s), or over
/// 2,048 characters.
fn addressed(url: Option<String>) -> Result<Option<String>, String> {
    let url = lined(url, "an address")?;
    if let Some(url) = &url
        && (!(url.starts_with("https://") || url.starts_with("http://"))
            || url.contains(char::is_whitespace))
    {
        return Err(format!("{url} isn't a web page's address"));
    }
    Ok(url)
}

/// A note as kept: trimmed, none when blank; why it can't be: over 2,000 characters.
fn noted(note: Option<String>) -> Result<Option<String>, String> {
    let note = filled(note);
    if note
        .as_ref()
        .is_some_and(|note| note.chars().count() > MAX_NOTE)
    {
        return Err(format!("a note is at most {MAX_NOTE} characters"));
    }
    Ok(note)
}

#[cfg(test)]
mod tests {
    use xsocial_core::media::Media as Held;

    use super::*;
    use crate::models::activities::{Engagement, Target};

    const POST: &str =
        "https://www.linkedin.com/posts/jane_hiring-activity-7348743038074089472-AbCd";
    const BOBS: &str = "https://www.linkedin.com/feed/update/urn:li:activity:9/";

    /// Jane Doe's activity of `kind`: her own post, or her comment or reaction on Bob's.
    fn activity(kind: ActivityKind) -> Activity {
        let on_bobs = kind != ActivityKind::Post;
        Activity {
            id: "a".to_string(),
            lead_id: "lead".to_string(),
            lead_name: Some("Jane Doe".to_string()),
            lead_url: "https://www.linkedin.com/in/jane-doe".to_string(),
            lead_picture: None,
            owner_id: "u".to_string(),
            kind,
            url: if on_bobs {
                "https://l/c".to_string()
            } else {
                POST.to_string()
            },
            text: (kind != ActivityKind::Reaction).then(|| " Great point ".to_string()),
            occurred_at: Some(1_000),
            target: on_bobs.then(|| Target {
                url: BOBS.to_string(),
                text: Some("Hire slowly".to_string()),
                author: Some("Bob".to_string()),
                author_picture: None,
                author_url: None,
            }),
            media: Held::default(),
            summary: None,
            importance: None,
            tags: Vec::new(),
            engagement: Some(Engagement {
                reactions: 9,
                comments: 2,
                shares: 1,
                kinds: Vec::new(),
                counted_at: 1,
            }),
            created_at: 1,
            settled_at: None,
            snoozed_until: None,
            proposal_id: None,
            proposal_status: None,
        }
    }

    #[test]
    fn saves_a_leads_post_as_itself() {
        let post = post_of(&activity(ActivityKind::Post), None).unwrap();

        assert_eq!(post.urn, "urn:li:activity:7348743038074089472");
        assert_eq!(post.author.name.as_deref(), Some("Jane Doe"));
        assert_eq!(post.text.as_deref(), Some("Great point"));
        assert_eq!(post.counts.reactions, Some(9));
        assert_eq!(post.counts.reposts, Some(1));
        assert_eq!(post.posted.map(|posted| posted.at), Some(1_000));
        assert_eq!((post.context, post.note), (None, None));
        assert_eq!(post.activity_id.as_deref(), Some("a"));
    }

    #[test]
    fn saves_a_comment_as_the_post_it_was_on_with_the_comment_as_its_note() {
        let post = post_of(&activity(ActivityKind::Comment), None).unwrap();

        assert_eq!(post.urn, "urn:li:activity:9");
        assert_eq!(post.url, BOBS);
        assert_eq!(post.author.name.as_deref(), Some("Bob"));
        assert_eq!(post.text.as_deref(), Some("Hire slowly"));
        assert_eq!(post.context.as_deref(), Some("Jane Doe commented on this"));
        assert_eq!(
            post.note.as_deref(),
            Some("Jane Doe commented: Great point")
        );
        assert_eq!(post.counts, Counts::default());

        let noted = post_of(&activity(ActivityKind::Comment), Some("Mine".to_string())).unwrap();
        assert_eq!(noted.note.as_deref(), Some("Mine"), "a note given wins");
    }

    #[test]
    fn saves_a_reaction_as_the_post_it_was_on_without_a_note() {
        let post = post_of(&activity(ActivityKind::Reaction), None).unwrap();

        assert_eq!(post.urn, "urn:li:activity:9");
        assert_eq!(post.context.as_deref(), Some("Jane Doe reacted to this"));
        assert_eq!(post.note, None);
    }

    #[test]
    fn refuses_an_activity_whose_post_no_link_names() {
        let mut unknown = activity(ActivityKind::Post);
        unknown.url = "https://www.linkedin.com/in/jane-doe/recent-activity/".to_string();

        assert_eq!(
            post_of(&unknown, None).map(|post| post.urn),
            Err("activity a's post isn't known".to_string())
        );
    }

    fn new_link(url: &str) -> NewLink {
        NewLink {
            url: url.to_string(),
            title: Some(" Hiring ".to_string()),
            site: None,
            image_url: None,
            description: Some("  ".to_string()),
            page: Some("Hiring at Acme".to_string()),
            note: None,
        }
    }

    #[test]
    fn takes_a_web_pages_link_trimmed() {
        let saved = link(new_link(" https://acme.com/a ")).unwrap();
        assert_eq!(saved.url, "https://acme.com/a");
        assert_eq!(saved.title.as_deref(), Some("Hiring"));
        assert_eq!(saved.description, None);

        for url in ["ftp://acme.com/a", "acme.com", "https://acme.com/a b"] {
            assert!(link(new_link(url)).is_err(), "{url}");
        }
        let mut long = new_link("https://acme.com/a");
        long.page = Some("x".repeat(MAX_PAGE + 1));
        assert_eq!(
            link(long).map(|link| link.url),
            Err("a page is kept to 500000 characters".to_string())
        );
    }

    #[test]
    fn takes_a_texts_words_and_a_web_source() {
        let text_of = |words: &str, url: Option<&str>| {
            text(NewText {
                text: words.to_string(),
                url: url.map(str::to_string),
                note: None,
            })
        };

        assert_eq!(text_of(" Hire slowly ", None).unwrap().text, "Hire slowly");
        assert!(text_of("Hire slowly", Some("https://book.com")).is_ok());
        assert!(text_of("  ", None).is_err());
        assert!(text_of("Hire slowly", Some("a book")).is_err());
        assert!(text_of(&"x".repeat(MAX_TEXT + 1), None).is_err());
    }

    #[test]
    fn takes_what_the_user_says_of_an_image_trimmed_and_only_an_image() {
        let image_of = |title: &str, url: Option<&str>, source: &str| {
            image(NewImage {
                asset_id: "a".to_string(),
                title: Some(title.to_string()),
                url: url.map(str::to_string),
                source: Some(source.to_string()),
                note: None,
            })
        };

        let saved = image_of(" Stripe's pricing ", None, "  ").unwrap();
        assert_eq!(
            (saved.title.as_deref(), saved.source),
            (Some("Stripe's pricing"), None)
        );
        assert!(image_of("Pricing", Some("https://stripe.com/pricing"), "Stripe").is_ok());
        assert_eq!(
            image_of("Pricing", Some("stripe.com/pricing"), "Stripe").map(|image| image.url),
            Err("stripe.com/pricing isn't a web page's address".to_string())
        );
        assert!(image_of(&"x".repeat(MAX_LINE + 1), None, "Stripe").is_err());

        assert_eq!(picture_problem("a", Some(AssetKind::Image)), None);
        assert_eq!(
            picture_problem("a", Some(AssetKind::Video)).as_deref(),
            Some("a is a video, not an image")
        );
        assert_eq!(
            picture_problem("a", None).as_deref(),
            Some("no such asset: a")
        );
    }
}
