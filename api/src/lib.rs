//! xsocial's API, the backend the desktop app talks to (see docs/cloud.md), run as a Cloudflare
//! Worker and compiled to WebAssembly by worker-build. The Workers runtime calls `fetch` for
//! every request: `routes` decides which action it asks for, `accounts` does it, and a refusal
//! (`http::Refusal`) becomes its JSON error.

use worker::{Context, Date, Env, Request, Response, Result, event};

use crate::accounts::Call;
use crate::http::Refusal;
use crate::models::Db;
use crate::routes::Routed;

mod accounts;
mod auth;
mod email;
mod http;
mod models;
mod password;
mod random;
mod routes;
mod secrets;
mod throttle;

/// Answers one request.
#[event(fetch)]
async fn fetch(mut request: Request, env: Env, _context: Context) -> Result<Response> {
    let path = request.path();
    let route = match routes::route(&request.method(), &path) {
        Routed::To(route) => route,
        Routed::MethodNotAllowed => return Refusal::method_not_allowed().response(),
        Routed::NotFound => return Refusal::not_found().response(),
    };

    let db = Db::new(env.d1("DB")?);
    let call = Call {
        db: &db,
        now: now(),
        ip: request.headers().get("CF-Connecting-IP")?,
    };
    match accounts::answer(route, &mut request, &call).await {
        Ok(response) => Ok(response),
        Err(refusal) => refusal.response(),
    }
}

/// The time, in milliseconds since the epoch. A Worker's clock only moves between requests'
/// awaits, never within a computation, so one reading per request is all an action needs.
fn now() -> i64 {
    // A u64 of milliseconds since 1970 fits an i64 for the next 290 million years.
    Date::now().as_millis() as i64
}
