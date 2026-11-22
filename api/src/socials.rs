//! The org's accounts (routes.rs; docs/publora.md, §3): every social account its Publora keys
//! reach, once per org however many keys reach it, read from each key's Publora and kept
//! (models/socials.rs), with whose each is. Every member lists them, syncs a key and sets an
//! owner as `channels::may_set_owner` lets them (an admin any; a member takes a free account or
//! lets theirs go). Every route enters the org first (orgs.rs, `enter`): a 404 for anyone outside
//! it, and for a key or account of another org.
//!
//! ```text
//! GET  /v1/orgs/<org>/publora/accounts?platform=linkedin&key=<id>  { "accounts": [{ "platformId": "linkedin-jane", … }] }
//! POST /v1/orgs/<org>/publora/keys/<id>/sync                       the key, as its sync left it
//! PUT  /v1/orgs/<org>/publora/accounts/<id>/owner                  { "owner": { "kind": "org" } }, or null
//! ```
//!
//! A key is **synced** (its `GET /platform-connections` read, the pretend one's when the org
//! mocks Publora) as it is brought or its value replaced (keys.rs), when a member presses
//! Refresh, and when the accounts are listed if it was last synced over [`SYNC_EVERY_MS`] ago.
//! What it reaches replaces what it reached; an account no key reaches stays, with no keys.

use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::channels::{Owner, Platform};

use crate::Call;
use crate::channels::may_set_owner;
use crate::http::{self, Refusal, sentence};
use crate::ids::parse_org_id;
use crate::keys::open_key;
use crate::mock;
use crate::models::keys::{Key, KeyStatus, SealedKey};
use crate::models::socials::{Account, SeenAccount};
use crate::orgs;
use crate::publora::Publora;
use crate::random;

/// How long a key's sync holds before listing the accounts reads its Publora again: 10 minutes,
/// in milliseconds.
const SYNC_EVERY_MS: i64 = 10 * 60 * 1000;

/// What a key's sync came to: its accounts read and kept; Publora refusing the key (401), which
/// marks it `refused`; or Publora not answering, for this reason, its accounts kept as they were.
#[derive(Debug)]
pub enum SyncOutcome {
    Synced,
    Refused,
    Failed(String),
}

/// `PUT /v1/orgs/<org>/publora/accounts/<id>/owner`: the account's new owner, the org, a member,
/// or nobody (`null`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnerChange {
    owner: Option<Owner>,
}

/// `GET /v1/orgs/<org>/publora/accounts`'s answer.
#[derive(Serialize)]
struct AccountList {
    accounts: Vec<Account>,
}

// --- Routes ---------------------------------------------------------------------------------

/// `GET /v1/orgs/<org>/publora/accounts`: the org's accounts by name, each with whose it is and
/// the keys reaching it, after syncing the keys due ([`sync_due_keys`]); only those on
/// `?platform=` ("linkedin") and reached by `?key=` when given. A 400 for a platform we don't
/// know.
pub async fn list_accounts(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let platform_asked = http::query_as::<Platform>(request, "platform")?;
    let key_asked = http::query(request, "key")?;
    sync_due_keys(call, org).await?;
    let org_accounts = call.db.socials().list(org).await?;
    let shown_accounts = org_accounts
        .into_iter()
        .filter(|account| platform_asked.is_none_or(|platform| account.platform == platform))
        .filter(|account| {
            key_asked
                .as_ref()
                .is_none_or(|key| account.key_ids.contains(key))
        })
        .collect();
    Ok(http::json(
        200,
        &AccountList {
            accounts: shown_accounts,
        },
    )?)
}

/// `POST /v1/orgs/<org>/publora/keys/<id>/sync`: reads the key's accounts from its Publora now,
/// for any member (Refresh); the key, as its sync left it (`refused` when Publora refused it). A
/// 502 saying why when Publora did not answer, its accounts kept as they were.
pub async fn sync_publora_key(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let sealed_key = find_sealed_key(call, org, id).await?;
    if let SyncOutcome::Failed(reason) = sync_key(call, org, &sealed_key).await? {
        return Err(Refusal::new(502, sentence(&reason)));
    }
    let synced_key: Key = find_sealed_key(call, org, id).await?.key;
    Ok(http::json(200, &synced_key)?)
}

/// `PUT /v1/orgs/<org>/publora/accounts/<id>/owner`: makes the org, a member of it, or nobody
/// whose the account is, as `channels::may_set_owner` lets the user (403 otherwise); the account
/// with its owner. A 400 for a member not of the org.
pub async fn set_account_owner(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let owner_change: OwnerChange = http::body(request).await?;
    let account = find_account(call, org, id).await?;
    if !may_set_owner(
        entered.role,
        &entered.user,
        account.owner.as_ref(),
        owner_change.owner.as_ref(),
    ) {
        return Err(Refusal::new(
            403,
            "Only an org's admins can give an account to the org or to another member, or take one from them.",
        ));
    }
    // To one of the org's members (checked: the table's key would refuse another as an error,
    // not a 400), to the org, or to nobody.
    if let Some(Owner::Member { member_id }) = &owner_change.owner
        && call.db.members().role(org, member_id).await?.is_none()
    {
        return Err(Refusal::bad_request("That isn't a member of the org."));
    }
    let owners = call.db.owners();
    match &owner_change.owner {
        Some(new_owner) => {
            owners
                .set(
                    org,
                    &account.platform_id,
                    new_owner,
                    &entered.user,
                    call.now,
                )
                .await?
        }
        None => {
            owners.clear(org, &account.platform_id).await?;
        }
    }
    let owned_account = find_account(call, org, id).await?;
    Ok(http::json(200, &owned_account)?)
}

// --- Syncing --------------------------------------------------------------------------------

/// Syncs each of `org`'s keys last synced over [`SYNC_EVERY_MS`] ago, or never, at once. One that
/// fails is logged and keeps its accounts as they were: the listing goes on with what is kept.
pub async fn sync_due_keys(call: &Call<'_>, org: &str) -> Result<(), Refusal> {
    let org_keys = call.db.keys().list_sealed(org).await?;
    let due_keys: Vec<&SealedKey> = org_keys
        .iter()
        .filter(|sealed_key| is_sync_due(sealed_key.key.synced_at, call.now))
        .collect();
    let outcomes = join_all(
        due_keys
            .iter()
            .map(|sealed_key| sync_key(call, org, sealed_key)),
    )
    .await;
    for (sealed_key, outcome) in due_keys.iter().zip(outcomes) {
        match outcome {
            Ok(SyncOutcome::Synced | SyncOutcome::Refused) => {}
            Ok(SyncOutcome::Failed(reason)) => {
                worker::console_warn!("org {org}: key {} not synced: {reason}", sealed_key.key.id)
            }
            Err(refusal) => return Err(refusal),
        }
    }
    Ok(())
}

/// Reads from Publora the accounts `sealed_key` reaches, and saves them.
///
/// An org using the pretend Publora reads them from the pretend one. What happens next depends
/// on Publora's answer:
///
/// - **It answers:** in one batch, the accounts it lists are added or updated, the key's list of
///   accounts is replaced, and the key is marked `working` as of now.
/// - **It refuses the key (401):** the key is marked `refused`, and its accounts are kept.
/// - **It doesn't answer:** the key and its accounts are kept as they are, and it is asked
///   again after [`SYNC_EVERY_MS`].
pub async fn sync_key(
    call: &Call<'_>,
    org: &str,
    sealed_key: &SealedKey,
) -> Result<SyncOutcome, Refusal> {
    let key_value = open_key(call, sealed_key)?;
    let org_settings = call.db.settings().read_org(&parse_org_id(org)?).await?;
    let channels_answer = if org_settings.mock_publora {
        Ok(mock::connections_for(&key_value).channels())
    } else {
        Publora::new(&call.publora_url, key_value).channels().await
    };
    let keys_table = call.db.keys();
    let key_id = sealed_key.key.id.as_str();
    let read_channels = match channels_answer {
        Ok(read_channels) => read_channels,
        Err(error) if error.is_key_refused() => {
            keys_table
                .record_sync(org, key_id, KeyStatus::Refused, call.now)?
                .run()
                .await?;
            return Ok(SyncOutcome::Refused);
        }
        Err(error) => {
            keys_table
                .record_sync(org, key_id, sealed_key.key.status, call.now)?
                .run()
                .await?;
            return Ok(SyncOutcome::Failed(error.to_string()));
        }
    };

    // A new id for each account. Only an account the org hasn't seen before uses its id; one
    // already saved keeps the id it has.
    let new_ids = read_channels
        .iter()
        .map(|_| random::id())
        .collect::<Result<Vec<_>, _>>()?;
    let seen_accounts: Vec<SeenAccount<'_>> = read_channels
        .iter()
        .zip(&new_ids)
        .map(|(channel, new_id)| SeenAccount {
            id: new_id,
            platform: channel.platform,
            connection: &channel.connection,
        })
        .collect();
    // The accounts and the key's new status, saved together: all of it, or none.
    let mut sync_statements = call
        .db
        .socials()
        .save_seen(org, key_id, &seen_accounts, call.now)?;
    sync_statements.push(keys_table.record_sync(org, key_id, KeyStatus::Working, call.now)?);
    call.db.batch(sync_statements).await?;
    Ok(SyncOutcome::Synced)
}

// --- What the routes share ------------------------------------------------------------------

/// `org`'s key `id`, or a 404 for none of the org's.
async fn find_sealed_key(call: &Call<'_>, org: &str, id: &str) -> Result<SealedKey, Refusal> {
    call.db
        .keys()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// `org`'s account `id`, or a 404 for none of the org's.
async fn find_account(call: &Call<'_>, org: &str, id: &str) -> Result<Account, Refusal> {
    call.db
        .socials()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

// --- Rules ----------------------------------------------------------------------------------

/// Whether a key last synced at `synced_at` (none: never) is due to be synced again at `now`:
/// when never, or over [`SYNC_EVERY_MS`] ago. At 12:00, one synced at 11:55 is not; at 11:45, it
/// is.
fn is_sync_due(synced_at: Option<i64>, now: i64) -> bool {
    synced_at.is_none_or(|synced_at| now - synced_at > SYNC_EVERY_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE_MS: i64 = 60 * 1000;

    #[test]
    fn syncs_a_key_never_synced_or_synced_over_ten_minutes_ago() {
        let noon = 12 * 60 * MINUTE_MS;
        assert!(is_sync_due(None, noon));
        assert!(!is_sync_due(Some(noon - 5 * MINUTE_MS), noon));
        assert!(!is_sync_due(Some(noon - 10 * MINUTE_MS), noon));
        assert!(is_sync_due(Some(noon - 15 * MINUTE_MS), noon));
    }
}
