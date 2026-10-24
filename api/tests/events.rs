//! Publora's webhook (src/events.rs), over HTTP on the real build (packages/testing), against a
//! stand-in of Publora (packages/testing/src/publora.rs): registered as an admin saves the org's
//! key (the old one deleted as a new key is saved, and as the key is cleared), and its events
//! received only when signed with its secret, a publication gone out marking the library's files
//! in it shipped, the first time only.
//!
//! Each test makes its own people and orgs, and gives its org a Publora key of its own, so the
//! tests run at once without meeting, and each reads back only what was sent with its key.

use xsocial_testing::{self as support, tests};

use hmac::{Hmac, Mac};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use sha2::Sha256;

use support::people::{As, Test, text};

/// Saves `key` as `org`'s Publora key, as its admin `by`.
fn save_key(by: &As<'_>, org: &str, key: &str) {
    let saved = by.put(
        &format!("/v1/orgs/{org}/secrets/publora-key"),
        json!({ "value": key }),
    );
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
}

/// The hex HMAC-SHA256 of `body` under `secret`, as Publora signs an event.
fn signature(secret: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("any key");
    mac.update(body);
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Sends `event` to the address a webhook was registered at, as Publora would, signed with
/// `signed` (none when `None`), with no session; the answer's status. It goes to the address's
/// path on the API the tests serve: under `wrangler dev` the Worker reads its own origin as
/// "http://localhost", with no port, which only a deployed API's domain makes whole.
fn send(test: &Test, url: &str, event: &Value, signed: Option<&str>) -> StatusCode {
    let path = &url[url.find("/v1/").expect("an API address")..];
    let body = event.to_string();
    let signature = signed.map(|secret| signature(secret, body.as_bytes()));
    let mut headers = vec![("Content-Type", "application/json")];
    if let Some(signature) = &signature {
        headers.push(("X-Publora-Signature", signature));
    }
    test.api
        .call_bytes(
            Method::POST,
            path,
            &test.ip(),
            "",
            &headers,
            Some(body.into_bytes()),
        )
        .status
}

/// An admin saves the org's Publora key: Publora is asked to send the org's posts' news to the
/// API's events address. A post going out, signed with the webhook's secret, marks the library's
/// file in it shipped, and once only; one forged, or unsigned, is refused. A new key deletes the
/// old webhook and registers one anew; clearing the key forgets it, and its events are no
/// longer taken.
fn hears_publoras_news_of_the_orgs_posts(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let key = "key-events";
    save_key(&test.by(&jane), &org, key);

    // Registered for the org, at the API's own address.
    let webhooks = test.api.publora.webhooks_with(key);
    assert_eq!(webhooks.len(), 1, "{webhooks:?}");
    let webhook = webhooks[0].clone();
    assert!(
        webhook.url.ends_with(&format!("/v1/publora/{org}/events")),
        "{webhook:?}"
    );

    // A post with a photo of the library, out now.
    let uploaded = test.by(&jane).upload(
        &format!("/v1/orgs/{org}/assets?name=team.png&purpose=content"),
        "image/png",
        vec![1, 2, 3],
    );
    let photo = text(&uploaded.body["id"]);
    let publications = format!("/v1/orgs/{org}/publications");
    let drafted = test.by(&jane).post(
        &publications,
        json!({ "content": "Hiring", "channels": ["linkedin-jane"], "assetIds": [photo] }),
    );
    let id = text(&drafted.body["id"]);
    let published = test
        .by(&jane)
        .post(&format!("{publications}/{id}/publish"), json!({}));
    assert_eq!(published.status, StatusCode::OK, "{published:?}");

    // Publora says so, signed: the photo shipped.
    let event = json!({ "version": "1", "event": "post.published",
                        "timestamp": "2026-10-24T14:30:00.000Z",
                        "data": { "postGroupId": id, "platform": "linkedin",
                                  "postedId": "urn:li:share:1", "permalink": null } });
    assert_eq!(
        send(test, &webhook.url, &event, Some(&webhook.secret)),
        StatusCode::OK
    );
    let asset = format!("/v1/orgs/{org}/assets/{photo}");
    let shipped = test.by(&jane).get(&asset).body["shippedAt"].clone();
    assert!(shipped.is_number(), "{shipped:?}");

    // Said twice, it keeps the first day.
    assert_eq!(
        send(test, &webhook.url, &event, Some(&webhook.secret)),
        StatusCode::OK
    );
    assert_eq!(test.by(&jane).get(&asset).body["shippedAt"], shipped);

    // Forged, or unsigned: refused.
    assert_eq!(
        send(test, &webhook.url, &event, Some("not-the-secret")),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(test, &webhook.url, &event, None),
        StatusCode::UNAUTHORIZED
    );

    // A new key: the old webhook deleted, a new one registered.
    save_key(&test.by(&jane), &org, "key-events-2");
    assert!(test.api.publora.webhooks_with(key).is_empty());
    let renewed = test.api.publora.webhooks_with("key-events-2");
    assert_eq!(renewed.len(), 1, "{renewed:?}");
    assert_eq!(
        send(test, &webhook.url, &event, Some(&webhook.secret)),
        StatusCode::UNAUTHORIZED,
        "the old secret no longer signs"
    );

    // The key cleared: the webhook deleted in Publora and forgotten here.
    let cleared = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/secrets/publora-key"));
    assert!(cleared.status.is_success(), "{cleared:?}");
    assert!(test.api.publora.webhooks_with("key-events-2").is_empty());
    assert_eq!(
        send(test, &renewed[0].url, &event, Some(&renewed[0].secret)),
        StatusCode::NOT_FOUND
    );
}

fn main() {
    support::people::run(21, &tests![hears_publoras_news_of_the_orgs_posts]);
}
