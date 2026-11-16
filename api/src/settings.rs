//! Settings (routes.rs), split as docs/cloud.md says: the org's, which any member reads and its
//! admins change; the org's secrets, which its admins set and only ever show as hints; and each
//! member's own in the org. Every route enters the org first (orgs.rs, `enter`): a 404 for anyone
//! outside it. The rules are packages/core's (`settings`), the same as the desktop's.
//!
//! ```text
//! GET /v1/orgs/<org>/settings                  { "runBudgetCents": 100, …, "secrets": { "apifyToken": "apify_api_4b…NoP6", … } }
//! PUT /v1/orgs/<org>/settings                  { "collectComments": true }              (admins)
//! PUT /v1/orgs/<org>/settings                  { "defaultOwnerId": "<user>" }  new leads go to them (admins)
//! PUT /v1/orgs/<org>/settings                  { "mockPublora": true }  develop with a pretend Publora (admins, a local API only)
//! PUT /v1/orgs/<org>/secrets/apify-token       { "value": "apify_api_…" }               (admins)
//! GET /v1/orgs/<org>/secrets/apify-token       the whole token, for a desktop to run a collection
//! PUT /v1/orgs/<org>/secrets/github-token      { "value": "github_pat_…" }              (admins)
//! GET /v1/orgs/<org>/me/settings                with their pace: { …, "pace": { "pausedUntil": null, … } }
//! PUT /v1/orgs/<org>/me/settings               { "dailyLimit": 3, "timeZone": "Africa/Cairo" }
//! PUT /v1/orgs/<org>/me/settings               { "folders": ["/Users/jane/Notes"] }  all their folders at once
//! ```
//!
//! A change names only what it changes; a nullable setting given as `null` is cleared
//! (`"dailyLimit": null` lifts the limit), and one left out stays as it was.
//!
//! The secrets are sealed under the API's key (src/cipher.rs). The Apify token leaves the API
//! whole only to a member's desktop, whose native side runs the collection with it and never
//! shows it; the Publora key and the GitHub token never leave it, as the publisher runs here, and
//! the agent's questions of GitHub go through it (src/github.rs).

use chrono_tz::Tz;
use futures_util::future::{try_join, try_join4};
use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::channels::Owner;
use xsocial_core::github::check_github_token;
use xsocial_core::limits::PaceNow;
use xsocial_core::settings::{
    Effort, ImportanceLevels, Model, check_apify_token, check_daily_limit, check_folders,
    check_posts_per_lead, check_run_budget, hint,
};
use xsocial_core::strategy::check::check_member_strategy;
use xsocial_core::strategy::member::MemberStrategy;

use crate::Call;
use crate::cipher::Cipher;
use crate::http::{self, Change, Refusal, change, sentence};
use crate::keys;
use crate::models::members::Role;
use crate::models::settings::{MemberSettings, OrgSettings, Secret};
use crate::models::strategies::Whose;
use crate::orgs::{self, Entered};
use crate::strategy;

/// The longest description of a level of importance, in characters.
const MAX_IMPORTANCE: usize = 1_000;

/// The longest secret, in characters: far more than an Apify token or a Publora key.
const MAX_SECRET: usize = 500;

/// `PUT /v1/orgs/<org>/settings`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct OrgChange {
    #[serde(default)]
    run_budget_cents: Option<u32>,
    #[serde(default)]
    posts_per_lead: Option<u32>,
    #[serde(default)]
    collect_comments: Option<bool>,
    /// Turns the automatic runs on, as of now, or off.
    #[serde(default)]
    auto_run: Option<bool>,
    /// All three levels at once, each trimmed; an empty or missing one clears that level's.
    #[serde(default)]
    importance: Option<ImportanceLevels>,
    /// The member the org's new leads go to; `null` for whoever adds them.
    #[serde(default, deserialize_with = "change")]
    default_owner_id: Change<String>,
    /// Whether the API answers for Publora itself, for developing (src/mock.rs).
    #[serde(default)]
    mock_publora: Option<bool>,
}

/// `PUT /v1/orgs/<org>/me/settings`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct MemberChange {
    /// Trimmed; blank or `null` clears them.
    #[serde(default, deserialize_with = "change")]
    instructions: Change<String>,
    #[serde(default)]
    model: Option<Model>,
    #[serde(default)]
    effort: Option<Effort>,
    /// 1 to 50; `null` for no limit.
    #[serde(default, deserialize_with = "change")]
    daily_limit: Change<u32>,
    #[serde(default)]
    auto_react: Option<bool>,
    #[serde(default)]
    auto_repost: Option<bool>,
    #[serde(default)]
    scheduling: Option<bool>,
    #[serde(default)]
    advanced: Option<bool>,
    /// Which of the org's Publora connections is theirs; `null` forgets it.
    #[serde(default, deserialize_with = "change")]
    publora_platform: Change<String>,
    /// The time zone they are in, by its IANA name: "Africa/Cairo".
    #[serde(default)]
    time_zone: Option<String>,
    /// All their folders at once, replacing those kept: `["/Users/jane/Notes"]`; `[]` for none.
    #[serde(default)]
    folders: Option<Vec<String>>,
}

/// `PUT /v1/orgs/<org>/secrets/<name>`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SecretValue {
    value: String,
}

/// The org's settings, with its secrets' hints.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrgView {
    #[serde(flatten)]
    settings: OrgSettings,
    secrets: Hints,
}

/// Each secret's hint; `None` for one not set.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Hints {
    apify_token: Option<String>,
    publora_key: Option<String>,
    github_token: Option<String>,
}

#[derive(Serialize)]
struct Hint {
    hint: String,
}

/// A member's settings as their routes answer them: their instructions, kept in their strategy
/// (src/strategy.rs), beside the rest, and their pace as it stands, learned from LinkedIn's
/// limits (`xsocial_core::limits::PaceNow`; not a setting: the publisher keeps it). In JSON:
/// `{ "instructions": "Write as me.", "model": "claude-sonnet-5-5", …, "pace": { "pausedUntil":
/// null, "minGapMinutes": 10, … } }`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemberView {
    instructions: Option<String>,
    #[serde(flatten)]
    settings: MemberSettings,
    pace: PaceNow,
}

#[derive(Serialize)]
struct Token {
    token: String,
}

/// `GET /v1/orgs/<org>/settings`: the org's settings, with its secrets' hints.
pub async fn org(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    org_view(call, org).await
}

/// `PUT /v1/orgs/<org>/settings`: changes the org's settings, for its admins. A 400 for a run
/// budget out of $0.10 to $50.00, posts per lead out of 1 to 30, a level of importance over 1,000
/// characters, or a default owner who is no member of the org.
pub async fn set_org(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    let change: OrgChange = http::body(request).await?;
    let mut settings = call.db.settings().org(org).await?;
    if let Some(cents) = change.run_budget_cents {
        if let Some(problem) = check_run_budget(cents) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        settings.run_budget_cents = cents;
    }
    if let Some(posts) = change.posts_per_lead {
        if let Some(problem) = check_posts_per_lead(posts) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        settings.posts_per_lead = posts;
    }
    if let Some(collect) = change.collect_comments {
        settings.collect_comments = collect;
    }
    settings.auto_run_since = match (change.auto_run, settings.auto_run_since) {
        (Some(false), _) => None,
        // Turned on as of now, so a slot that passed while they were off is not run; already
        // on, they stay on since when they were.
        (Some(true), None) => Some(call.now),
        (_, since) => since,
    };
    if let Some(levels) = change.importance {
        let levels = levels.trimmed();
        let long = [&levels.high, &levels.medium, &levels.low]
            .into_iter()
            .flatten()
            .any(|text| text.chars().count() > MAX_IMPORTANCE);
        if long {
            return Err(Refusal::bad_request(format!(
                "Describe a level in at most {MAX_IMPORTANCE} characters."
            )));
        }
        settings.importance = levels;
    }
    if let Some(owner) = change.default_owner_id {
        if let Some(owner) = &owner
            && call.db.members().role(org, owner).await?.is_none()
        {
            return Err(Refusal::bad_request(
                "New leads can only go to a member of this org.",
            ));
        }
        settings.default_owner_id = owner;
    }
    let switched = match change.mock_publora {
        Some(mock) => {
            if let Some(problem) = mock_problem(mock, call.mocks_allowed) {
                return Err(Refusal::bad_request(problem));
            }
            let switched = mock != settings.mock_publora;
            settings.mock_publora = mock;
            switched
        }
        None => false,
    };
    let store = call.db.settings();
    let mut statements = vec![store.set_org_statement(org, &settings, call.now)?];
    // Each member's chosen LinkedIn account was the other Publora's, as with a new key.
    if switched {
        statements.push(store.forget_platforms(org)?);
    }
    call.db.batch(statements).await?;
    org_view(call, org).await
}

/// Why the org can't turn the mocked Publora `on` (src/mock.rs), on an API that `allowed` it or
/// not (a local one, `mock::allowed_at`), or `None` when it can. Turning it off is always
/// allowed.
///
/// | on    | allowed (a local API) | result                     |
/// | ----- | --------------------- | -------------------------- |
/// | true  | true                  | `None`                     |
/// | true  | false (deployed)      | "A mocked Publora is …"    |
/// | false | any                   | `None`                     |
fn mock_problem(on: bool, allowed: bool) -> Option<&'static str> {
    (on && !allowed).then_some(
        "A mocked Publora is for developing only: the dev app turns it on, on the API \
         `pnpm api dev` serves.",
    )
}

/// `PUT /v1/orgs/<org>/secrets/<name>`: sets one of the org's secrets, `apify-token` or
/// `github-token`, for its admins, sealed; answers its hint. Trimmed; a 400 for an empty one (it
/// is cleared with DELETE), one over 500 characters, or a token that is plainly something else
/// (a link). `publora-key`, as desktops from before keys still send it, is the org's publishing
/// key (keys.rs, `save_publishing_key`): its value replaced, or the org's first key brought.
pub async fn set_secret(
    org: &str,
    name: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    // `None` for the Publora key, which is no secret of these any more; a 404 for no secret.
    let named_secret = match name {
        PUBLORA_KEY => None,
        name => Some(secret(name)?),
    };
    let secret_value: SecretValue = http::body(request).await?;
    let trimmed_value = secret_value.value.trim();
    if trimmed_value.is_empty() {
        return Err(Refusal::bad_request(
            "Give the secret, or clear it with DELETE.",
        ));
    }
    if trimmed_value.chars().count() > MAX_SECRET {
        return Err(Refusal::bad_request(format!(
            "A secret is at most {MAX_SECRET} characters."
        )));
    }
    let Some(secret) = named_secret else {
        let origin = request.url()?.origin().ascii_serialization();
        let shown_hint =
            keys::save_publishing_key(call, org, trimmed_value, &entered.user, &origin).await?;
        return Ok(http::json(200, &Hint { hint: shown_hint })?);
    };
    // A token plainly something else (a link, words) is refused for what it is; GitHub's own
    // shape check is lax, as its tokens changed shape over the years (core's `github`).
    let token_problem = match secret {
        Secret::ApifyToken => check_apify_token(trimmed_value),
        Secret::GithubToken => check_github_token(trimmed_value),
    };
    if let Some(token_problem) = token_problem {
        return Err(Refusal::bad_request(sentence(token_problem)));
    }
    let sealed_value = cipher(call)?
        .seal(trimmed_value, &place(org, secret))
        .map_err(Refusal::internal)?;
    let shown_hint = hint(trimmed_value);
    call.db
        .settings()
        .set_secret(
            org,
            secret,
            &sealed_value,
            &shown_hint,
            &entered.user,
            call.now,
        )?
        .run()
        .await?;
    Ok(http::json(200, &Hint { hint: shown_hint })?)
}

/// `DELETE /v1/orgs/<org>/secrets/<name>`: clears one of the org's secrets, for its admins.
/// `publora-key`, as desktops from before keys still send it, removes the org's publishing key
/// (keys.rs, `delete_publishing_key`), its webhook and the members' Publora connections with it.
pub async fn clear_secret(
    org: &str,
    name: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    if name == PUBLORA_KEY {
        keys::delete_publishing_key(call, org).await?;
        return Ok(http::done()?);
    }
    let secret = secret(name)?;
    call.db.settings().clear_secret(org, secret)?.run().await?;
    Ok(http::done()?)
}

/// `GET /v1/orgs/<org>/secrets/apify-token`: the org's whole Apify token, for a member's desktop
/// to run a collection with, on its native side. A 404 until an admin sets it; a 403 for the
/// Publora key and the GitHub token, which never leave the API: it publishes, and reads GitHub
/// (src/github.rs), itself.
pub async fn reveal(
    org: &str,
    name: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    if name == PUBLORA_KEY {
        return Err(Refusal::new(403, "The Publora key never leaves the API."));
    }
    let secret = secret(name)?;
    match secret {
        Secret::ApifyToken => {}
        Secret::GithubToken => {
            return Err(Refusal::new(403, "The GitHub token never leaves the API."));
        }
    }
    let sealed_secret = call
        .db
        .settings()
        .secret(org, secret)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let token = cipher(call)?
        .open(&sealed_secret.sealed, &place(org, secret))
        .map_err(Refusal::internal)?;
    Ok(http::json(200, &Token { token })?)
}

/// `GET /v1/orgs/<org>/me/settings`: the user's settings in the org, with the instructions of
/// their strategy.
pub async fn member(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    // Their settings and their strategy (for its instructions), read at once; then the pace of
    // the account their settings name as their identity.
    let (settings, own) = try_join(
        async { Ok::<_, Refusal>(call.db.settings().member(org, &entered.user).await?) },
        async {
            let current = strategy::current(call, org, Whose::Member(&entered.user)).await?;
            Ok::<MemberStrategy, Refusal>(current.strategy)
        },
    )
    .await?;
    let pace = call
        .db
        .paces()
        .get_or_base(org, settings.publora_platform.as_deref())
        .await?;
    let view = MemberView {
        instructions: own.instructions,
        settings,
        pace: pace.standing(call.now),
    };
    Ok(http::json(200, &view)?)
}

/// `PUT /v1/orgs/<org>/me/settings`: changes the user's settings in the org; their instructions
/// are saved as their strategy's next version, the rest of it as it was. A 400 for a daily limit
/// out of 1 to 50, instructions over 10,000 characters, a time zone the IANA database does not
/// name, or folders `check_folders` refuses.
pub async fn set_member(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let change: MemberChange = http::body(request).await?;
    let mut settings = call.db.settings().member(org, &entered.user).await?;
    let whose = Whose::Member(&entered.user);
    let mut own: MemberStrategy = strategy::current(call, org, whose).await?.strategy;
    let mut statements = Vec::new();

    // The instructions, into the strategy: trimmed, blank or `null` clearing them, checked as
    // the strategy's are ("the instructions' text is at most 10,000 characters").
    if let Some(instructions) = change.instructions {
        own.instructions = filled(instructions);
        if let Some(problem) = check_member_strategy(&own) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        statements.extend(strategy::next_version(call, org, whose, &own, &entered.user).await?);
    }
    if let Some(model) = change.model {
        settings.model = model;
    }
    if let Some(effort) = change.effort {
        settings.effort = effort;
    }
    if let Some(limit) = change.daily_limit {
        if let Some(problem) = limit.and_then(check_daily_limit) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        settings.daily_limit = limit;
    }
    if let Some(on) = change.auto_react {
        settings.auto_react = on;
    }
    if let Some(on) = change.auto_repost {
        settings.auto_repost = on;
    }
    if let Some(on) = change.scheduling {
        settings.scheduling = on;
    }
    if let Some(on) = change.advanced {
        settings.advanced = on;
    }
    // Their identity (docs/publora.md, §4): an account of the org's that is free or theirs,
    // which choosing makes theirs; one the org or another member owns is refused.
    if let Some(platform) = change.publora_platform {
        let chosen_identity = filled(platform);
        if let Some(identity) = &chosen_identity {
            claim_identity(call, org, &entered.user, identity).await?;
        }
        settings.publora_platform = chosen_identity;
    }
    if let Some(name) = change.time_zone {
        // Stored as the database names it: " africa/cairo " is not a name, "Africa/Cairo" is.
        let Ok(zone) = name.parse::<Tz>() else {
            return Err(Refusal::bad_request(format!(
                "No time zone is named {name:?}: give its IANA name, such as \"Africa/Cairo\"."
            )));
        };
        settings.time_zone = zone.name().to_string();
    }

    // Their folders, all at once, as `check_folders` lets in: full paths, each once, at most 20
    // ("C:\Users\jane\Bio" is; "Notes" and "\\?\C:\Users\jane\Bio" are not).
    if let Some(folders) = change.folders {
        if let Some(problem) = check_folders(&folders) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        settings.folders = folders;
    }

    // The settings and the strategy's new version, if any, land together or not at all.
    statements.push(call.db.settings().set_member_statement(
        org,
        &entered.user,
        &settings,
        call.now,
    )?);
    call.db.batch(statements).await?;
    // The pace of their identity as saved: a newly chosen account brings its own.
    let pace = call
        .db
        .paces()
        .get_or_base(org, settings.publora_platform.as_deref())
        .await?;
    let view = MemberView {
        instructions: own.instructions,
        settings,
        pace: pace.standing(call.now),
    };
    Ok(http::json(200, &view)?)
}

// --- What the actions share -----------------------------------------------------------------

/// The org's settings with its secrets' hints, as a route answers them: `"secrets": {
/// "apifyToken": "apify_api_4b…NoP6", "publoraKey": null, "githubToken": "github_pat_1…x9Zq" }`.
async fn org_view(call: &Call<'_>, org: &str) -> Result<Response, Refusal> {
    // The settings and each secret's hint, read at once: one round trip's wait, not four. The
    // Publora key's is the publishing key's (keys.rs), as desktops from before keys read it.
    let (org_settings, apify_token, publora_key, github_token) = try_join4(
        call.db.settings().org(org),
        secret_hint(call, org, Secret::ApifyToken),
        async {
            let publishing_key = call.db.keys().find_publishing(org).await?;
            Ok::<_, worker::Error>(publishing_key.map(|publishing_key| publishing_key.key.hint))
        },
        secret_hint(call, org, Secret::GithubToken),
    )
    .await?;
    let org_view = OrgView {
        settings: org_settings,
        secrets: Hints {
            apify_token,
            publora_key,
            github_token,
        },
    };
    Ok(http::json(200, &org_view)?)
}

/// The hint of `org`'s secret `secret`, "apify_api_4b…NoP6"; `None` while it isn't set.
async fn secret_hint(call: &Call<'_>, org: &str, secret: Secret) -> worker::Result<Option<String>> {
    let sealed = call.db.settings().secret(org, secret).await?;
    Ok(sealed.map(|sealed| sealed.hint))
}

/// Nothing, for one of the org's admins; a 403 for a member. Strategies' too (src/strategy.rs).
pub fn admin(entered: &Entered) -> Result<(), Refusal> {
    if entered.role != Role::Admin {
        return Err(Refusal::new(403, "Only an org's admins can do this."));
    }
    Ok(())
}

/// The name the org's Publora key had among its secrets (`/secrets/publora-key`), which desktops
/// from before keys still use: the publishing key's now (keys.rs).
pub const PUBLORA_KEY: &str = "publora-key";

/// The secret a path names, or a 404: `apify-token` → `Secret::ApifyToken`.
fn secret(name: &str) -> Result<Secret, Refusal> {
    serde_json::from_value(serde_json::Value::String(name.to_string()))
        .map_err(|_| Refusal::not_found())
}

/// Where a secret belongs, which it is sealed bound to: "<org>:apify-token". The publisher opens
/// the Publora key with it (src/publisher.rs).
pub fn place(org: &str, secret: Secret) -> String {
    format!("{org}:{}", secret.as_str())
}

/// The cipher under the API's key, or a 500 when it isn't set.
pub fn cipher(call: &Call<'_>) -> Result<Cipher, Refusal> {
    Cipher::new(call.secrets_key.as_deref()).map_err(Refusal::internal)
}

/// Makes the account `identity` ("linkedin-jane") `user`'s own in `org` as they choose it as the
/// account they engage as: a 409 when it is the org's or another member's ([`identity_problem`]).
async fn claim_identity(
    call: &Call<'_>,
    org: &str,
    user: &str,
    identity: &str,
) -> Result<(), Refusal> {
    let owners = call.db.owners();
    let channel_owners = owners.list(org).await?;
    let current_owner = channel_owners
        .iter()
        .find(|(channel, _)| channel == identity)
        .map(|(_, owner)| owner);
    if let Some(problem) = identity_problem(current_owner, user) {
        return Err(Refusal::new(409, problem));
    }
    let user_owner = Owner::Member {
        member_id: user.to_string(),
    };
    owners
        .set(org, identity, &user_owner, user, call.now)
        .await?;
    Ok(())
}

/// Why `user` can't choose an account owned by `current_owner` as their identity, or `None`
/// when they can: one nobody has, or theirs already.
///
/// | current owner    | problem                         |
/// | ---------------- | ------------------------------- |
/// | nobody           | none                            |
/// | the user         | none                            |
/// | the org          | "This account is the org's…"    |
/// | another member   | "This account is another…"      |
fn identity_problem(current_owner: Option<&Owner>, user: &str) -> Option<&'static str> {
    match current_owner {
        None => None,
        Some(Owner::Member { member_id }) if member_id == user => None,
        Some(Owner::Org) => Some("This account is the org's: choose your own LinkedIn profile."),
        Some(Owner::Member { .. }) => Some("This account is another member's."),
    }
}

/// Words as kept: trimmed, and none when blank.
fn filled(words: Option<String>) -> Option<String> {
    words
        .map(|words| words.trim().to_string())
        .filter(|words| !words.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_change_absent_null_or_set() {
        let read = |json: serde_json::Value| -> Change<u32> {
            serde_json::from_value::<MemberChange>(json)
                .unwrap()
                .daily_limit
        };

        assert_eq!(read(serde_json::json!({})), None);
        assert_eq!(read(serde_json::json!({ "dailyLimit": null })), Some(None));
        assert_eq!(read(serde_json::json!({ "dailyLimit": 3 })), Some(Some(3)));
    }

    #[test]
    fn mocks_publora_only_on_an_api_that_allows_it() {
        assert_eq!(mock_problem(true, true), None);
        assert!(mock_problem(true, false).is_some_and(|problem| problem.contains("developing")));
        assert_eq!(mock_problem(false, false), None, "always back to Publora");
        assert_eq!(mock_problem(false, true), None);
    }

    // `identity_problem`'s table, row by row.
    #[test]
    fn lets_a_member_choose_a_free_account_or_their_own() {
        let member = |id: &str| Owner::Member {
            member_id: id.to_string(),
        };
        assert_eq!(identity_problem(None, "u1"), None);
        assert_eq!(identity_problem(Some(&member("u1")), "u1"), None);
        assert!(identity_problem(Some(&Owner::Org), "u1").is_some());
        assert!(identity_problem(Some(&member("u2")), "u1").is_some());
    }

    #[test]
    fn names_only_the_two_secrets() {
        assert_eq!(secret("apify-token").unwrap(), Secret::ApifyToken);
        assert_eq!(
            secret(PUBLORA_KEY).unwrap_err().status,
            404,
            "the publishing key's"
        );
        assert_eq!(secret("github-token").unwrap(), Secret::GithubToken);
        assert_eq!(secret("apify_token").unwrap_err().status, 404);
    }
}
