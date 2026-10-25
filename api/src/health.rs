//! `GET /health`: whether the API is up, for a release to ask once it deployed
//! (scripts/release.sh), with no session.
//!
//!   200 {"ok": true, "migrations": 31}      the Worker runs and reads its D1, 31 migrations in
//!   500 {"error": "Something went wrong…"}   the Worker runs, but its D1 fails it

use serde::Serialize;
use worker::Response;

use crate::Call;
use crate::http::{self, Refusal};

/// The answer: up, and how many migrations its database has applied (models/migrations.rs).
#[derive(Serialize)]
struct Health {
    ok: bool,
    migrations: i64,
}

/// `GET /health`: reads D1, so that answering 200 proves the Worker reaches its database; a
/// failure to read it is a 500 (`From<worker::Error> for Refusal`), logged.
pub async fn answer(call: &Call<'_>) -> Result<Response, Refusal> {
    let migrations = call.db.migrations().applied().await?;
    Ok(http::json(
        200,
        &Health {
            ok: true,
            migrations,
        },
    )?)
}
