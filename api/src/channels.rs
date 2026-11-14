//! Channels (routes.rs; docs/content.md, §4.4): the accounts connected to the org's Publora, on
//! every platform we publish to, which its publications go out on: its own pages, and its
//! members' own accounts (employee advocacy). Publora keeps them; the API keeps only whose each
//! is (models/owners.rs), which decides whose voice is written in on it (docs/strategy.md, §6).
//! Each listing asks Publora, or, for an org developing with it, the pretend one (src/mock.rs).
//! Any member lists them; every route enters the org first (orgs.rs, `enter`): a 404 for anyone
//! outside it.
//!
//! ```text
//! GET /v1/orgs/<org>/channels                  { "channels": [{ "platform": "linkedin",
//!                                                  "platformId": "linkedin-Tz9W5i6ZYG", …,
//!                                                  "owner": { "kind": "org" } }] }
//! PUT /v1/orgs/<org>/channels/<channel>/owner  { "owner": { "kind": "member", "memberId": "…" } }
//! ```

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::channels::{Channel, Owner};

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::members::Role;
use crate::orgs;

#[derive(Serialize)]
struct Channels {
    channels: Vec<Channel>,
}

/// A channel's new owner: the org, a member, or none (`null`) to make it nobody's.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Owning {
    owner: Option<Owner>,
}

/// `GET /v1/orgs/<org>/channels`: the org's channels, in the order Publora lists them, each with
/// whose it is. One on a platform we don't publish to yet is left out. A 409 until an admin saves
/// the org's Publora key; a 502 saying why when Publora refuses (a rejected key, Publora down).
pub async fn list_channels(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let org_channels = list_owned_channels(call, org).await?;
    Ok(http::json(
        200,
        &Channels {
            channels: org_channels,
        },
    )?)
}

/// `PUT /v1/orgs/<org>/channels/<channel>/owner`: makes `owner` whose the channel is (the org,
/// or a member of it), or nobody's for `null`; the channel, with its owner. An admin sets any; a
/// member only takes a channel nobody has as their own, or lets theirs go (403 otherwise). A 404
/// for a channel the org's Publora hasn't; a 400 for a member not of the org.
pub async fn set_channel_owner(
    org: &str,
    channel: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let owner_change: Owning = http::body(request).await?;
    let org_channels = list_owned_channels(call, org).await?;
    let Some(named_channel) = org_channels
        .into_iter()
        .find(|org_channel| org_channel.connection.platform_id == channel)
    else {
        return Err(Refusal::not_found());
    };
    if !may_set_owner(
        entered.role,
        &entered.user,
        named_channel.owner.as_ref(),
        owner_change.owner.as_ref(),
    ) {
        return Err(Refusal::new(
            403,
            "Only an org's admins can give a channel to the org or to another member, or take one from them.",
        ));
    }

    // To the org, or to one of its members (checked: the table's key would refuse another as
    // an error, not a 400); else nobody's.
    if let Some(Owner::Member { member_id }) = &owner_change.owner
        && call.db.members().role(org, member_id).await?.is_none()
    {
        return Err(Refusal::bad_request("That isn't a member of the org."));
    }
    let owners = call.db.owners();
    match &owner_change.owner {
        Some(new_owner) => {
            owners
                .set(org, channel, new_owner, &entered.user, call.now)
                .await?
        }
        None => {
            owners.clear(org, channel).await?;
        }
    }
    let owned_channel = Channel {
        owner: owner_change.owner,
        ..named_channel
    };
    Ok(http::json(200, &owned_channel)?)
}

/// The org's channels from its publishing key's Publora, each with whose it is: 409 without a
/// key, 502 when Publora refuses.
async fn list_owned_channels(call: &Call<'_>, org: &str) -> Result<Vec<Channel>, Refusal> {
    let Some(publora) = call.publisher().client(org, call.now).await? else {
        return Err(Refusal::new(
            409,
            "The org has no Publora key yet: an admin saves it in Settings.",
        ));
    };
    let mut org_channels = publora
        .channels()
        .await
        .map_err(|error| Refusal::new(502, sentence(&error.to_string())))?;
    let channel_owners = call.db.owners().list(org).await?;
    for org_channel in &mut org_channels {
        org_channel.owner = channel_owners
            .iter()
            .find(|(owned_channel, _)| *owned_channel == org_channel.connection.platform_id)
            .map(|(_, owner)| owner.clone());
    }
    Ok(org_channels)
}

/// Whether `user`, of `role`, may make a channel or account owned by `current` owned by `next`:
/// an admin anything; a member only take one nobody has as their own, or let theirs go.
///
/// | role   | current         | next           | may |
/// | ------ | --------------- | -------------- | --- |
/// | admin  | any             | any            | yes |
/// | member | nobody          | themselves     | yes |
/// | member | themselves      | nobody         | yes |
/// | member | themselves      | themselves     | yes |
/// | member | the org         | themselves     | no  |
/// | member | nobody          | the org        | no  |
/// | member | another member  | nobody         | no  |
pub fn may_set_owner(
    role: Role,
    user: &str,
    current: Option<&Owner>,
    next: Option<&Owner>,
) -> bool {
    if role == Role::Admin {
        return true;
    }
    let is_users_own = |owner: Option<&Owner>| matches!(owner, Some(Owner::Member { member_id }) if member_id == user);
    match (current, next) {
        (None, next) => next.is_none() || is_users_own(next),
        (current, None) => is_users_own(current),
        (current, next) => is_users_own(current) && is_users_own(next),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(id: &str) -> Option<Owner> {
        Some(Owner::Member {
            member_id: id.to_string(),
        })
    }

    // The table above, row by row.
    #[test]
    fn lets_a_member_take_or_let_go_only_their_own() {
        let org = Some(Owner::Org);
        assert!(may_set_owner(
            Role::Admin,
            "u1",
            org.as_ref(),
            member("u2").as_ref()
        ));
        assert!(may_set_owner(
            Role::Member,
            "u1",
            None,
            member("u1").as_ref()
        ));
        assert!(may_set_owner(
            Role::Member,
            "u1",
            member("u1").as_ref(),
            None
        ));
        assert!(may_set_owner(
            Role::Member,
            "u1",
            member("u1").as_ref(),
            member("u1").as_ref()
        ));
        assert!(!may_set_owner(
            Role::Member,
            "u1",
            org.as_ref(),
            member("u1").as_ref()
        ));
        assert!(!may_set_owner(Role::Member, "u1", None, org.as_ref()));
        assert!(!may_set_owner(
            Role::Member,
            "u1",
            member("u2").as_ref(),
            None
        ));
        assert!(!may_set_owner(
            Role::Member,
            "u1",
            None,
            member("u2").as_ref()
        ));
    }
}
