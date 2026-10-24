//! Publora's webhook (docs/content.md, §3): how the org's windows hear at once that one of its
//! publications was scheduled, went out, failed or went back to draft, rather than when they
//! next read.
//!
//! - **Registered** as an admin saves the org's Publora key (settings.rs, `set_secret`): the
//!   address the API was reached at, `<origin>/v1/publora/<org>/events`, for the events below;
//!   Publora's id for it and its signing secret, sealed, kept (models/webhooks.rs). One before
//!   it is deleted first. Publora refuses a local address (development): the key is saved
//!   all the same, and the windows hear when they next read.
//! - **Forgotten** as the key is cleared, deleted in Publora too.
//! - **Received** at `POST /v1/publora/<org>/events`, with no session (Publora sends it): the
//!   raw body's HMAC-SHA256 under the secret must be its `X-Publora-Signature` (hex), checked in
//!   constant time, else a 401. The org's desktops are told "changed" (lib.rs, as for any write
//!   of the org's: routes.rs, `changes`); a publication that went out marks the library's files
//!   in it shipped (models/publications.rs, `ship`).

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use worker::{Request, Response};

use crate::Call;
use crate::http::{self, Refusal};
use crate::publora::Publora;
use crate::settings::cipher;

/// What the org's webhook hears of: a publication scheduled, gone out on a channel, failed on
/// one, or taken back to draft (a file changed, a check before sending failed).
const EVENTS: [&str; 4] = [
    "post.scheduled",
    "post.published",
    "post.failed",
    "post.demoted",
];

/// The header each event's signature comes in.
const SIGNATURE: &str = "X-Publora-Signature";

/// An event as Publora sends it, read loosely: `{ "version": "1", "event": "post.published",
/// "timestamp": "…", "data": { "postGroupId": "507f…", … } }`.
#[derive(Deserialize)]
struct Event {
    event: String,
    data: EventData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventData {
    #[serde(default)]
    post_group_id: Option<String>,
}

/// What the route answers Publora: `{ "received": true }`.
#[derive(Serialize)]
struct Received {
    received: bool,
}

/// Where the webhook's secret belongs, which it is sealed bound to: "<org>:publora-webhook".
fn place(org: &str) -> String {
    format!("{org}:publora-webhook")
}

/// Registers `org`'s webhook with its Publora under its new `key`, sending to the API at
/// `origin` ("https://api.xsocial.ahmedghait.com"), in place of any before it, deleted under the
/// key it was registered with (`old`: another account's, maybe). Best effort: a refusal (a local
/// address, a key Publora won't take) leaves the org without one, logged, and saves its key all
/// the same; its windows hear when they next read.
pub async fn register(call: &Call<'_>, org: &str, old: Option<String>, key: &str, origin: &str) {
    unregister(call, org, old).await;
    let publora = Publora::new(&call.publora_url, key.to_string());
    let url = format!("{origin}/v1/publora/{org}/events");
    let created = match publora.create_webhook(&url, &EVENTS).await {
        Ok(created) => created,
        Err(error) => {
            worker::console_warn!("org {org}: Publora took no webhook at {url}: {error}");
            return;
        }
    };
    let kept = async {
        let sealed = cipher(call)?
            .seal(&created.secret, &place(org))
            .map_err(Refusal::internal)?;
        call.db
            .webhooks()
            .save(org, &created.id, &sealed, call.now)
            .await?;
        Ok::<(), Refusal>(())
    };
    if let Err(error) = kept.await {
        worker::console_warn!("org {org}: its webhook couldn't be kept: {error:?}");
    }
}

/// Forgets `org`'s webhook as its key is cleared or replaced, deleting it in Publora under the
/// `key` it was registered with, when known. Best effort, as registering is.
pub async fn unregister(call: &Call<'_>, org: &str, key: Option<String>) {
    match key {
        Some(key) => forget(call, org, &Publora::new(&call.publora_url, key)).await,
        None => {
            if let Err(error) = call.db.webhooks().remove(org).await {
                worker::console_warn!("org {org}: its webhook couldn't be forgotten: {error}");
            }
        }
    }
}

/// Deletes `org`'s webhook in `publora` (one already gone there is fine), and forgets it here.
async fn forget(call: &Call<'_>, org: &str, publora: &Publora) {
    let webhooks = call.db.webhooks();
    let Ok(Some(webhook)) = webhooks.find(org).await else {
        return;
    };
    if let Err(error) = publora.delete_webhook(&webhook.webhook_id).await {
        worker::console_warn!("org {org}: Publora kept its old webhook: {error}");
    }
    if let Err(error) = webhooks.remove(org).await {
        worker::console_warn!("org {org}: its webhook couldn't be forgotten: {error}");
    }
}

/// `POST /v1/publora/<org>/events`: one of Publora's events about `org`'s publications. A 401
/// for one not signed with the org's webhook secret (or with no signature), a 404 for an org
/// with no webhook, a 400 for a body that isn't an event; else `{ "received": true }`, its
/// desktops told "changed", and, for one gone out, the library's files in it marked shipped.
pub async fn receive(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    // The raw body, as signed: parsed only once it is known to be Publora's.
    let body = request.bytes().await?;
    let signature = request
        .headers()
        .get(SIGNATURE)?
        .ok_or_else(|| Refusal::new(401, "The event isn't signed."))?;
    let webhook = call
        .db
        .webhooks()
        .find(org)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let secret = cipher(call)?
        .open(&webhook.sealed, &place(org))
        .map_err(Refusal::internal)?;
    if !signed(&secret, &body, &signature) {
        return Err(Refusal::new(401, "The event's signature doesn't match."));
    }

    // What it says: a publication gone out ships the library's files in it.
    let event: Event = serde_json::from_slice(&body)
        .map_err(|_| Refusal::bad_request("That isn't one of Publora's events."))?;
    if event.event == "post.published"
        && let Some(id) = &event.data.post_group_id
    {
        call.db.publications().ship(org, id, call.now).await?;
    }
    Ok(http::json(200, &Received { received: true })?)
}

/// Whether `signature` (hex, as Publora writes it) is the HMAC-SHA256 of `body` under
/// `secret`, compared in constant time, so a forger learns nothing from how long a wrong one
/// takes to refuse. One that isn't hex is no signature.
///
/// | secret | body                           | signature                            | signed |
/// | ------ | ------------------------------ | ------------------------------------ | ------ |
/// | "Jefe" | "what do ya want for nothing?" | "5bdcc146…64ec3843" (RFC 4231, 2)    | yes    |
/// | "Jefe" | "what do ya want for nothing!" | the same                             | no     |
/// | "Jefe" | the first                      | "not hex"                            | no     |
fn signed(secret: &str, body: &[u8], signature: &str) -> bool {
    let Some(given) = bytes_of(signature.trim()) else {
        return false;
    };
    // An HMAC takes a key of any length, so making one never fails.
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    mac.verify_slice(&given).is_ok()
}

/// Hex as bytes: "5bdc" → [0x5b, 0xdc]; `None` for an odd length or a character that isn't hex.
fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) || !hex.is_ascii() {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 4231's second test case: a short key, and a body under one block.
    const KEY: &str = "Jefe";
    const BODY: &[u8] = b"what do ya want for nothing?";
    const MAC: &str = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";

    #[test]
    fn checks_a_signature_in_constant_time() {
        assert!(signed(KEY, BODY, MAC));
        assert!(signed(KEY, BODY, &format!(" {MAC}\n")));
        assert!(!signed(KEY, b"what do ya want for nothing!", MAC));
        assert!(!signed("Jeff", BODY, MAC));
        assert!(!signed(KEY, BODY, "not hex"));
        assert!(!signed(KEY, BODY, &MAC[..62]));
        assert!(!signed(KEY, BODY, ""));
    }

    #[test]
    fn reads_hex() {
        assert_eq!(bytes_of("5bdc"), Some(vec![0x5b, 0xdc]));
        assert_eq!(bytes_of("5bd"), None);
        assert_eq!(bytes_of("zz"), None);
        assert_eq!(bytes_of("é1"), None);
    }
}
