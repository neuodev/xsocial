//! The org's advocates (routes.rs; docs/advocacy.md, §3): LinkedIn accounts of the org's people,
//! chosen from every account its Publora keys reach (socials.rs), to engage on its publications,
//! each with what they commit to (models/advocates.rs). Every member lists them; who may choose,
//! change and remove one is [`may_manage_advocate`]'s: an admin any, a member only their own
//! account's (the advocate of an account they own). Every route enters the org first (orgs.rs,
//! `enter`): a 404 for anyone outside it, and for an advocate or account of another org.
//!
//! ```text
//! GET    /v1/orgs/<org>/advocates       { "advocates": [{ "id": "…", "accountId": "…", "reacts": true, … }] }
//! POST   /v1/orgs/<org>/advocates       { "accountIds": ["…", "…"] } → 201 { "advocates": [the asked] }
//! PUT    /v1/orgs/<org>/advocates/<id>  { "reposts": false, "about": "Head of Sales…", "paused": true }
//! DELETE /v1/orgs/<org>/advocates/<id>
//! ```
//!
//! Chosen, an advocate commits to all three parts (a reaction, a comment, a repost); turning one
//! off is opting out of it ("likes and comments, never reposts"), but one part at least stays.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::channels::{Owner, Platform};

use crate::Call;
use crate::http::{self, Change, Refusal};
use crate::models::advocates::{Advocate, NewAdvocate};
use crate::models::members::Role;
use crate::models::socials::Account;
use crate::orgs;
use crate::random;

/// The longest `about`, in characters: a few lines on who they are and how they write.
const MAX_ABOUT: usize = 1000;

/// What a member who is not an admin is told choosing, changing or removing another's advocate.
const NOT_YOURS: &str =
    "Only an org's admins can choose, change or remove an advocate who isn't you.";

/// `POST /v1/orgs/<org>/advocates`: the accounts to choose, the org's.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct AdvocatesToAdd {
    account_ids: Vec<String>,
}

/// `PUT /v1/orgs/<org>/advocates/<id>`: what changes, each left out staying as it was.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdvocateChange {
    #[serde(default)]
    reacts: Option<bool>,
    #[serde(default)]
    comments: Option<bool>,
    #[serde(default)]
    reposts: Option<bool>,
    /// Who they are and how they write; `null` or blank forgets it.
    #[serde(default, deserialize_with = "http::change")]
    about: Change<String>,
    /// `true` pauses them (on leave), `false` brings them back.
    #[serde(default)]
    paused: Option<bool>,
}

/// What the advocates routes answer: some of the org's advocates.
#[derive(Serialize)]
struct AdvocateList {
    advocates: Vec<Advocate>,
}

// --- Routes ---------------------------------------------------------------------------------

/// `GET /v1/orgs/<org>/advocates`: every advocate of the org, by their account's name.
pub async fn list_advocates(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let advocates = call.db.advocates().list(org).await?;
    Ok(http::json(200, &AdvocateList { advocates })?)
}

/// `POST /v1/orgs/<org>/advocates`: makes each account asked an advocate of the org, all
/// three parts on, those already one kept as they are; 201 with the advocates of the accounts
/// asked. A 400 for an empty list, or one naming an account that isn't one of the org's
/// LinkedIn accounts; a 403 for a member choosing an account that isn't theirs.
pub async fn add_advocates(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let advocates_to_add: AdvocatesToAdd = http::body(request).await?;
    if advocates_to_add.account_ids.is_empty() {
        return Err(Refusal::bad_request("Choose at least one account."));
    }
    // Each asked once, though the list may name one twice; each must be one of the org's
    // LinkedIn accounts, and the user's own unless they are an admin.
    let asked_ids: HashSet<&str> = advocates_to_add
        .account_ids
        .iter()
        .map(String::as_str)
        .collect();
    let org_accounts = call.db.socials().list(org).await?;
    let asked_accounts: Vec<&Account> = org_accounts
        .iter()
        .filter(|account| asked_ids.contains(account.id.as_str()))
        .collect();
    let all_linkedin = asked_accounts.len() == asked_ids.len()
        && asked_accounts
            .iter()
            .all(|account| account.platform == Platform::Linkedin);
    if !all_linkedin {
        return Err(Refusal::bad_request(
            "An advocate is one of the org's LinkedIn accounts.",
        ));
    }
    let all_allowed = asked_accounts
        .iter()
        .all(|account| may_manage_advocate(entered.role, &entered.user, account.owner.as_ref()));
    if !all_allowed {
        return Err(Refusal::new(403, NOT_YOURS));
    }

    // An id for each, taken only by an account that is no advocate yet.
    let new_ids = asked_accounts
        .iter()
        .map(|_| random::id())
        .collect::<Result<Vec<_>, _>>()?;
    let new_advocates: Vec<NewAdvocate<'_>> = asked_accounts
        .iter()
        .zip(&new_ids)
        .map(|(account, new_id)| NewAdvocate {
            id: new_id,
            account_id: &account.id,
        })
        .collect();
    let advocates = call.db.advocates();
    advocates
        .add(org, &new_advocates, &entered.user, call.now)
        .await?;
    let added_advocates = advocates
        .list(org)
        .await?
        .into_iter()
        .filter(|advocate| asked_ids.contains(advocate.account_id.as_str()))
        .collect();
    Ok(http::json(
        201,
        &AdvocateList {
            advocates: added_advocates,
        },
    )?)
}

/// `PUT /v1/orgs/<org>/advocates/<id>`: changes what the advocate commits to, who they are, or
/// pauses them (or brings them back), as [`may_manage_advocate`] lets the user (403 otherwise);
/// the advocate as it is then. A 400 for every part off, or an `about` over [`MAX_ABOUT`].
pub async fn update_advocate(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let advocate_change: AdvocateChange = http::body(request).await?;
    let advocate = find_advocate(call, org, id).await?;
    let account_owner = find_account_owner(call, org, &advocate.account_id).await?;
    if !may_manage_advocate(entered.role, &entered.user, account_owner.as_ref()) {
        return Err(Refusal::new(403, NOT_YOURS));
    }
    let changed_advocate =
        apply_change(advocate, advocate_change, call.now).map_err(Refusal::bad_request)?;
    let advocates = call.db.advocates();
    advocates
        .update(org, &changed_advocate, &entered.user, call.now)
        .await?;
    let saved_advocate = find_advocate(call, org, id).await?;
    Ok(http::json(200, &saved_advocate)?)
}

/// `DELETE /v1/orgs/<org>/advocates/<id>`: the advocate is one no longer, as
/// [`may_manage_advocate`] lets the user (403 otherwise): a member leaves it whole.
pub async fn remove_advocate(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let advocate = find_advocate(call, org, id).await?;
    let account_owner = find_account_owner(call, org, &advocate.account_id).await?;
    if !may_manage_advocate(entered.role, &entered.user, account_owner.as_ref()) {
        return Err(Refusal::new(403, NOT_YOURS));
    }
    if !call.db.advocates().remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    Ok(http::done()?)
}

// --- What the routes share ------------------------------------------------------------------

/// `org`'s advocate `id`, or a 404 for none of the org's.
async fn find_advocate(call: &Call<'_>, org: &str, id: &str) -> Result<Advocate, Refusal> {
    call.db
        .advocates()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// Whose `org`'s account `account_id` is (none: nobody's). The table's key keeps an advocate's
/// account the org's, so one gone is a 404.
async fn find_account_owner(
    call: &Call<'_>,
    org: &str,
    account_id: &str,
) -> Result<Option<Owner>, Refusal> {
    let account = call
        .db
        .socials()
        .find(org, account_id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(account.owner)
}

// --- Rules ----------------------------------------------------------------------------------

/// Whether `user`, of `role` in the org, may choose, change or remove the advocate of an account
/// owned by `owner`: an admin any, a member only one of their own account.
///
/// | role   | the account is  | may |
/// | ------ | --------------- | --- |
/// | admin  | anyone's        | yes |
/// | member | theirs          | yes |
/// | member | another's, the org's, nobody's | no |
fn may_manage_advocate(role: Role, user: &str, owner: Option<&Owner>) -> bool {
    role == Role::Admin || matches!(owner, Some(Owner::Member { member_id }) if member_id == user)
}

/// `advocate` with `change` made at `now`, or why it can't be:
/// - a part left out stays; every part off is refused: one at least stays on;
/// - `about` trimmed, blank forgetting it like `null`, over [`MAX_ABOUT`] refused;
/// - paused, they keep the moment they were first paused; back, none.
///
///   reacts, comments on; `{ "comments": false }` → reacts only;
///   `{ "reacts": false }` then → "An advocate commits to at least one…"
fn apply_change(
    advocate: Advocate,
    change: AdvocateChange,
    now: i64,
) -> Result<Advocate, &'static str> {
    let reacts = change.reacts.unwrap_or(advocate.reacts);
    let comments = change.comments.unwrap_or(advocate.comments);
    let reposts = change.reposts.unwrap_or(advocate.reposts);
    if !(reacts || comments || reposts) {
        return Err("An advocate commits to at least one of a reaction, a comment or a repost.");
    }
    let about = match change.about {
        None => advocate.about,
        Some(given_about) => check_about(given_about)?,
    };
    let paused_at = match change.paused {
        None => advocate.paused_at,
        Some(true) => advocate.paused_at.or(Some(now)),
        Some(false) => None,
    };
    Ok(Advocate {
        reacts,
        comments,
        reposts,
        about,
        paused_at,
        ..advocate
    })
}

/// `about` as kept: trimmed, none when blank or not given, refused over [`MAX_ABOUT`]
/// characters. `"  Head of Sales "` → `"Head of Sales"`; `"  "` → none.
fn check_about(about: Option<String>) -> Result<Option<String>, &'static str> {
    let trimmed_about = about.as_deref().map(str::trim).unwrap_or_default();
    if trimmed_about.is_empty() {
        return Ok(None);
    }
    if trimmed_about.chars().count() > MAX_ABOUT {
        return Err("Say who they are in at most 1,000 characters.");
    }
    Ok(Some(trimmed_about.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: i64 = 1_791_000_000_000;

    /// Sara, reacting, commenting and reposting, active, with nothing said of her.
    fn sara() -> Advocate {
        Advocate {
            id: "a1".into(),
            account_id: "acc1".into(),
            reacts: true,
            comments: true,
            reposts: true,
            about: None,
            paused_at: None,
            created_by: "u1".into(),
            updated_by: "u1".into(),
            created_at: NOON,
            updated_at: NOON,
        }
    }

    /// A change of nothing, to set one field of.
    fn no_change() -> AdvocateChange {
        AdvocateChange {
            reacts: None,
            comments: None,
            reposts: None,
            about: None,
            paused: None,
        }
    }

    // The table above, row by row.
    #[test]
    fn lets_a_member_manage_only_their_own_accounts_advocate() {
        let omar = Some(Owner::Member {
            member_id: "omar".into(),
        });
        assert!(may_manage_advocate(Role::Admin, "jane", omar.as_ref()));
        assert!(may_manage_advocate(Role::Admin, "jane", None));
        assert!(may_manage_advocate(Role::Member, "omar", omar.as_ref()));
        assert!(!may_manage_advocate(Role::Member, "tom", omar.as_ref()));
        assert!(!may_manage_advocate(
            Role::Member,
            "omar",
            Some(&Owner::Org)
        ));
        assert!(!may_manage_advocate(Role::Member, "omar", None));
    }

    #[test]
    fn opts_out_of_a_part_but_keeps_one_at_least() {
        let without_reposts = AdvocateChange {
            reposts: Some(false),
            ..no_change()
        };
        let likes_and_comments = apply_change(sara(), without_reposts, NOON).unwrap();
        assert!(likes_and_comments.reacts && likes_and_comments.comments);
        assert!(!likes_and_comments.reposts);

        let nothing_at_all = AdvocateChange {
            reacts: Some(false),
            comments: Some(false),
            ..no_change()
        };
        assert!(apply_change(likes_and_comments, nothing_at_all, NOON).is_err());
    }

    #[test]
    fn keeps_about_trimmed_and_forgets_it_blank() {
        let said = AdvocateChange {
            about: Some(Some("  Head of Sales; short, warm ".into())),
            ..no_change()
        };
        let described = apply_change(sara(), said, NOON).unwrap();
        assert_eq!(
            described.about.as_deref(),
            Some("Head of Sales; short, warm")
        );

        let blank = AdvocateChange {
            about: Some(Some("   ".into())),
            ..no_change()
        };
        assert_eq!(
            apply_change(described.clone(), blank, NOON).unwrap().about,
            None
        );
        let cleared = AdvocateChange {
            about: Some(None),
            ..no_change()
        };
        assert_eq!(apply_change(described, cleared, NOON).unwrap().about, None);

        let too_long = AdvocateChange {
            about: Some(Some("a".repeat(MAX_ABOUT + 1))),
            ..no_change()
        };
        assert!(apply_change(sara(), too_long, NOON).is_err());
    }

    #[test]
    fn keeps_when_an_advocate_was_first_paused() {
        let pause = || AdvocateChange {
            paused: Some(true),
            ..no_change()
        };
        let paused = apply_change(sara(), pause(), NOON).unwrap();
        assert_eq!(paused.paused_at, Some(NOON));
        let paused_again = apply_change(paused, pause(), NOON + 60_000).unwrap();
        assert_eq!(paused_again.paused_at, Some(NOON), "the first moment kept");

        let back = AdvocateChange {
            paused: Some(false),
            ..no_change()
        };
        assert_eq!(
            apply_change(paused_again, back, NOON).unwrap().paused_at,
            None
        );
    }
}
