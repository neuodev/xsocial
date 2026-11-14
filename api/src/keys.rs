//! Publora keys (routes.rs; docs/publora.md, §2): the Publora API keys of the org, every one the
//! org's. Every member lists them, each only as its hint; the org's admins bring, rename,
//! replace and remove them (a 403 for a member). Every route enters the org first (orgs.rs,
//! `enter`): a 404 for anyone outside it, and for a key of another org.
//!
//! ```text
//! GET    /v1/orgs/<org>/publora/keys       { "keys": [{ "id": "…", "name": "Agency", …, "publishes": false }] }
//! POST   /v1/orgs/<org>/publora/keys       { "name": "Agency", "key": "sk_…" }
//!                                          → 201 { "key": { … }, "sameAs": [{ "name": "Agency 2", … }] }
//! PUT    /v1/orgs/<org>/publora/keys/<id>  { "name": "Agency EU", "key": "sk_…", "publishes": true }
//! DELETE /v1/orgs/<org>/publora/keys/<id>
//! ```
//!
//! The same key may be brought twice: it is kept twice, and bringing it answers which keys it is
//! the same as (`sameAs`), found by opening each of the org's (they are few: at most
//! [`MAX_KEYS`]).
//!
//! The org's posts live in its **publishing** key's Publora (docs/content.md), whose webhook is
//! registered with it (events.rs). The org's first key publishes; an admin moves it to another.
//! Until the accounts come (docs/publora.md, stage 2b), each member's LinkedIn connection is one
//! of the publishing key's, so whenever that key's Publora changes (its value replaced, another
//! key publishing, the key removed) their connections are forgotten, as a new org key always did.

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::settings::hint;

use crate::Call;
use crate::events;
use crate::http::{self, Refusal};
use crate::models::keys::{Key, NewKey, SealedKey};
use crate::orgs;
use crate::random;
use crate::settings::{admin, cipher};
use crate::socials;

/// The longest name of a key, in characters: "Agency EU" is 9.
const MAX_NAME: usize = 100;

/// The longest key, in characters: far more than a Publora key, as for every secret.
const MAX_VALUE: usize = 500;

/// The most keys an org keeps.
const MAX_KEYS: usize = 50;

/// The name the org's first key takes when brought through the old secrets route: the one key
/// 0055 moved in took it too.
const FIRST_NAME: &str = "Publora";

/// `POST /v1/orgs/<org>/publora/keys`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyToAdd {
    name: String,
    key: String,
}

/// `PUT /v1/orgs/<org>/publora/keys/<id>`: what changes, each left out staying as it was.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyChange {
    #[serde(default)]
    name: Option<String>,
    /// The key's new value, in place of the old one.
    #[serde(default)]
    key: Option<String>,
    /// Only `true`: the org publishes through this key from now on.
    #[serde(default)]
    publishes: Option<bool>,
}

/// `GET /v1/orgs/<org>/publora/keys`'s answer.
#[derive(Serialize)]
struct KeyList {
    keys: Vec<Key>,
}

/// What adding a key answers: it, and the org's keys of the same value.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AddedKey {
    key: Key,
    same_as: Vec<Key>,
}

/// A key to store in `org`, checked: its name and value, the admin bringing it, and the API's
/// origin, for the webhook of a key that publishes.
struct KeyToStore<'a> {
    org: &'a str,
    name: &'a str,
    value: &'a str,
    by: &'a str,
    origin: &'a str,
}

// --- Routes ---------------------------------------------------------------------------------

/// `GET /v1/orgs/<org>/publora/keys`: every key of the org, in the order they were brought.
pub async fn list_keys(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let keys = call.db.keys().list(org).await?;
    Ok(http::json(200, &KeyList { keys })?)
}

/// `POST /v1/orgs/<org>/publora/keys`: keeps a key of the org's, for its admins, sealed; 201
/// with it and the keys it is the same as. The org's first key publishes, its webhook
/// registered (events.rs). A 400 for a blank or long name or key, a 409 for a name the org has
/// already, or past [`MAX_KEYS`].
pub async fn add_key(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    let key_to_add: KeyToAdd = http::body(request).await?;
    let name = check_key_name(&key_to_add.name).map_err(Refusal::bad_request)?;
    let value = check_key_value(&key_to_add.key).map_err(Refusal::bad_request)?;
    let origin = request.url()?.origin().ascii_serialization();
    let key_to_store = KeyToStore {
        org,
        name,
        value,
        by: &entered.user,
        origin: &origin,
    };
    let added_key = store_key(call, &key_to_store).await?;
    Ok(http::json(201, &added_key)?)
}

/// `PUT /v1/orgs/<org>/publora/keys/<id>`: renames the key, replaces its value, or makes it the
/// one the org publishes through, for its admins; the key as it is then. A 400 for a blank or
/// long name or key, or `publishes` false; a 409 for a name the org has already.
pub async fn update_key(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    let key_change: KeyChange = http::body(request).await?;
    let sealed_key = find_key(call, org, id).await?;
    // Every part checked before any is kept, so a refused change keeps nothing of itself.
    if key_change.publishes == Some(false) {
        return Err(Refusal::bad_request(
            "To stop publishing through this key, publish through another of the org's.",
        ));
    }
    let new_name = key_change
        .name
        .as_deref()
        .map(check_key_name)
        .transpose()
        .map_err(Refusal::bad_request)?;
    let new_value = key_change
        .key
        .as_deref()
        .map(check_key_value)
        .transpose()
        .map_err(Refusal::bad_request)?;

    let keys = call.db.keys();
    if let Some(new_name) = new_name
        && !keys.rename(org, id, new_name, call.now).await?
    {
        return Err(name_taken_refusal(new_name));
    }
    let origin = request.url()?.origin().ascii_serialization();
    if let Some(new_value) = new_value {
        replace_key_value(call, org, &sealed_key, new_value, &origin).await?;
    }
    if key_change.publishes == Some(true) && !sealed_key.key.publishes {
        switch_publishing_key(call, org, &sealed_key, new_value, &origin).await?;
    }
    let updated_key = find_key(call, org, id).await?.key;
    Ok(http::json(200, &updated_key)?)
}

/// `DELETE /v1/orgs/<org>/publora/keys/<id>`: removes the key, for the org's admins. The
/// publishing key takes the org's webhook with it, deleted in Publora under it, and the members'
/// connections, which were its Publora's: the org publishes through no key until an admin
/// chooses another.
pub async fn delete_key(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    let sealed_key = find_key(call, org, id).await?;
    erase_key(call, org, &sealed_key).await?;
    Ok(http::done()?)
}

// --- The old secrets route's work (settings.rs) ---------------------------------------------

/// `PUT /v1/orgs/<org>/secrets/publora-key`'s work, which desktops from before keys still ask:
/// `value` becomes the org's publishing key's, replacing its value, or the org's first key,
/// "Publora", when it publishes through none; its hint. For the admin `by`, the API reached at
/// `origin`.
pub async fn save_publishing_key(
    call: &Call<'_>,
    org: &str,
    value: &str,
    by: &str,
    origin: &str,
) -> Result<String, Refusal> {
    if let Some(publishing_key) = call.db.keys().find_publishing(org).await? {
        replace_key_value(call, org, &publishing_key, value, origin).await?;
        return Ok(hint(value));
    }
    let first_key = KeyToStore {
        org,
        name: FIRST_NAME,
        value,
        by,
        origin,
    };
    Ok(store_key(call, &first_key).await?.key.hint)
}

/// `DELETE /v1/orgs/<org>/secrets/publora-key`'s work: removes the org's publishing key, if it
/// has one, as [`delete_key`] removes a key.
pub async fn delete_publishing_key(call: &Call<'_>, org: &str) -> Result<(), Refusal> {
    let Some(publishing_key) = call.db.keys().find_publishing(org).await? else {
        return Ok(());
    };
    erase_key(call, org, &publishing_key).await
}

// --- What the routes share ------------------------------------------------------------------

/// `org`'s key `id`, or a 404 for none of the org's.
async fn find_key(call: &Call<'_>, org: &str, id: &str) -> Result<SealedKey, Refusal> {
    call.db
        .keys()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// Stores the key `key_to_store`, sealed under its own place, and answers it with the org's keys
/// of the same value. The org's first key publishes: the members' connections are forgotten, and
/// Publora is asked to send its news to the API's origin. A 409 past [`MAX_KEYS`], or for a name
/// the org has already.
async fn store_key(call: &Call<'_>, key_to_store: &KeyToStore<'_>) -> Result<AddedKey, Refusal> {
    let (org, value) = (key_to_store.org, key_to_store.value);
    let keys = call.db.keys();
    let org_keys = keys.list_sealed(org).await?;
    if org_keys.len() >= MAX_KEYS {
        return Err(Refusal::new(
            409,
            format!("An org keeps at most {MAX_KEYS} Publora keys."),
        ));
    }
    let same_keys = find_same_keys(call, &org_keys, value)?;

    // Sealed bound to its own place, so a sealed value copied to another row never opens there.
    let id = random::id()?;
    let place = key_place(org, &id);
    let sealed_value = cipher(call)?
        .seal(value, &place)
        .map_err(Refusal::internal)?;
    let new_key = NewKey {
        id: &id,
        name: key_to_store.name,
        sealed: &sealed_value,
        hint: &hint(value),
        place: &place,
        by: key_to_store.by,
        now: call.now,
    };
    if !keys.add(org, &new_key).await? {
        return Err(name_taken_refusal(key_to_store.name));
    }
    let stored_key = find_key(call, org, &id).await?;
    // A publishing key is a new Publora for the members' connections, as any before it was:
    // they are forgotten, and its webhook registered.
    if stored_key.key.publishes {
        call.db
            .batch(vec![call.db.settings().forget_platforms(org)?])
            .await?;
        events::register(call, org, None, value, key_to_store.origin).await;
    }
    // Its accounts read at once; Publora refusing or not answering is the key's status to show.
    socials::sync_key(call, org, &stored_key).await?;
    Ok(AddedKey {
        key: find_key(call, org, &id).await?.key,
        same_as: same_keys,
    })
}

/// Removes `org`'s key `sealed_key`. The publishing key takes the org's webhook with it, deleted
/// in Publora under it, and the members' connections, which were its Publora's.
async fn erase_key(call: &Call<'_>, org: &str, sealed_key: &SealedKey) -> Result<(), Refusal> {
    if sealed_key.key.publishes {
        let value = open_key(call, sealed_key)?;
        events::unregister(call, org, Some(value)).await;
        call.db
            .batch(vec![call.db.settings().forget_platforms(org)?])
            .await?;
    }
    call.db.keys().remove(org, &sealed_key.key.id).await?;
    Ok(())
}

/// Replaces `sealed_key`'s value with `new_value`, sealed under its own place. For the publishing
/// key, whose Publora account may now be another, the org's webhook moves to it (registered under
/// the new value, the old one's deleted under the old) and the members' connections are forgotten.
async fn replace_key_value(
    call: &Call<'_>,
    org: &str,
    sealed_key: &SealedKey,
    new_value: &str,
    origin: &str,
) -> Result<(), Refusal> {
    let sealed_value = cipher(call)?
        .seal(new_value, &sealed_key.place)
        .map_err(Refusal::internal)?;
    let old_value = sealed_key
        .key
        .publishes
        .then(|| open_key(call, sealed_key))
        .transpose()?;
    call.db
        .keys()
        .replace_value(
            org,
            &sealed_key.key.id,
            &sealed_value,
            &hint(new_value),
            call.now,
        )
        .await?;
    if sealed_key.key.publishes {
        call.db
            .batch(vec![call.db.settings().forget_platforms(org)?])
            .await?;
        events::register(call, org, old_value, new_value, origin).await;
    }
    // The new value's accounts read at once, in place of the old one's.
    let replaced_key = find_key(call, org, &sealed_key.key.id).await?;
    socials::sync_key(call, org, &replaced_key).await?;
    Ok(())
}

/// Makes `next_key` the key the org publishes through: the webhook moves to it from the key
/// publishing before (`next_value` is `next_key`'s when just replaced; else it is opened), and
/// the members' connections, the other Publora's, are forgotten.
async fn switch_publishing_key(
    call: &Call<'_>,
    org: &str,
    next_key: &SealedKey,
    next_value: Option<&str>,
    origin: &str,
) -> Result<(), Refusal> {
    let keys = call.db.keys();
    let previous_key = keys.find_publishing(org).await?;
    let previous_value = previous_key
        .as_ref()
        .map(|previous_key| open_key(call, previous_key))
        .transpose()?;
    let next_value = match next_value {
        Some(next_value) => next_value.to_string(),
        None => open_key(call, next_key)?,
    };
    keys.set_publishing(org, &next_key.key.id, call.now).await?;
    call.db
        .batch(vec![call.db.settings().forget_platforms(org)?])
        .await?;
    events::register(call, org, previous_value, &next_value, origin).await;
    Ok(())
}

/// The keys among `org_keys` whose value is `value`: each opened to compare, as only their sealed
/// values are kept.
fn find_same_keys(
    call: &Call<'_>,
    org_keys: &[SealedKey],
    value: &str,
) -> Result<Vec<Key>, Refusal> {
    let mut same_keys = Vec::new();
    for org_key in org_keys {
        if open_key(call, org_key)? == value {
            same_keys.push(org_key.key.clone());
        }
    }
    Ok(same_keys)
}

/// `sealed_key`'s value, opened under its place; a 500 when it cannot be.
pub fn open_key(call: &Call<'_>, sealed_key: &SealedKey) -> Result<String, Refusal> {
    cipher(call)?
        .open(&sealed_key.sealed, &sealed_key.place)
        .map_err(Refusal::internal)
}

/// The 409 for a name the org has already: "There is a key named “Agency” already."
fn name_taken_refusal(name: &str) -> Refusal {
    Refusal::new(409, format!("There is a key named “{name}” already."))
}

// --- Rules ----------------------------------------------------------------------------------

/// A key's name as kept, trimmed: "  Agency " → "Agency"; why not, for a blank one or one over
/// [`MAX_NAME`] characters.
fn check_key_name(name: &str) -> Result<&str, String> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err("Name the key, as the org calls it: “Agency”.".to_string());
    }
    if trimmed_name.chars().count() > MAX_NAME {
        return Err(format!("A key's name is at most {MAX_NAME} characters."));
    }
    Ok(trimmed_name)
}

/// A key's value as kept, trimmed; why not, for a blank one or one over [`MAX_VALUE`]
/// characters.
fn check_key_value(value: &str) -> Result<&str, String> {
    let trimmed_value = value.trim();
    if trimmed_value.is_empty() {
        return Err("Give the key, as Publora shows it.".to_string());
    }
    if trimmed_value.chars().count() > MAX_VALUE {
        return Err(format!("A key is at most {MAX_VALUE} characters."));
    }
    Ok(trimmed_value)
}

/// Where a key belongs, which it is sealed bound to: "<org>:publora-key:<id>".
fn key_place(org: &str, id: &str) -> String {
    format!("{org}:publora-key:{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_name_trimmed_never_blank_or_long() {
        assert_eq!(check_key_name("  Agency "), Ok("Agency"));
        assert!(check_key_name("   ").is_err());
        assert_eq!(
            check_key_name(&"a".repeat(MAX_NAME)).map(str::len),
            Ok(MAX_NAME)
        );
        assert!(check_key_name(&"a".repeat(MAX_NAME + 1)).is_err());
    }

    #[test]
    fn keeps_a_value_trimmed_never_blank_or_long() {
        assert_eq!(check_key_value(" sk_pub_1 "), Ok("sk_pub_1"));
        assert!(check_key_value("").is_err());
        assert!(check_key_value(&"k".repeat(MAX_VALUE + 1)).is_err());
    }

    #[test]
    fn binds_each_key_to_its_own_place() {
        assert_eq!(key_place("acme", "k1"), "acme:publora-key:k1");
    }
}
