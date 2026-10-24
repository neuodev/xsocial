//! Channels (routes.rs; docs/content.md, §4.4): the accounts connected to the org's Publora, on
//! every platform we publish to, which its publications go out on. Publora keeps them, and the
//! API stores nothing of them: each listing asks Publora. Any member lists them; the route
//! enters the org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! ```text
//! GET /v1/orgs/<org>/channels   { "channels": [{ "platform": "linkedin",
//!                                                "platformId": "linkedin-Tz9W5i6ZYG", … }] }
//! ```

use serde::Serialize;
use worker::{Request, Response};
use xsocial_core::channels::Channel;

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::orgs;
use crate::publora::Publora;

#[derive(Serialize)]
struct Channels {
    channels: Vec<Channel>,
}

/// `GET /v1/orgs/<org>/channels`: the org's channels, in the order Publora lists them. One on a
/// platform we don't publish to yet is left out. A 409 until an admin saves the org's Publora
/// key; a 502 saying why when Publora refuses (a rejected key, Publora down).
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let Some(key) = call.publisher().key(org).await? else {
        return Err(Refusal::new(
            409,
            "The org has no Publora key yet: an admin saves it in Settings.",
        ));
    };
    let channels = Publora::new(&call.publora_url, key)
        .channels()
        .await
        .map_err(|error| Refusal::new(502, sentence(&error.to_string())))?;
    Ok(http::json(200, &Channels { channels })?)
}
