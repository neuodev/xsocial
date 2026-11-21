//! Publications (routes.rs; docs/content.md, §4.5): the org's posts, kept by its Publora (or, for
//! an org developing with it, the pretend one: src/posts.rs), with what Publora has no place for
//! kept here (models/publications.rs): who drafted each, its idea, refs and tags, and which file
//! of the library each of its media is. The org's: any member drafts, reads, changes, attaches to,
//! sends and deletes them. Publora sends them; nothing here holds one waiting (unlike the
//! engagements, which our publisher paces). Every route enters the org first (orgs.rs, `enter`):
//! a 404 for anyone outside it.
//!
//! ```text
//! GET    /v1/orgs/<org>/publications?status=&from=      a page, the latest made first (scheduled: soonest)
//! GET    /v1/orgs/<org>/publications?after=&before=     those timed within, a calendar's weeks
//! POST   /v1/orgs/<org>/publications                    { "content": "…", "channels": ["linkedin-…"], … }
//! GET    /v1/orgs/<org>/publications/<id>
//! PUT    /v1/orgs/<org>/publications/<id>               { "content": "…", "refIds": [], … }
//! DELETE /v1/orgs/<org>/publications/<id>
//! POST   /v1/orgs/<org>/publications/<id>/media         { "assetId": "…" }
//! DELETE /v1/orgs/<org>/publications/<id>/media/<media>
//! POST   /v1/orgs/<org>/publications/<id>/schedule      { "at": 1772373600000 }, or again to reschedule
//! POST   /v1/orgs/<org>/publications/<id>/publish       now
//! POST   /v1/orgs/<org>/publications/<id>/unschedule    back to a draft
//! ```

use serde::Deserialize;
use worker::{FixedLengthStream, Request, Response};
use xsocial_core::channels::Platform;
use xsocial_core::publications::{
    MediumKind, NewPublication, Publication, PublicationChange, PublicationPage, Schedule, Status,
    iso_of, unsendable, when_problem,
};
use xsocial_core::refs::filled;

use crate::Call;
use crate::assets::file_key;
use crate::boosts::{self, BoostToPlan};
use crate::content::ids_problem;
use crate::http::{self, Refusal, sentence};
use crate::orgs;
use crate::posts::{Posts, posts_of};
use crate::publora::{NewPost, PostChange, Sending, Span, Upload};

/// The longest text a publication holds, in characters: Facebook's, the most any platform takes;
/// each platform's own is checked as it is written (core's `problems`).
const MAX_CONTENT: usize = 63_206;

/// The longest first comment, in characters, as Publora takes one.
const MAX_COMMENT: usize = 25_000;

/// The most channels a publication goes out on at once.
const MAX_CHANNELS: usize = 20;

/// The most refs, tags and files a publication is drafted with.
const MAX_LINKED: usize = 20;

/// How many publications a page holds; and a page of a span's (a calendar's weeks), which
/// comes whole in one as a rule.
const PAGE: u32 = 20;
const SPAN_PAGE: u32 = 100;

/// The longest span a list keeps to: a month's view and the days around it, 62 days.
const LONGEST_SPAN_MS: i64 = 62 * 24 * 60 * 60 * 1000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Attaching {
    asset_id: String,
}

/// `GET /v1/orgs/<org>/publications`: a page of the org's publications, the latest made first
/// (the scheduled, soonest first: the order they go out in), of a `status` when given, timed
/// between `after` and `before` when given (milliseconds, both ends in: a calendar's weeks, a
/// page of 100), from the page `from` names (the previous page's `next`). A 400 for one end of
/// a span without the other, one backwards, or one over 62 days.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let status: Option<Status> = http::query_as(request, "status")?;
    let span = span_of(request)?;
    // The page asked for: Publora numbers them, so our cursor is that number ("2"), opaque to
    // the caller.
    let page = match http::query(request, "from")? {
        None => 1,
        Some(from) => from
            .parse::<u32>()
            .ok()
            .filter(|page| *page >= 1)
            .ok_or_else(|| Refusal::bad_request("`from` isn't a page of this list."))?,
    };
    let posts = posts_of(call, org).await?;
    // Publora's word for the status: ours with an underscore ("partially_published").
    let word = status.map(|status| status.as_str().replace('-', "_"));
    // A span's list comes whole in one page as a rule (a calendar's weeks); any other, 20 at a time.
    let limit = if span.is_some() { SPAN_PAGE } else { PAGE };
    let listed = posts
        .list(word.as_deref(), (page, limit), span.as_ref())
        .await?;

    // Each with what D1 knows of it (its idea and tags); one in a status Publora added since is
    // left out.
    let ids: Vec<String> = listed
        .posts
        .iter()
        .map(|post| post.post_group_id.clone())
        .collect();
    let ours = call.db.publications().ours(org, &ids).await?;
    let publications = listed
        .posts
        .into_iter()
        .filter_map(|post| {
            let known = ours
                .iter()
                .find(|(id, _)| *id == post.post_group_id)
                .map(|(_, ours)| ours.clone())
                .unwrap_or_default();
            post.listed(known.idea_id, known.tags)
        })
        .collect();
    let next = listed
        .pagination
        .has_next_page
        .then(|| (listed.pagination.page + 1).to_string());
    Ok(http::json(200, &PublicationPage { publications, next })?)
}

/// `POST /v1/orgs/<org>/publications`: drafts a publication in Publora (no time: a draft), by the
/// member, from an idea and refs if given, with content tags, the library's files attached. The
/// publication, whole.
///
/// A 400, drafting nothing, for no text, a text over 63,206 characters, a first comment over
/// 25,000, no channel or over 20, a channel given twice or on a platform we don't publish to, an
/// idea, ref, tag or file that isn't the org's, a file Publora takes none of (it takes images,
/// videos and PDFs), or over 20 of any. A file that can't be put in after the draft is made
/// leaves the draft, saying why (502).
pub async fn create(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: NewPublication = http::body(request).await?;

    // Its words and channels, then what it links to, each the org's; the files each of a kind
    // Publora takes.
    let content = text_of(&body.content)?;
    let first_comment = comment_of(body.first_comment.as_deref())?;
    channels_problem(&body.channels)?;
    if let Some(idea) = &body.idea_id
        && call.db.ideas().find(org, idea).await?.is_none()
    {
        return Err(Refusal::bad_request(format!("No such idea: {idea}.")));
    }
    linked_problem(call, org, &body.ref_ids, &body.tag_ids).await?;
    if let Some(problem) = ids_problem(&body.asset_ids, "files", MAX_LINKED, "a publication") {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    let mut files = Vec::with_capacity(body.asset_ids.len());
    for asset_id in &body.asset_ids {
        files.push(file_of(call, org, asset_id).await?);
    }

    // Drafted in Publora, then known here: its source, refs and tags, then each file put in and
    // linked to the library's.
    let posts = posts_of(call, org).await?;
    let new = NewPost {
        content: &content,
        platforms: &body.channels,
        first_comment: first_comment.as_deref(),
    };
    let id = posts.create(&new).await?;
    let publications = call.db.publications();
    publications
        .save(org, &id, &entered.user, body.idea_id.as_deref(), call.now)
        .await?;
    publications
        .link(org, &id, Some(&body.ref_ids), Some(&body.tag_ids))
        .await?;
    for (asset_id, kind) in files {
        attach(call, org, &posts, &id, &asset_id, kind).await?;
    }
    Ok(http::json(200, &whole(call, org, &posts, &id).await?)?)
}

/// `GET /v1/orgs/<org>/publications/<id>`: one publication, whole: Publora's, with what we know
/// of it. A 404 when Publora has none of that id.
pub async fn get(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let posts = posts_of(call, org).await?;
    Ok(http::json(200, &whole(call, org, &posts, id).await?)?)
}

/// `PUT /v1/orgs/<org>/publications/<id>`: changes a publication still being written (a draft,
/// or one waiting for its time): its text, channels and first comment in Publora, its refs and
/// tags here; each part given replaces what it had, one left out keeps it, an empty first
/// comment takes it off. The publication, whole. A 404 for none of that id; a 400 for one that
/// went out or failed, and as for drafting.
pub async fn change(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: PublicationChange = http::body(request).await?;

    // Each part given, checked as when drafting.
    let content = body.content.as_deref().map(text_of).transpose()?;
    let first_comment = body
        .first_comment
        .as_deref()
        .map(|first| comment_of(Some(first)))
        .transpose()?;
    if let Some(channels) = &body.channels {
        channels_problem(channels)?;
    }
    let none: Vec<String> = Vec::new();
    linked_problem(
        call,
        org,
        body.ref_ids.as_ref().unwrap_or(&none),
        body.tag_ids.as_ref().unwrap_or(&none),
    )
    .await?;

    // Only one still being written changes; then Publora's parts there, ours here.
    let posts = posts_of(call, org).await?;
    editable(&posts, id).await?;
    let change = PostChange {
        content: content.as_deref(),
        platforms: body.channels.as_deref(),
        first_comment: first_comment.as_ref().map(Option::as_deref),
        sending: None,
    };
    posts.update(id, &change).await?;
    call.db
        .publications()
        .link(org, id, body.ref_ids.as_deref(), body.tag_ids.as_deref())
        .await?;
    Ok(http::json(200, &whole(call, org, &posts, id).await?)?)
}

/// `DELETE /v1/orgs/<org>/publications/<id>`: deletes a publication in Publora, and all we know
/// of it. A 404 when neither had it.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let posts = posts_of(call, org).await?;
    let deleted = posts.delete(id).await?;
    let forgotten = call.db.publications().remove(org, id).await?;
    if !deleted && !forgotten {
        return Err(Refusal::not_found());
    }
    // Gone, its boost's waiting parts have no post to engage on, and what was chosen and
    // written of it nothing to plan.
    boosts::cancel_boost(call, org, id).await?;
    call.db.boost_choices().remove(org, id).await?;
    call.db.boost_comments().remove_all(org, id).await?;
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/publications/<id>/media`: puts a file of the library into a publication
/// still being written (Publora's rule: one waiting for its time goes back to draft). The
/// publication, whole. A 404 for none of that id; a 400 for one that went out, a file that isn't
/// the org's, or one Publora takes none of.
pub async fn add_medium(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Attaching = http::body(request).await?;
    let (asset_id, kind) = file_of(call, org, &body.asset_id).await?;
    let posts = posts_of(call, org).await?;
    editable(&posts, id).await?;
    attach(call, org, &posts, id, &asset_id, kind).await?;
    Ok(http::json(200, &whole(call, org, &posts, id).await?)?)
}

/// `DELETE /v1/orgs/<org>/publications/<id>/media/<media>`: takes a medium off a publication
/// still being written. The publication, whole. A 404 for none of either id.
pub async fn remove_medium(
    org: &str,
    id: &str,
    media: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let posts = posts_of(call, org).await?;
    editable(&posts, id).await?;
    if !posts.remove_medium(media).await? {
        return Err(Refusal::not_found());
    }
    call.db.publications().detach(org, id, media).await?;
    Ok(http::json(200, &whole(call, org, &posts, id).await?)?)
}

/// `POST /v1/orgs/<org>/publications/<id>/schedule`: schedules a publication still being written
/// at a time (`{ "at": 1772373600000 }`), or reschedules one waiting for its time; Publora sends
/// it then. The publication, whole. A 400 for a time past, under a minute ahead or over a year
/// (core's `when_problem`), for one that went out, and for one that breaks a limit on any of its
/// platforms (core's `unsendable`), saying which; a 409 while a comment of its boost waits to be
/// written or approved (boosts/comments.rs); a 404 for none of that id.
pub async fn schedule(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let body: Schedule = http::body(request).await?;

    // A time it can be sent at, written as Publora takes one.
    if let Some(problem) = when_problem(body.at, call.now) {
        return Err(Refusal::bad_request(sentence(problem)));
    }
    let time = iso_of(body.at).ok_or_else(|| Refusal::bad_request("That isn't a time."))?;

    // A publication still being written, fitting every platform it goes out on; then sent, and
    // its boost planned for when it goes out (moved with it, rescheduled).
    let posts = posts_of(call, org).await?;
    let publication_before_sending = find_sendable(call, org, &posts, id).await?;
    boosts::comments::refuse_unapproved_comments(call, org, &publication_before_sending).await?;
    posts.send(id, Sending::At(time)).await?;
    let scheduled_publication = whole(call, org, &posts, id).await?;
    let boost_to_plan = BoostToPlan {
        org,
        publication: &scheduled_publication,
        posted_at: body.at,
        previous_posted_at: publication_before_sending.scheduled_at,
    };
    boosts::plan_boost(call, &boost_to_plan).await?;
    Ok(http::json(200, &scheduled_publication)?)
}

/// `POST /v1/orgs/<org>/publications/<id>/publish`: sends a publication still being written now,
/// at Publora's time. The publication, whole, as Publora has it then (going out, or out). A 400
/// for one that went out, or breaks a limit on any of its platforms; a 409 while a comment of its
/// boost waits to be written or approved; a 404 for none of that id.
pub async fn publish(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let posts = posts_of(call, org).await?;
    let publication_before_sending = find_sendable(call, org, &posts, id).await?;
    boosts::comments::refuse_unapproved_comments(call, org, &publication_before_sending).await?;
    posts.send(id, Sending::Now).await?;
    // Its boost planned from now, moved here when it was scheduled for later.
    let published_publication = whole(call, org, &posts, id).await?;
    let boost_to_plan = BoostToPlan {
        org,
        publication: &published_publication,
        posted_at: call.now,
        previous_posted_at: publication_before_sending.scheduled_at,
    };
    boosts::plan_boost(call, &boost_to_plan).await?;
    Ok(http::json(200, &published_publication)?)
}

/// `POST /v1/orgs/<org>/publications/<id>/unschedule`: takes a scheduled publication back to a
/// draft, so it waits for no time. The publication, whole; a draft already stays one. A 400 for
/// one that went out, is going out or failed; a 404 for none of that id.
pub async fn unschedule(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let posts = posts_of(call, org).await?;
    let publication = whole(call, org, &posts, id).await?;
    match publication.status {
        Status::Draft => Ok(http::json(200, &publication)?),
        Status::Scheduled => {
            posts.send(id, Sending::Draft).await?;
            // Waiting for no time, its boost waits for nothing.
            boosts::cancel_boost(call, org, id).await?;
            Ok(http::json(200, &whole(call, org, &posts, id).await?)?)
        }
        _ => Err(Refusal::bad_request(
            "This publication went out, or is going out: it can't go back to a draft.",
        )),
    }
}

// --- What the routes share -----------------------------------------------------------------

/// The span a list keeps to, from `?after=&before=` (milliseconds, both ends in), as Publora
/// takes one; none when neither is given. A 400 for one without the other, one that isn't a
/// moment, one backwards, or one over 62 days.
///
/// | after         | before        | span                                                      |
/// | ------------- | ------------- | --------------------------------------------------------- |
/// | none          | none          | none                                                      |
/// | 1772323200000 | 1772928000000 | 2026-03-01T00:00:00.000Z to 2026-03-08T00:00:00.000Z      |
/// | 1772323200000 | none          | 400: "Give `after` and `before` together."                |
/// | 1772928000000 | 1772323200000 | 400: "`before` must come after `after`."                  |
fn span_of(request: &Request) -> Result<Option<Span>, Refusal> {
    let moment = |name: &str| -> Result<Option<i64>, Refusal> {
        http::query(request, name)?
            .map(|text| {
                text.parse::<i64>()
                    .map_err(|_| Refusal::bad_request(format!("`{name}` isn't a moment.")))
            })
            .transpose()
    };
    let (after, before) = match (moment("after")?, moment("before")?) {
        (None, None) => return Ok(None),
        (Some(after), Some(before)) => (after, before),
        _ => return Err(Refusal::bad_request("Give `after` and `before` together.")),
    };

    // Forward, and no longer than a month's view and the days around it.
    if before <= after {
        return Err(Refusal::bad_request("`before` must come after `after`."));
    }
    if before - after > LONGEST_SPAN_MS {
        return Err(Refusal::bad_request("A span covers 62 days at most."));
    }

    // In Publora's words; a moment it can't write is no moment.
    let written =
        |at: i64| iso_of(at).ok_or_else(|| Refusal::bad_request(format!("{at} isn't a moment.")));
    Ok(Some(Span {
        from: written(after)?,
        to: written(before)?,
    }))
}

/// The publication `id`, as it is before it is sent, if it is still being written and fits every
/// one of its platforms: a 404 for none of that id, a 400 for one that went out, or one breaking
/// a limit, saying which ("It can't go out yet: X takes 280 characters; this is 312.").
async fn find_sendable(
    call: &Call<'_>,
    org: &str,
    posts: &Posts<'_>,
    id: &str,
) -> Result<Publication, Refusal> {
    let publication = whole(call, org, posts, id).await?;
    if !publication.status.editable() {
        return Err(Refusal::bad_request(
            "This publication went out, or failed: it can't be sent again.",
        ));
    }
    if let Some(problem) = unsendable(&publication) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    Ok(publication)
}

/// `org`'s publication `id`, whole, read from wherever its publications live, for a route of
/// another domain holding none of its `Posts` (boosts.rs). As [`whole`] refuses; a 409 for an
/// org with no Publora key yet.
pub(crate) async fn find_publication(
    call: &Call<'_>,
    org: &str,
    id: &str,
) -> Result<Publication, Refusal> {
    let posts = posts_of(call, org).await?;
    whole(call, org, &posts, id).await
}

/// The publication `id`, whole: Publora's group with what we know of it. A 404 for none of that
/// id; a 502 for one in a status Publora has added since, which we can't read.
async fn whole(
    call: &Call<'_>,
    org: &str,
    posts: &Posts<'_>,
    id: &str,
) -> Result<Publication, Refusal> {
    let group = posts.get(id).await?.ok_or_else(Refusal::not_found)?;
    let ours = call.db.publications().ours_of(org, id).await?;
    group
        .publication(ours)
        .ok_or_else(|| Refusal::new(502, "Publora answered a status Xsocial doesn't know yet."))
}

/// Refuses a change to the publication `id` unless it is still being written: a 404 for none of
/// that id, a 400 for one that went out, is going out or failed.
async fn editable(posts: &Posts<'_>, id: &str) -> Result<(), Refusal> {
    let group = posts.get(id).await?.ok_or_else(Refusal::not_found)?;
    let still = Status::of_publora(&group.status).is_some_and(Status::editable);
    if !still {
        return Err(Refusal::bad_request(
            "This publication went out, or failed: it can't be changed now.",
        ));
    }
    Ok(())
}

/// Puts the library's file `asset_id` (of Publora's `kind`) into the publication `id`, from R2,
/// and links the medium to it.
async fn attach(
    call: &Call<'_>,
    org: &str,
    posts: &Posts<'_>,
    id: &str,
    asset_id: &str,
    kind: MediumKind,
) -> Result<(), Refusal> {
    let asset = call
        .db
        .assets()
        .find(org, asset_id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    // Its bytes, from R2, as the library keeps them (src/assets.rs): streamed on to Publora,
    // never read whole, so a video past the Worker's 128 MB goes too.
    let object = call
        .files
        .get(file_key(org, asset_id))
        .execute()
        .await?
        .ok_or_else(|| Refusal::internal(format!("asset {asset_id}'s file is not in R2")))?;
    let stream = object
        .body()
        .ok_or_else(|| Refusal::internal(format!("asset {asset_id}'s file has no body")))?
        .stream()?;
    let upload = Upload {
        name: &asset.name,
        mime: &asset.mime,
        file: FixedLengthStream::wrap(stream, object.size()),
    };
    let media_id = posts.upload(id, upload, kind.as_str()).await?;
    call.db
        .publications()
        .attach(org, id, &media_id, asset_id)
        .await?;
    Ok(())
}

/// The library's file `asset_id` as one to put into a publication: its id and Publora's kind
/// for it. A 400 for none of that id, or one Publora takes none of.
async fn file_of(
    call: &Call<'_>,
    org: &str,
    asset_id: &str,
) -> Result<(String, MediumKind), Refusal> {
    let asset =
        call.db.assets().find(org, asset_id).await?.ok_or_else(|| {
            Refusal::bad_request(format!("No such file in the library: {asset_id}."))
        })?;
    let kind = MediumKind::of(&asset.mime).ok_or_else(|| {
        Refusal::bad_request(format!(
            "{} can't go in a post: Publora takes images, videos and PDFs.",
            asset.name
        ))
    })?;
    Ok((asset.id, kind))
}

/// A publication's text as kept: as written (its lines and spaces are the post's), refused when
/// blank or over 63,206 characters.
fn text_of(content: &str) -> Result<String, Refusal> {
    if content.trim().is_empty() {
        return Err(Refusal::bad_request("Write something to post."));
    }
    if content.chars().count() > MAX_CONTENT {
        return Err(Refusal::bad_request(format!(
            "A post holds at most {MAX_CONTENT} characters."
        )));
    }
    Ok(content.to_string())
}

/// A first comment as kept: trimmed, none when blank (which takes one off); refused over 25,000
/// characters.
fn comment_of(first: Option<&str>) -> Result<Option<String>, Refusal> {
    let first = filled(first.map(str::to_string));
    if first
        .as_ref()
        .is_some_and(|first| first.chars().count() > MAX_COMMENT)
    {
        return Err(Refusal::bad_request(format!(
            "A first comment holds at most {MAX_COMMENT} characters."
        )));
    }
    Ok(first)
}

/// Refuses channels a publication can't go out on: none, over 20, one given twice, or one on a
/// platform we don't publish to ("myspace-1").
fn channels_problem(channels: &[String]) -> Result<(), Refusal> {
    if let Some(problem) = ids_problem(channels, "channels", MAX_CHANNELS, "a publication") {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    if channels.is_empty() {
        return Err(Refusal::bad_request("Choose a channel to post on."));
    }
    if let Some(unknown) = channels
        .iter()
        .find(|channel| Platform::of(channel).is_none())
    {
        return Err(Refusal::bad_request(format!(
            "{unknown} isn't a channel Xsocial posts on."
        )));
    }
    Ok(())
}

/// Refuses refs or tags that aren't the org's, given twice, or over 20.
async fn linked_problem(
    call: &Call<'_>,
    org: &str,
    ref_ids: &[String],
    tag_ids: &[String],
) -> Result<(), Refusal> {
    if let Some(problem) = ids_problem(ref_ids, "refs", MAX_LINKED, "a publication") {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    if let Some(problem) = ids_problem(tag_ids, "tags", MAX_LINKED, "a publication") {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    let found = call.db.refs().found(org, ref_ids).await?;
    if let Some(missing) = ref_ids
        .iter()
        .find(|id| !found.iter().any(|saved| saved.id == **id))
    {
        return Err(Refusal::bad_request(format!("No such ref: {missing}.")));
    }
    if let Some(tag) = call.db.content_tags().missing(org, tag_ids).await?.first() {
        return Err(Refusal::bad_request(format!("No such tag: {tag}.")));
    }
    Ok(())
}
