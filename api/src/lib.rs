//! xsocial's API, the backend the desktop app talks to (see docs/cloud.md), run as a Cloudflare
//! Worker and compiled to WebAssembly by worker-build. The Workers runtime calls `fetch` for
//! every request: `routes` decides which action it asks for, `accounts` or `orgs` does it, and
//! a refusal (`http::Refusal`) becomes its JSON error.

use worker::{Context, Date, Env, Request, Response, Result, event};

use crate::http::Refusal;
use crate::models::Db;
use crate::routes::{Route, Routed};

mod accounts;
mod auth;
mod email;
mod http;
mod models;
mod orgs;
mod password;
mod random;
mod routes;
mod secrets;
mod throttle;

/// What every action has to hand: the database, the time the request came in, and the IP it
/// came from, which Cloudflare gives every request (`CF-Connecting-IP`) and a local `wrangler
/// dev` may not.
pub struct Call<'a> {
    pub db: &'a Db,
    pub now: i64,
    pub ip: Option<String>,
}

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
    match answer(route, &mut request, &call).await {
        Ok(response) => Ok(response),
        Err(refusal) => refusal.response(),
    }
}

/// The answer to `route`: the action it names, done.
async fn answer(
    route: Route<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> std::result::Result<Response, Refusal> {
    match route {
        Route::CreateAccount => accounts::create(request, call).await,
        Route::SignIn => accounts::sign_in(request, call).await,
        Route::Sessions => accounts::sessions(request, call).await,
        Route::SignOut => accounts::sign_out(request, call).await,
        Route::EndSession(id) => accounts::end_session(id, request, call).await,
        Route::Me => accounts::me(request, call).await,
        Route::ChangePassword => accounts::change_password(request, call).await,

        Route::CreateOrg => orgs::create(request, call).await,
        Route::Orgs => orgs::list(request, call).await,
        Route::JoinOrg => orgs::join(request, call).await,
        Route::Org(org) => orgs::show(org, request, call).await,
        Route::Members(org) => orgs::members(org, request, call).await,
        Route::SetRole { org, user } => orgs::set_role(org, user, request, call).await,
        Route::RemoveMember { org, user } => orgs::remove(org, user, request, call).await,
        Route::Invite(org) => orgs::invite(org, request, call).await,
        Route::Invitations(org) => orgs::invitations(org, request, call).await,
        Route::Revoke { org, invitation } => orgs::revoke(org, invitation, request, call).await,
    }
}

/// The time, in milliseconds since the epoch. A Worker's clock only moves between requests'
/// awaits, never within a computation, so one reading per request is all an action needs.
fn now() -> i64 {
    // A u64 of milliseconds since 1970 fits an i64 for the next 290 million years.
    Date::now().as_millis() as i64
}
