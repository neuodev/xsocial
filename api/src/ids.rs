//! Turns the ids that reach the API as text into core's branded ids (packages/core/src/ids.rs),
//! at the edge where they enter: a route's path, the signed-in user, a row read without them.
//!
//! The text is never empty in practice: the router never hands over an empty path segment, and
//! every stored id has its text. So an empty one is a bug, answered as an error (a 500 in a
//! route), not as a refusal the user could cause.

use xsocial_core::ids::{ConversationId, Membership, MessageId, OrgId, UserId};

/// Parses the org a route's path names, such as "acme" in `/v1/orgs/acme/settings`.
pub fn parse_org_id(org: &str) -> worker::Result<OrgId> {
    OrgId::parse(org).ok_or_else(|| empty_id("org"))
}

/// Parses a user's id, such as the signed-in user's (`Entered::user`) or a member's read from a
/// row.
pub fn parse_user_id(user: &str) -> worker::Result<UserId> {
    UserId::parse(user).ok_or_else(|| empty_id("user"))
}

/// Parses the conversation a route's path names, such as "c1" in
/// `/v1/orgs/acme/conversations/c1`, or a new one's id (src/random.rs).
pub fn parse_conversation_id(conversation: &str) -> worker::Result<ConversationId> {
    ConversationId::parse(conversation).ok_or_else(|| empty_id("conversation"))
}

/// Parses the message a route's path names, such as "m1" in
/// `/v1/orgs/acme/conversations/c1/messages/m1`, or a new one's id (src/random.rs).
pub fn parse_message_id(message: &str) -> worker::Result<MessageId> {
    MessageId::parse(message).ok_or_else(|| empty_id("message"))
}

/// Builds the membership of `user` in `org`, for a query about that member's data in that org.
pub fn build_membership(org: &str, user: &str) -> worker::Result<Membership> {
    Ok(Membership {
        org: parse_org_id(org)?,
        member: parse_user_id(user)?,
    })
}

/// Explains an empty id of `kind`, which the API never makes.
fn empty_id(kind: &str) -> worker::Error {
    worker::Error::RustError(format!("an empty {kind} id reached the API"))
}
