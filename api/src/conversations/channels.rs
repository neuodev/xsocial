//! The org's channels (routes.rs, docs/chat.md §2): made, renamed, given a topic, archived,
//! joined, left, and given members, each as rules.rs allows.
//!
//! ```text
//! POST /v1/orgs/<org>/conversations/channels       { "name": "Sales Team", "access": "public",
//!                                                    "topic"?: "Deals", "members"?: ["u2"] }
//!                                                  → 201 Conversation; 409 when the name is taken
//! PUT  /v1/orgs/<org>/conversations/<id>           { "name"?: "deals", "topic"?: "" }
//! POST /v1/orgs/<org>/conversations/<id>/archive   → Conversation
//! POST /v1/orgs/<org>/conversations/<id>/join      → Conversation
//! POST /v1/orgs/<org>/conversations/<id>/leave     → 204
//! POST /v1/orgs/<org>/conversations/<id>/members   { "members": ["u2", "u3"] } → Conversation
//! ```

use serde::Deserialize;
use worker::{Request, Response};
use xsocial_core::conversations::access::ChannelAccess;
use xsocial_core::conversations::conversation::Conversation;
use xsocial_core::conversations::live::ChatEvent;
use xsocial_core::ids::{OrgId, UserId};

use super::conversation::{
    ConversationPath, EnteredConversation, enter_chat, enter_conversation, reread_conversation,
};
use super::rules::{Change, check_change, clean_channel_name, clean_topic};
use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::parse_conversation_id;
use crate::models::conversations::conversation::{NewChannel, OrgConversation};
use crate::object::chat::{ChatDelivery, Recipients, deliver_chat};
use crate::random;

/// `POST …/conversations/channels`: the channel to make.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChannelToMake {
    /// As the member typed it, made a name by core's `make_channel_name`.
    name: String,
    access: ChannelAccess,
    #[serde(default)]
    topic: Option<String>,
    /// The others to add as it is made, its maker being in it anyway.
    #[serde(default)]
    members: Vec<UserId>,
}

/// `PUT …/conversations/<id>`: what to change of a channel, each left out kept; an empty topic
/// takes it away.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChannelChanges {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    topic: Option<String>,
}

/// `POST …/conversations/<id>/members`: the members to add.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MembersToAdd {
    members: Vec<UserId>,
}

/// `POST /v1/orgs/<org>/conversations/channels`: makes a channel, its maker and the members
/// named in it; a 400 for a name with no letter or digit, a topic too long or someone outside
/// the org, a 409 when another channel of the org is named so already.
pub async fn make_channel(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let chat_member = enter_chat(org, request, call).await?;
    let body: ChannelToMake = http::body(request).await?;
    let name = clean_channel_name(&body.name)?;
    let topic = body
        .topic
        .as_deref()
        .map(clean_topic)
        .transpose()?
        .flatten();
    let mut members = vec![chat_member.member.clone()];
    members.extend(body.members);
    // Each once: `dedup` drops repeats side by side, which sorting puts together.
    members.sort();
    members.dedup();
    check_org_members(&chat_member.org, &members, call).await?;

    let channel_id = parse_conversation_id(&random::id()?)?;
    let channel = NewChannel {
        org: &chat_member.org,
        id: &channel_id,
        name: &name,
        topic: topic.as_deref(),
        access: body.access,
        creator: &chat_member.member,
    };
    let channel_in_org = OrgConversation {
        org: &chat_member.org,
        id: &channel_id,
    };
    // Together: the members are added only to a channel made, none when its name was taken.
    let db = call.db;
    db.batch(vec![
        db.conversations().add_channel(&channel, call.now)?,
        db.conversation_members()
            .add_members(&channel_in_org, &members, call.now)?,
    ])
    .await?;

    let made_channel = db
        .conversations()
        .read_conversation(&channel_in_org)
        .await?
        .ok_or_else(|| Refusal::new(409, format!("A channel named #{name} exists already.")))?;
    tell_conversation_changed(
        &ConversationChange {
            org: &chat_member.org,
            before: None,
            after: &made_channel,
        },
        call,
    )
    .await;
    Ok(http::json(201, &made_channel)?)
}

/// `PUT /v1/orgs/<org>/conversations/<id>`: renames a channel or sets its topic, by one of its
/// members; a 409 when another channel is named so already, a 400 for neither given.
pub async fn update_channel(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    let body: ChannelChanges = http::body(request).await?;
    if body.name.is_none() && body.topic.is_none() {
        return Err(Refusal::bad_request(
            "Say what to change: the channel's name, its topic, or both.",
        ));
    }
    if let Some(typed_name) = &body.name {
        rename_channel(&entered, typed_name, call).await?;
    }
    if let Some(typed_topic) = &body.topic {
        set_channel_topic(&entered, typed_topic, call).await?;
    }
    answer_changed_conversation(&entered, call).await
}

/// `POST /v1/orgs/<org>/conversations/<id>/archive`: archives a channel, by one of its members
/// or, a public one, an admin.
pub async fn archive_channel(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    check_change(
        &entered.conversation,
        &entered.chat_member.build_asker(),
        Change::Archive,
    )?;
    call.db
        .conversations()
        .archive_channel(&entered.build_org_conversation(), call.now)
        .await?;
    answer_changed_conversation(&entered, call).await
}

/// `POST /v1/orgs/<org>/conversations/<id>/join`: joins a public channel; joining one already
/// joined changes nothing.
pub async fn join_channel(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    check_change(
        &entered.conversation,
        &entered.chat_member.build_asker(),
        Change::Join,
    )?;
    let joiner = [entered.chat_member.member.clone()];
    save_conversation_members(&entered, &joiner, call).await?;
    answer_changed_conversation(&entered, call).await
}

/// `POST /v1/orgs/<org>/conversations/<id>/leave`: leaves a channel, `#general` aside.
pub async fn leave_channel(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    check_change(
        &entered.conversation,
        &entered.chat_member.build_asker(),
        Change::Leave,
    )?;
    call.db
        .conversation_members()
        .remove_member(
            &entered.build_org_conversation(),
            &entered.chat_member.member,
        )
        .await?;
    let after = reread_conversation(&entered, call).await?;
    tell_conversation_changed(
        &ConversationChange {
            org: &entered.chat_member.org,
            before: Some(&entered.conversation),
            after: &after,
        },
        call,
    )
    .await;
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/conversations/<id>/members`: adds members of the org to a channel, by
/// one of its members; a 400 for someone outside the org.
pub async fn add_channel_members(
    path: &ConversationPath<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = enter_conversation(path, request, call).await?;
    let body: MembersToAdd = http::body(request).await?;
    check_change(
        &entered.conversation,
        &entered.chat_member.build_asker(),
        Change::AddMembers,
    )?;
    check_org_members(&entered.chat_member.org, &body.members, call).await?;
    save_conversation_members(&entered, &body.members, call).await?;
    answer_changed_conversation(&entered, call).await
}

/// Renames the channel `entered` to the name made from `typed_name`: a 409 when another channel
/// of the org has it.
async fn rename_channel(
    entered: &EnteredConversation,
    typed_name: &str,
    call: &Call<'_>,
) -> Result<(), Refusal> {
    check_change(
        &entered.conversation,
        &entered.chat_member.build_asker(),
        Change::Rename,
    )?;
    let name = clean_channel_name(typed_name)?;
    let is_renamed = call
        .db
        .conversations()
        .rename_channel(&entered.build_org_conversation(), &name, call.now)
        .await?;
    if !is_renamed {
        return Err(Refusal::new(
            409,
            format!("A channel named #{name} exists already."),
        ));
    }
    Ok(())
}

/// Sets the channel `entered`'s topic to `typed_topic`, trimmed; an empty one takes it away.
async fn set_channel_topic(
    entered: &EnteredConversation,
    typed_topic: &str,
    call: &Call<'_>,
) -> Result<(), Refusal> {
    check_change(
        &entered.conversation,
        &entered.chat_member.build_asker(),
        Change::SetTopic,
    )?;
    let topic = clean_topic(typed_topic)?;
    call.db
        .conversations()
        .set_channel_topic(
            &entered.build_org_conversation(),
            topic.as_deref(),
            call.now,
        )
        .await?;
    Ok(())
}

/// Saves `members` into the conversation `entered`, now.
async fn save_conversation_members(
    entered: &EnteredConversation,
    members: &[UserId],
    call: &Call<'_>,
) -> Result<(), Refusal> {
    let statement = call.db.conversation_members().add_members(
        &entered.build_org_conversation(),
        members,
        call.now,
    )?;
    call.db.batch(vec![statement]).await?;
    Ok(())
}

/// A change to a conversation: how it was (`None` when just made or opened) and how it is now.
pub struct ConversationChange<'a> {
    pub org: &'a OrgId,
    pub before: Option<&'a Conversation>,
    pub after: &'a Conversation,
}

/// Tells `change` to whoever reads the conversation before it and after, through the org's object
/// (object/chat.rs): one taken out of a private channel hears it too, and drops it.
pub async fn tell_conversation_changed(change: &ConversationChange<'_>, call: &Call<'_>) {
    let recipients = match change.before {
        Some(before) => Recipients::find_readers_around(before, change.after),
        None => Recipients::find_readers(change.after),
    };
    let delivery = ChatDelivery {
        recipients,
        events: vec![ChatEvent::ConversationChanged {
            conversation: change.after.clone(),
        }],
    };
    deliver_chat(call, change.org, &delivery).await;
}

/// Rereads the conversation `entered` after a change to it, tells the change, and answers it.
async fn answer_changed_conversation(
    entered: &EnteredConversation,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let after = reread_conversation(entered, call).await?;
    tell_conversation_changed(
        &ConversationChange {
            org: &entered.chat_member.org,
            before: Some(&entered.conversation),
            after: &after,
        },
        call,
    )
    .await;
    Ok(http::json(200, &after)?)
}

/// Checks that every one of `members` is a member of `org`: a 400 naming the first who isn't.
pub async fn check_org_members(
    org: &OrgId,
    members: &[UserId],
    call: &Call<'_>,
) -> Result<(), Refusal> {
    let outsiders = call
        .db
        .conversation_members()
        .find_outsiders(org, members)
        .await?;
    match outsiders.first() {
        Some(outsider) => Err(Refusal::bad_request(format!(
            "{outsider} isn't a member of this org: only its members talk in its chat."
        ))),
        None => Ok(()),
    }
}
