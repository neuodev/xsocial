//! A boost's comments (routes.rs; docs/advocacy.md, §5): each advocate's comment on each of a
//! publication's LinkedIn posts, written on the draft before it goes out (by the agent, on the
//! desktop of the member pressing "Write comments"; or by hand), then approved by a member.
//! Which comments a boost needs are its comment slots (boosts.rs, [`list_planned_slots`]): each
//! advocate committing to one, on each LinkedIn post but their own, unless left out. Scheduling
//! or publishing is refused while one of them is missing or waits to be approved
//! ([`refuse_unapproved_comments`]); scheduled, each approved one is a part of the boost.
//!
//! ```text
//! GET  /v1/orgs/<org>/publications/<id>/boost/comments  { "postText": "…", "slots": [{ "advocateId": "…", "channel": "linkedin-acme",
//!                                                         "comment": { "id": "…", "text": "…", "approvedAt": null, … } | null, "outdated": false }] }
//! PUT  /v1/orgs/<org>/publications/<id>/boost/comments  { "comments": [{ "advocateId": "…", "channel": "linkedin-acme", "text": "…" }] }:
//!                                                         the writer's, each waiting to be approved (never over an approved one); the slots
//! PUT  /v1/orgs/<org>/boost-comments/<id>               { "text": "…", "approved": true }: a member's edit (approved), the agent's revision
//!                                                         (not); its publication's slots
//! POST /v1/orgs/<org>/boost-comments/approve            { "ids": ["…"] }: those waiting approved; { "approved": 2 }
//! ```
//!
//! A publication is the org's, so any member of it writes, edits and approves its comments.

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::engagements::{MAX_COMMENT_CHARS, Part};
use xsocial_core::publications::Publication;

use crate::Call;
use crate::boosts::{BoostAt, list_planned_slots, read_boost_inputs};
use crate::http::{self, Refusal};
use crate::models::boosts::comments::{
    BoostComment, CommentEdit, CommentsToApprove, CommentsToSave, WrittenComment,
};
use crate::orgs;
use crate::publications;
use crate::random;

/// A boost's comments as the routes answer them: the post's text now, and each comment slot.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CommentSlots {
    post_text: String,
    slots: Vec<CommentSlot>,
}

/// One comment the boost needs: whose, on which post, its comment once written, and whether the
/// post's text changed since it was.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CommentSlot {
    advocate_id: String,
    channel: String,
    comment: Option<BoostComment>,
    outdated: bool,
}

/// `PUT …/publications/<id>/boost/comments`' body: the comments the writer wrote.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenComments {
    comments: Vec<WrittenCommentBody>,
}

/// One comment the writer wrote: for whom, on which post, and what it says.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WrittenCommentBody {
    advocate_id: String,
    channel: String,
    text: String,
}

/// `PUT /boost-comments/<id>`'s body: the comment's text, approved (a member's own edit) or not
/// (the agent's revision, back to approve).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommentEditBody {
    text: String,
    approved: bool,
}

/// `POST /boost-comments/approve`'s body.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApprovalBody {
    ids: Vec<String>,
}

/// `POST /boost-comments/approve`'s answer: how many were waiting, now approved.
#[derive(Serialize)]
struct Approval {
    approved: usize,
}

/// Where a route on one comment points: the org, and the comment's id.
pub struct BoostCommentAt<'a> {
    pub org: &'a str,
    pub comment: &'a str,
}

/// `GET …/publications/<id>/boost/comments`: the comments its boost needs, each as written so
/// far. A 404 for no such publication.
pub async fn get_boost_comments(
    boost_at: &BoostAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, boost_at.org).await?;
    let publication =
        publications::find_publication(call, boost_at.org, boost_at.publication).await?;
    Ok(http::json(
        200,
        &read_comment_slots(call, boost_at.org, &publication).await?,
    )?)
}

/// `PUT …/publications/<id>/boost/comments`: keeps the writer's comments, each for the post's
/// text now, waiting to be approved; one already approved stays as it was. A 400 for a comment
/// the boost doesn't need (an advocate not committing to one, a post not the publication's) or
/// a text empty or over LinkedIn's limit; a 404 for no such publication.
pub async fn save_boost_comments(
    boost_at: &BoostAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let org = boost_at.org;
    orgs::enter(request, call, org).await?;
    let body: WrittenComments = http::body(request).await?;
    let publication = publications::find_publication(call, org, boost_at.publication).await?;
    let slots = read_comment_slots(call, org, &publication).await?.slots;

    // Each for a slot, its text as kept, its id the one written there before or a new one.
    let mut checked_comments = Vec::with_capacity(body.comments.len());
    for written in &body.comments {
        let slot = slots
            .iter()
            .find(|slot| slot.advocate_id == written.advocate_id && slot.channel == written.channel)
            .ok_or_else(|| {
                Refusal::bad_request(
                    "A comment is for an advocate or a post this boost has none for.",
                )
            })?;
        let id = match &slot.comment {
            Some(comment) => comment.id.clone(),
            None => random::id()?,
        };
        checked_comments.push((id, check_comment_text(&written.text)?, written));
    }
    let written_comments: Vec<WrittenComment<'_>> = checked_comments
        .iter()
        .map(|(id, text, written)| WrittenComment {
            id,
            advocate_id: &written.advocate_id,
            channel: &written.channel,
            text,
        })
        .collect();
    let comments_to_save = CommentsToSave {
        publication: &publication.id,
        post_text: &publication.content,
        comments: &written_comments,
        now: call.now,
    };
    call.db
        .boost_comments()
        .save_written(org, &comments_to_save)
        .await?;
    Ok(http::json(
        200,
        &read_comment_slots(call, org, &publication).await?,
    )?)
}

/// `PUT /boost-comments/<id>`: writes the comment's text, approved by the member (their own
/// edit) or waiting to be (the agent's revision); its publication's comments then. A 400 for a
/// text empty or over LinkedIn's limit; a 404 for none of the org's.
pub async fn edit_boost_comment(
    boost_comment_at: &BoostCommentAt<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let org = boost_comment_at.org;
    let entered = orgs::enter(request, call, org).await?;
    let body: CommentEditBody = http::body(request).await?;
    let text = check_comment_text(&body.text)?;
    let comment = call
        .db
        .boost_comments()
        .find(org, boost_comment_at.comment)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let comment_edit = CommentEdit {
        id: &comment.id,
        text: &text,
        approved_by: body.approved.then_some(entered.user.as_str()),
        now: call.now,
    };
    call.db.boost_comments().edit(org, &comment_edit).await?;
    let publication = publications::find_publication(call, org, &comment.publication_id).await?;
    Ok(http::json(
        200,
        &read_comment_slots(call, org, &publication).await?,
    )?)
}

/// `POST /boost-comments/approve`: approves each of the ids still waiting to be; how many were.
/// Ids none of the org's, or approved already, are passed over.
pub async fn approve_boost_comments(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: ApprovalBody = http::body(request).await?;
    let comments_to_approve = CommentsToApprove {
        ids: &body.ids,
        by: &entered.user,
        now: call.now,
    };
    let approved = call
        .db
        .boost_comments()
        .approve(org, &comments_to_approve)
        .await?;
    Ok(http::json(200, &Approval { approved })?)
}

/// Refuses sending `org`'s `publication` (scheduling it, or publishing it now) while a comment its
/// boost needs is missing or waits to be approved: a 409 saying how many.
///
///   3 slots, 2 approved → 409 "1 comment of the boost isn't approved yet: …"
pub async fn refuse_unapproved_comments(
    call: &Call<'_>,
    org: &str,
    publication: &Publication,
) -> Result<(), Refusal> {
    let slots = read_comment_slots(call, org, publication).await?.slots;
    let unapproved_count = slots
        .iter()
        .filter(|slot| {
            slot.comment
                .as_ref()
                .is_none_or(|comment| comment.approved_at.is_none())
        })
        .count();
    if unapproved_count == 0 {
        return Ok(());
    }
    let comments = if unapproved_count == 1 {
        "1 comment of the boost isn't".to_string()
    } else {
        format!("{unapproved_count} comments of the boost aren't")
    };
    Err(Refusal::new(
        409,
        format!(
            "{comments} approved yet: write and approve them under the post, or leave them out of its boost."
        ),
    ))
}

/// The comments `org`'s `publication`'s boost needs, each with what was written for it, in the
/// order planned (by post, then advocate).
async fn read_comment_slots(
    call: &Call<'_>,
    org: &str,
    publication: &Publication,
) -> Result<CommentSlots, Refusal> {
    let (boost_inputs, comments) =
        futures_util::future::try_join(read_boost_inputs(call, org, &publication.id), async {
            Ok::<_, Refusal>(call.db.boost_comments().list(org, &publication.id).await?)
        })
        .await?;
    let slots = list_planned_slots(publication, &boost_inputs)
        .into_iter()
        .filter(|slot| slot.part == Part::Comment)
        .map(|slot| {
            let comment = comments
                .iter()
                .find(|comment| {
                    comment.advocate_id == slot.advocate_id && comment.channel == slot.channel
                })
                .cloned();
            let outdated = comment
                .as_ref()
                .is_some_and(|comment| comment.post_text != publication.content);
            CommentSlot {
                advocate_id: slot.advocate_id.to_string(),
                channel: slot.channel.to_string(),
                comment,
                outdated,
            }
        })
        .collect();
    Ok(CommentSlots {
        post_text: publication.content.clone(),
        slots,
    })
}

/// A comment's text as kept: trimmed, 1 to [`MAX_COMMENT_CHARS`] characters (LinkedIn's limit,
/// counted in characters, not bytes); a 400 otherwise.
///
///   "  Proud of the team.  " → "Proud of the team."; "   " → 400; 1,251 × "é" → 400
fn check_comment_text(text: &str) -> Result<String, Refusal> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(Refusal::bad_request("A comment says something: write one."));
    }
    if trimmed.chars().count() > MAX_COMMENT_CHARS {
        return Err(Refusal::bad_request(format!(
            "A comment is at most {MAX_COMMENT_CHARS} characters, as LinkedIn takes."
        )));
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_comment_trimmed_within_linkedins_limit() {
        assert_eq!(
            check_comment_text("  Proud of the team.  ").unwrap(),
            "Proud of the team."
        );
        assert_eq!(check_comment_text("   ").unwrap_err().status, 400);
        assert!(check_comment_text(&"é".repeat(MAX_COMMENT_CHARS)).is_ok());
        assert_eq!(
            check_comment_text(&"é".repeat(MAX_COMMENT_CHARS + 1))
                .unwrap_err()
                .status,
            400
        );
    }
}
