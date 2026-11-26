//! Opening a DM (routes.rs, docs/chat.md §1): between the member and 0 to 9 others of the org,
//! found by its members' key (core's `make_direct_key`), so the same people always get the same
//! one, however close together they open it.
//!
//! ```text
//! POST /v1/orgs/<org>/conversations/direct   { "members": ["u2", "u3"] }
//!                                            → 201 Conversation, opened; 200 the one there was
//! ```

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::conversations::direct::{MAX_DIRECT_OTHERS, make_direct_key};
use xsocial_core::ids::UserId;

use super::channels::{ConversationChange, check_org_members, tell_conversation_changed};
use super::conversation::enter_chat;
use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::parse_conversation_id;
use crate::models::conversations::conversation::{NewDirect, OrgConversation};
use crate::random;

/// `POST …/conversations/direct`: whom the DM is with, besides the member opening it; none for
/// their own notes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DirectToOpen {
    members: Vec<UserId>,
}

/// `POST /v1/orgs/<org>/conversations/direct`: opens the DM between the member and `members`,
/// or finds the one they have; a 400 for more than 9 others, or someone outside the org.
pub async fn open_direct(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let chat_member = enter_chat(org, request, call).await?;
    let body: DirectToOpen = http::body(request).await?;
    let key = make_direct_key(&chat_member.member, &body.members).ok_or_else(|| {
        Refusal::bad_request(format!(
            "A DM is between you and {MAX_DIRECT_OTHERS} others at most: make a channel for more."
        ))
    })?;
    let mut members = vec![chat_member.member.clone()];
    members.extend(body.members);
    // Each once: `dedup` drops repeats side by side, which sorting puts together.
    members.sort();
    members.dedup();
    check_org_members(&chat_member.org, &members, call).await?;

    let direct_id = parse_conversation_id(&random::id()?)?;
    let direct = NewDirect {
        org: &chat_member.org,
        id: &direct_id,
        key: &key,
        opener: &chat_member.member,
    };
    // Together: the members are added only to a DM opened now, none when theirs was there.
    let db = call.db;
    db.batch(vec![
        db.conversations().add_direct(&direct, call.now)?,
        db.conversation_members().add_members(
            &OrgConversation {
                org: &chat_member.org,
                id: &direct_id,
            },
            &members,
            call.now,
        )?,
    ])
    .await?;

    let opened_direct = db
        .conversations()
        .read_direct_by_key(&chat_member.org, &key)
        .await?
        .ok_or_else(|| Refusal::internal("a DM opened can't be read back"))?;
    // 201 for the DM made now, told to its members; 200 for the one they had.
    if opened_direct.id != direct_id {
        return Ok(http::json(200, &opened_direct)?);
    }
    tell_conversation_changed(
        &ConversationChange {
            org: &chat_member.org,
            before: None,
            after: &opened_direct,
        },
        call,
    )
    .await;
    Ok(http::json(201, &opened_direct)?)
}
