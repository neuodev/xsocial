//! xsocial's API, the backend the desktop app talks to (see docs/cloud.md), run as a Cloudflare
//! Worker and compiled to WebAssembly by worker-build. The Workers runtime calls `fetch` for
//! every request; what each one is answered is decided in `routes`.

use worker::{Context, Env, Request, Response, Result, event};

mod routes;

/// Answers one request.
#[event(fetch)]
async fn fetch(request: Request, _env: Env, _context: Context) -> Result<Response> {
    let answer = routes::answer(&request.method(), &request.path());
    Ok(Response::ok(answer.body)?.with_status(answer.status))
}
