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
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let channels = owned(call, org).await?;
    Ok(http::json(200, &Channels { channels })?)
}

/// `PUT /v1/orgs/<org>/channels/<channel>/owner`: makes `owner` whose the channel is (the org,
/// or a member of it), or nobody's for `null`; the channel, with its owner. An admin sets any; a
/// member only takes a channel nobody has as their own, or lets theirs go (403 otherwise). A 404
/// for a channel the org's Publora hasn't; a 400 for a member not of the org.
pub async fn set_owner(
    org: &str,
    channel: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let Owning { owner } = http::body(request).await?;
    let channels = owned(call, org).await?;
    let Some(found) = channels
        .into_iter()
        .find(|each| each.connection.platform_id == channel)
    else {
        return Err(Refusal::not_found());
    };
    if !may_set(
        entered.role,
        &entered.user,
        found.owner.as_ref(),
        owner.as_ref(),
    ) {
        return Err(Refusal::new(
            403,
            "Only an org's admins can give a channel to the org or to another member, or take one from them.",
        ));
    }

    // To the org, or to one of its members (checked: the table's key would refuse another as
    // an error, not a 400); else nobody's.
    if let Some(Owner::Member { member_id }) = &owner
        && call.db.members().role(org, member_id).await?.is_none()
    {
        return Err(Refusal::bad_request("That isn't a member of the org."));
    }
    let owners = call.db.owners();
    match &owner {
        Some(new) => {
            owners
                .set(org, channel, new, &entered.user, call.now)
                .await?
        }
        None => {
            owners.clear(org, channel).await?;
        }
    }
    Ok(http::json(200, &Channel { owner, ..found })?)
}

/// The org's channels from its Publora, each with whose it is: 409 without a key, 502 when
/// Publora refuses.
async fn owned(call: &Call<'_>, org: &str) -> Result<Vec<Channel>, Refusal> {
    let Some(publora) = call.publisher().client(org, call.now).await? else {
        return Err(Refusal::new(
            409,
            "The org has no Publora key yet: an admin saves it in Settings.",
        ));
    };
    let mut channels = publora
        .channels()
        .await
        .map_err(|error| Refusal::new(502, sentence(&error.to_string())))?;
    let owners = call.db.owners().list(org).await?;
    for channel in &mut channels {
        channel.owner = owners
            .iter()
            .find(|(id, _)| *id == channel.connection.platform_id)
            .map(|(_, owner)| owner.clone());
    }
    Ok(channels)
}

/// Whether `user`, of `role`, may make a channel `now` owned by `then`: an admin anything; a
/// member only take a channel nobody has as their own, or let theirs go.
///
/// | role   | now             | then           | may |
/// | ------ | --------------- | -------------- | --- |
/// | admin  | any             | any            | yes |
/// | member | nobody          | themselves     | yes |
/// | member | themselves      | nobody         | yes |
/// | member | themselves      | themselves     | yes |
/// | member | the org         | themselves     | no  |
/// | member | nobody          | the org        | no  |
/// | member | another member  | nobody         | no  |
fn may_set(role: Role, user: &str, now: Option<&Owner>, then: Option<&Owner>) -> bool {
    if role == Role::Admin {
        return true;
    }
    let theirs = |owner: Option<&Owner>| matches!(owner, Some(Owner::Member { member_id }) if member_id == user);
    match (now, then) {
        (None, then) => then.is_none() || theirs(then),
        (now, None) => theirs(now),
        (now, then) => theirs(now) && theirs(then),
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
        assert!(may_set(
            Role::Admin,
            "u1",
            org.as_ref(),
            member("u2").as_ref()
        ));
        assert!(may_set(Role::Member, "u1", None, member("u1").as_ref()));
        assert!(may_set(Role::Member, "u1", member("u1").as_ref(), None));
        assert!(may_set(
            Role::Member,
            "u1",
            member("u1").as_ref(),
            member("u1").as_ref()
        ));
        assert!(!may_set(
            Role::Member,
            "u1",
            org.as_ref(),
            member("u1").as_ref()
        ));
        assert!(!may_set(Role::Member, "u1", None, org.as_ref()));
        assert!(!may_set(Role::Member, "u1", member("u2").as_ref(), None));
        assert!(!may_set(Role::Member, "u1", None, member("u2").as_ref()));
    }
}
