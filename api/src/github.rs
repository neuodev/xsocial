//! The agent's questions of GitHub (routes.rs): a GraphQL query, asked of GitHub's API with the
//! org's GitHub token (its secret `github-token`, src/settings.rs), which is unsealed only here
//! and never sent anywhere but to GitHub. Any member asks, as their agent does, through their
//! desktop (its `query_github` tool); the org's repositories it reads are listed apart
//! (src/repositories.rs).
//!
//! ```json
//! POST /v1/orgs/<org>/github/graphql  { "query": "query($q: String!) { search(query: $q, …) { … } }",
//!                                       "variables": { "q": "repo:acme/app is:pr is:merged merged:>=2026-10-19" } }
//! 200                                 GitHub's answer, as it came: { "data": { … }, "errors": [ … ] }
//! ```
//!
//! It only reads: a document defining a mutation or a subscription is refused before GitHub is
//! asked (src/graphql.rs). The pull requests linked to issues are read through the same door
//! ([`ask`], src/issues/pulls.rs). What it may read is what the token may: the org's admins give it only
//! the repositories they list (a fine-grained token, read-only, on those repositories).
//!
//! GitHub is at `GITHUB_URL` (wrangler.jsonc's vars): its real address, and the tests' own
//! stand-in when they run (packages/testing/src/github.rs). Its REST API is read too ([`get`]),
//! for a pull request's changed files and their patches, which GraphQL doesn't give.

use serde::Deserialize;
use serde_json::{Map, Value, json};
use wasm_bindgen::JsValue;
use worker::{Fetch, Headers, Method, Request, RequestInit, Response};

use crate::Call;
use crate::graphql::read_only_problem;
use crate::http::{self, Refusal, sentence};
use crate::ids::parse_org_id;
use crate::models::settings::Secret;
use crate::orgs;
use crate::settings::{cipher, place};

/// GitHub's API, where `GITHUB_URL` points unless the tests set their stand-in's.
pub const API: &str = "https://api.github.com";

/// Who asks, as GitHub requires every request to say.
const USER_AGENT: &str = "xsocial";

/// `POST /v1/orgs/<org>/github/graphql`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Question {
    /// The GraphQL document: one or more queries, and their fragments.
    query: String,
    /// Its variables by name; none when left out.
    #[serde(default)]
    variables: Option<Map<String, Value>>,
    /// Which of its queries to run, when it defines more than one.
    #[serde(default, rename = "operationName")]
    operation_name: Option<String>,
}

/// `POST /v1/orgs/<org>/github/graphql`: asks GitHub the question with the org's token, for any
/// member, and answers what GitHub answered, `data` and `errors` as they came (a repository the
/// token can't see is an error in `errors`, beside the rest's data). A 400 for a document that
/// doesn't only read, or is empty or over 20,000 characters; a 409 while the org has no token;
/// a 502 when GitHub refused (a token it doesn't take, a limit reached) or couldn't be reached.
pub async fn query(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;

    // The question, refused before the token is even unsealed when it would change anything.
    let question: Question = http::body(request).await?;
    if let Some(problem) = read_only_problem(&question.query) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }

    // Asked as it came, its variables an empty object when none were given.
    let body = json!({
        "query": question.query,
        "variables": question.variables.unwrap_or_default(),
        "operationName": question.operation_name,
    });
    let answer = ask(call, org, &body).await?;
    Ok(http::json(200, &answer)?)
}

/// Sends `body` (`{ "query", "variables" }`) to GitHub's GraphQL endpoint with `org`'s token,
/// and returns GitHub's answer as it came: `{ "data": { … }, "errors": [ … ] }`.
///
/// The agent's questions use it (here), and so do the pull requests (src/issues/pulls.rs).
///
/// - While the org has no token, it is refused with a 409.
/// - When GitHub refuses, can't be reached, or answers something that isn't JSON, it is
///   refused with a 502.
pub async fn ask(call: &Call<'_>, org: &str, body: &Value) -> Result<Value, Refusal> {
    let github_token = open_token(call, org).await?;
    let (status, text) = post(&call.github_url, &github_token, body).await?;

    // A refusal passes on GitHub's reason (a bad token, a limit reached). Any 2xx answer must
    // be JSON.
    if !(200..300).contains(&status) {
        return Err(Refusal::new(502, refused(status, &text)));
    }
    serde_json::from_str(&text)
        .map_err(|_| Refusal::new(502, "GitHub answered something that isn't JSON."))
}

/// Asks GitHub's REST API for `path`, such as
/// "/repos/acme/app/pulls/118/files?per_page=100&page=1", with `org`'s token, and returns the
/// answer as JSON.
///
/// It is for what GraphQL doesn't give, such as a pull request's files with their patches
/// (src/diffs/start.rs).
///
/// - When GitHub has nothing there (404), it returns `None`. GitHub also answers 404 for a
///   repository the token can't see.
/// - While the org has no token, it is refused with a 409.
/// - When GitHub refuses otherwise, can't be reached, or answers something that isn't JSON, it
///   is refused with a 502.
pub async fn get(call: &Call<'_>, org: &str, path: &str) -> Result<Option<Value>, Refusal> {
    let github_token = open_token(call, org).await?;

    // The token, who is asking (GitHub refuses a request without a User-Agent), and the version
    // of the API to answer in.
    let headers = Headers::new();
    headers.set("Authorization", &format!("Bearer {github_token}"))?;
    headers.set("User-Agent", USER_AGENT)?;
    headers.set("Accept", "application/vnd.github+json")?;
    headers.set("X-GitHub-Api-Version", REST_VERSION)?;
    let mut init = RequestInit::new();
    init.with_method(Method::Get).with_headers(headers);
    let request = Request::new_with_init(&format!("{}{path}", call.github_url), &init)?;
    let mut response = Fetch::Request(request)
        .send()
        .await
        .map_err(|error| Refusal::new(502, format!("GitHub couldn't be reached: {error}.")))?;
    let (status, text) = (response.status_code(), response.text().await?);

    // GitHub has nothing there, or it refused, or it answered, in which case the answer must be
    // JSON.
    if status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        return Err(Refusal::new(502, refused(status, &text)));
    }
    let parsed_answer = serde_json::from_str(&text)
        .map_err(|_| Refusal::new(502, "GitHub answered something that isn't JSON."))?;
    Ok(Some(parsed_answer))
}

/// The version of GitHub's REST API [`get`] reads its answers as.
const REST_VERSION: &str = "2022-11-28";

/// Reads the org's GitHub token and decrypts it. Refused with a 409 while an admin hasn't set
/// one.
async fn open_token(call: &Call<'_>, org: &str) -> Result<String, Refusal> {
    // The token is stored encrypted under the org's name (src/settings.rs), and decrypted only
    // for the request that needs it.
    let sealed_token = call
        .db
        .settings()
        .read_secret(&parse_org_id(org)?, Secret::GithubToken)
        .await?
        .ok_or_else(|| {
            Refusal::new(
                409,
                "The org has no GitHub token yet: an admin adds one in Settings, under GitHub.",
            )
        })?;
    cipher(call)?
        .open(&sealed_token.sealed, &place(org, Secret::GithubToken))
        .map_err(Refusal::internal)
}

/// Posts `body` to GitHub's GraphQL endpoint at `url` with `token`; its status and body as text,
/// whatever the status. A 502 when GitHub couldn't be reached at all.
async fn post(url: &str, token: &str, body: &Value) -> Result<(u16, String), Refusal> {
    // The token as a bearer, and who asks: GitHub refuses a request without a User-Agent.
    let headers = Headers::new();
    headers.set("Authorization", &format!("Bearer {token}"))?;
    headers.set("User-Agent", USER_AGENT)?;
    headers.set("Content-Type", "application/json")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_headers(headers)
        .with_body(Some(JsValue::from_str(&body.to_string())));

    // Sent to `<url>/graphql`; only not reaching GitHub at all is a refusal here, any status
    // GitHub answers is the caller's to read.
    let request = Request::new_with_init(&format!("{url}/graphql"), &init)?;
    let mut response = Fetch::Request(request)
        .send()
        .await
        .map_err(|error| Refusal::new(502, format!("GitHub couldn't be reached: {error}.")))?;
    let text = response.text().await?;
    Ok((response.status_code(), text))
}

/// What a refusal from GitHub, with `status` and `body`, says to whoever asked: GitHub's own
/// message (`{ "message": "Bad credentials" }`), and what to do about the token when it is the
/// token's fault.
///
/// | status | body                                   | says                                               |
/// | ------ | -------------------------------------- | -------------------------------------------------- |
/// | 401    | `{"message": "Bad credentials"}`       | "GitHub refused the org's token (Bad credentials): an admin sets a working one in Settings, under GitHub." |
/// | 403    | `{"message": "API rate limit exceeded…"}` | "GitHub refused (403): API rate limit exceeded…" |
/// | 502    | `<html>…`                              | "GitHub refused (502)."                            |
fn refused(status: u16, body: &str) -> String {
    #[derive(Deserialize)]
    struct Said {
        message: String,
    }

    // GitHub's message, without its last full stop ("Bad credentials."), or none when the body
    // isn't GitHub's JSON or says nothing.
    let message = serde_json::from_str::<Said>(body)
        .ok()
        .map(|said| said.message.trim().trim_end_matches('.').to_string())
        .filter(|message| !message.is_empty());

    // A 401 is the token's fault, so it says what to do about it; any other says GitHub's reason.
    match (status, message) {
        (401, message) => format!(
            "GitHub refused the org's token ({}): an admin sets a working one in Settings, under \
             GitHub.",
            message.as_deref().unwrap_or("401")
        ),
        (status, Some(message)) => format!("GitHub refused ({status}): {message}."),
        (status, None) => format!("GitHub refused ({status})."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_github_refused_and_what_to_do_about_a_token() {
        assert_eq!(
            refused(
                401,
                r#"{"message": "Bad credentials", "documentation_url": "…"}"#
            ),
            "GitHub refused the org's token (Bad credentials): an admin sets a working one in \
             Settings, under GitHub."
        );
        assert_eq!(
            refused(403, r#"{"message": "API rate limit exceeded for user."}"#),
            "GitHub refused (403): API rate limit exceeded for user."
        );
        assert_eq!(
            refused(502, "<html>Bad gateway</html>"),
            "GitHub refused (502)."
        );
        assert_eq!(refused(500, r#"{"message": " "}"#), "GitHub refused (500).");
    }

    #[test]
    fn reads_a_question_with_or_without_its_variables() {
        let read = |body: Value| serde_json::from_value::<Question>(body);

        let bare = read(json!({ "query": "{ viewer { login } }" })).unwrap();
        assert_eq!(bare.variables, None);
        let full = read(json!({
            "query": "query Q($n: Int) { a(first: $n) }",
            "variables": { "n": 3 },
            "operationName": "Q",
        }))
        .unwrap();
        assert_eq!(full.variables.unwrap()["n"], 3);
        assert_eq!(full.operation_name.as_deref(), Some("Q"));
        assert!(read(json!({ "query": "{ a }", "token": "x" })).is_err());
    }
}
