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
//! PUT /v1/orgs/<org>/settings                  { "stageRule": { "warm": { "windowDays": 30, … }, … } }  the stage settings (admins)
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
use xsocial_core::ids::OrgId;
use xsocial_core::limits::PaceNow;
use xsocial_core::settings::{
    Effort, ImportanceLevels, Model, check_apify_token, check_daily_limit, check_folders,
    check_posts_per_lead, check_run_budget, hint,
};
use xsocial_core::stages::rule::{StageRule, check_stage_rule};
use xsocial_core::strategy::check::check_member_strategy;
use xsocial_core::strategy::member::MemberStrategy;
use xsocial_core::visits::LinkedinPlan;

use crate::Call;
use crate::cipher::Cipher;
use crate::http::{self, Change, Refusal, change, sentence};
use crate::ids::{build_membership, parse_org_id};
use crate::keys;
use crate::models::members::Role;
use crate::models::settings::{MemberSettings, OrgSettings, Secret, SecretToSave};
use crate::models::stages::relationship::LeadSelection;
use crate::models::strategies::Whose;
use crate::orgs::{self, Entered};
use crate::stages::refresh::{LeadsToRefresh, refresh_stages};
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
    /// The stage settings, all six at once (core's `StageRule`), checked by
    /// `check_stage_rule`; saving them refreshes every lead's stage.
    #[serde(default)]
    stage_rule: Option<StageRule>,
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
    /// Their LinkedIn plan, `free`, `premium` or `sales-navigator`; `null` forgets it, which
    /// weighs their visits against `free`'s limits.
    #[serde(default, deserialize_with = "change")]
    linkedin_plan: Change<LinkedinPlan>,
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

/// `GET /v1/orgs/<org>/settings`: answers the org's settings, with its secrets' hints.
pub async fn org(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    answer_org_settings(call, org).await
}

/// `PUT /v1/orgs/<org>/settings`: changes the org's settings. Only its admins may.
///
/// Each setting left out of the change keeps its value. It is refused with a 400 for:
///
/// - a run budget outside $0.10 to $50.00;
/// - posts per lead outside 1 to 30;
/// - a level of importance described in more than 1,000 characters;
/// - a default owner who isn't a member of the org;
/// - a stage setting outside its limits: 1 to 365 days, 1 to 20 signals or comments.
///
/// New stage settings refresh every lead's stage before it answers.
pub async fn set_org(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    let change: OrgChange = http::body(request).await?;
    let org_id = parse_org_id(org)?;
    let mut org_settings = call.db.settings().read_org(&org_id).await?;
    if let Some(cents) = change.run_budget_cents {
        if let Some(problem) = check_run_budget(cents) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        org_settings.run_budget_cents = cents;
    }
    if let Some(posts) = change.posts_per_lead {
        if let Some(problem) = check_posts_per_lead(posts) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        org_settings.posts_per_lead = posts;
    }
    if let Some(collect_comments) = change.collect_comments {
        org_settings.collect_comments = collect_comments;
    }
    org_settings.auto_run_since = match (change.auto_run, org_settings.auto_run_since) {
        (Some(false), _) => None,
        // Turned on now: they count as on from now, so a run time that passed while they were
        // off doesn't run late. Already on: they keep the moment they were turned on.
        (Some(true), None) => Some(call.now),
        (_, on_since) => on_since,
    };
    if let Some(levels) = change.importance {
        let trimmed_levels = levels.trimmed();
        let has_long_level = [
            &trimmed_levels.high,
            &trimmed_levels.medium,
            &trimmed_levels.low,
        ]
        .into_iter()
        .flatten()
        .any(|text| text.chars().count() > MAX_IMPORTANCE);
        if has_long_level {
            return Err(Refusal::bad_request(format!(
                "Describe a level in at most {MAX_IMPORTANCE} characters."
            )));
        }
        org_settings.importance = trimmed_levels;
    }
    if let Some(chosen_owner) = change.default_owner_id {
        if let Some(owner_id) = &chosen_owner
            && call.db.members().role(org, owner_id).await?.is_none()
        {
            return Err(Refusal::bad_request(
                "New leads can only go to a member of this org.",
            ));
        }
        org_settings.default_owner_id = chosen_owner;
    }
    let is_mock_switched = match change.mock_publora {
        Some(mock_on) => {
            if let Some(problem) = mock_problem(mock_on, call.mocks_allowed) {
                return Err(Refusal::bad_request(problem));
            }
            let is_switching = mock_on != org_settings.mock_publora;
            org_settings.mock_publora = mock_on;
            is_switching
        }
        None => false,
    };
    let is_stage_rule_changed = change_stage_rule(change.stage_rule, &mut org_settings)?;
    let settings_table = call.db.settings();
    let mut save_statements =
        vec![settings_table.prepare_set_org(&org_id, &org_settings, call.now)?];
    // Switching between the real and the pretend Publora means each member's chosen LinkedIn
    // account belonged to the other one, so their choices are forgotten, as with a new key.
    if is_mock_switched {
        save_statements.push(settings_table.prepare_forget_platforms(&org_id)?);
    }
    call.db.batch(save_statements).await?;
    // New stage settings decide every lead's stage anew.
    if is_stage_rule_changed {
        let every_lead = LeadsToRefresh {
            org: &org_id,
            selection: LeadSelection::All,
        };
        refresh_stages(call.db, &every_lead, call.now).await?;
    }
    answer_org_settings(call, org).await
}

/// Changes `org_settings`' stage settings to `stage_rule`, when given, and answers whether they
/// changed; a 400 when one of its numbers is out of its limits (core's `check_stage_rule`).
fn change_stage_rule(
    stage_rule: Option<StageRule>,
    org_settings: &mut OrgSettings,
) -> Result<bool, Refusal> {
    let Some(stage_rule) = stage_rule else {
        return Ok(false);
    };
    if let Some(problem) = check_stage_rule(&stage_rule) {
        return Err(Refusal::bad_request(sentence(&problem)));
    }
    let is_changed = stage_rule != org_settings.stage_rule;
    org_settings.stage_rule = stage_rule;
    Ok(is_changed)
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

/// `PUT /v1/orgs/<org>/secrets/<name>`: saves one of the org's secrets, encrypted, and answers
/// its hint. Only its admins may.
///
/// The secrets are `apify-token` and `github-token`. The value is trimmed first. It is refused
/// with a 400 when it is empty (a secret is cleared with DELETE instead), longer than 500
/// characters, or plainly something other than a token, such as a link.
///
/// Desktops from before Publora keys had their own table still send `publora-key`. That saves
/// the org's publishing key instead (keys.rs, `save_publishing_key`): its value is replaced, or
/// it becomes the org's first key.
pub async fn set_secret(
    org: &str,
    name: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    admin(&entered)?;
    // `None` for the Publora key, which isn't one of these secrets any more. A name that is no
    // secret at all is refused with a 404.
    let named_secret = match name {
        PUBLORA_KEY => None,
        secret_name => Some(parse_secret(secret_name)?),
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
    // A value that is plainly not a token (a link, a few words) is refused, saying what it
    // looks like. The check for GitHub's tokens is loose, because their shape has changed over
    // the years (core's `github`).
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
    let membership = build_membership(org, &entered.user)?;
    let secret_to_save = SecretToSave {
        secret,
        sealed: &sealed_value,
        hint: &shown_hint,
        admin: &membership.member,
    };
    call.db
        .settings()
        .prepare_set_secret(&membership.org, &secret_to_save, call.now)?
        .run()
        .await?;
    Ok(http::json(200, &Hint { hint: shown_hint })?)
}

/// `DELETE /v1/orgs/<org>/secrets/<name>`: deletes one of the org's secrets. Only its admins
/// may.
///
/// Desktops from before Publora keys had their own table still send `publora-key`. That deletes
/// the org's publishing key instead (keys.rs, `delete_publishing_key`), and with it its webhook
/// and the members' chosen Publora connections.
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
    let secret = parse_secret(name)?;
    call.db
        .settings()
        .prepare_clear_secret(&parse_org_id(org)?, secret)?
        .run()
        .await?;
    Ok(http::done()?)
}

/// `GET /v1/orgs/<org>/secrets/apify-token`: answers the org's whole Apify token, decrypted, so
/// a member's desktop can run a collection with it on its native side.
///
/// - Until an admin sets the token, it is refused with a 404.
/// - The Publora key and the GitHub token are refused with a 403: they never leave the API,
///   which publishes and reads GitHub (src/github.rs) itself.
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
    let secret = parse_secret(name)?;
    match secret {
        Secret::ApifyToken => {}
        Secret::GithubToken => {
            return Err(Refusal::new(403, "The GitHub token never leaves the API."));
        }
    }
    let sealed_secret = call
        .db
        .settings()
        .read_secret(&parse_org_id(org)?, secret)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let apify_token = cipher(call)?
        .open(&sealed_secret.sealed, &place(org, secret))
        .map_err(Refusal::internal)?;
    Ok(http::json(200, &Token { token: apify_token })?)
}

/// `GET /v1/orgs/<org>/me/settings`: answers the user's settings in the org, with their
/// strategy's instructions and their account's pace.
pub async fn member(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    // Their settings and their strategy (for its instructions) are read at the same time. Then
    // the pace of the LinkedIn account their settings name as theirs.
    let membership = build_membership(org, &entered.user)?;
    let (member_settings, own_strategy) = try_join(
        async { Ok::<_, Refusal>(call.db.settings().read_member(&membership).await?) },
        async {
            let current = strategy::current(call, org, Whose::Member(&entered.user)).await?;
            Ok::<MemberStrategy, Refusal>(current.strategy)
        },
    )
    .await?;
    let account_pace = call
        .db
        .paces()
        .get_or_base(org, member_settings.publora_platform.as_deref())
        .await?;
    let member_view = MemberView {
        instructions: own_strategy.instructions,
        settings: member_settings,
        pace: account_pace.standing(call.now),
    };
    Ok(http::json(200, &member_view)?)
}

/// `PUT /v1/orgs/<org>/me/settings`: changes the user's settings in the org.
///
/// Each setting left out of the change keeps its value. Their instructions are saved as the
/// next version of their strategy, with the rest of the strategy as it was. It is refused with a
/// 400 for:
///
/// - a daily limit outside 1 to 50;
/// - instructions longer than 10,000 characters;
/// - a time zone the IANA database doesn't name;
/// - folders `check_folders` refuses.
pub async fn set_member(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let change: MemberChange = http::body(request).await?;
    let membership = build_membership(org, &entered.user)?;
    let mut member_settings = call.db.settings().read_member(&membership).await?;
    let whose = Whose::Member(&entered.user);
    let mut own_strategy: MemberStrategy = strategy::current(call, org, whose).await?.strategy;
    let mut save_statements = Vec::new();

    // The instructions go into the strategy: trimmed, with a blank or `null` clearing them, and
    // checked as the strategy's are ("the instructions' text is at most 10,000 characters").
    if let Some(instructions) = change.instructions {
        own_strategy.instructions = filled(instructions);
        if let Some(problem) = check_member_strategy(&own_strategy) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        save_statements
            .extend(strategy::next_version(call, org, whose, &own_strategy, &entered.user).await?);
    }
    if let Some(model) = change.model {
        member_settings.model = model;
    }
    if let Some(effort) = change.effort {
        member_settings.effort = effort;
    }
    if let Some(daily_limit) = change.daily_limit {
        if let Some(problem) = daily_limit.and_then(check_daily_limit) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        member_settings.daily_limit = daily_limit;
    }
    if let Some(auto_react) = change.auto_react {
        member_settings.auto_react = auto_react;
    }
    if let Some(auto_repost) = change.auto_repost {
        member_settings.auto_repost = auto_repost;
    }
    if let Some(scheduling) = change.scheduling {
        member_settings.scheduling = scheduling;
    }
    if let Some(advanced) = change.advanced {
        member_settings.advanced = advanced;
    }
    // Their identity (docs/publora.md, §4): they may choose one of the org's accounts that is
    // free or already theirs, and choosing it makes it theirs. An account the org or another
    // member owns is refused.
    if let Some(platform) = change.publora_platform {
        let chosen_identity = filled(platform);
        if let Some(identity) = &chosen_identity {
            claim_identity(call, org, &entered.user, identity).await?;
        }
        member_settings.publora_platform = chosen_identity;
    }
    if let Some(zone_name) = change.time_zone {
        // Saved exactly as the time zone database names it: " africa/cairo " isn't a name,
        // "Africa/Cairo" is.
        let Ok(zone) = zone_name.parse::<Tz>() else {
            return Err(Refusal::bad_request(format!(
                "No time zone is named {zone_name:?}: give its IANA name, such as \"Africa/Cairo\"."
            )));
        };
        member_settings.time_zone = zone.name().to_string();
    }

    // Their folders, replaced all at once, as `check_folders` allows: full paths, each once, at
    // most 20. "C:\Users\jane\Bio" is allowed; "Notes" and "\\?\C:\Users\jane\Bio" are not.
    if let Some(folders) = change.folders {
        if let Some(problem) = check_folders(&folders) {
            return Err(Refusal::bad_request(sentence(&problem)));
        }
        member_settings.folders = folders;
    }
    if let Some(linkedin_plan) = change.linkedin_plan {
        member_settings.linkedin_plan = linkedin_plan;
    }

    // The settings and the strategy's new version, if there is one, are saved together: both,
    // or neither.
    save_statements.push(call.db.settings().prepare_set_member(
        &membership,
        &member_settings,
        call.now,
    )?);
    call.db.batch(save_statements).await?;
    // The pace of the account they now have as their identity: a newly chosen account brings
    // its own pace.
    let account_pace = call
        .db
        .paces()
        .get_or_base(org, member_settings.publora_platform.as_deref())
        .await?;
    let member_view = MemberView {
        instructions: own_strategy.instructions,
        settings: member_settings,
        pace: account_pace.standing(call.now),
    };
    Ok(http::json(200, &member_view)?)
}

// --- What the actions share -----------------------------------------------------------------

/// Answers the org's settings with its secrets' hints, as the routes answer them. The hints
/// look like this: `"secrets": { "apifyToken": "apify_api_4b…NoP6", "publoraKey": null,
/// "githubToken": "github_pat_1…x9Zq" }`.
async fn answer_org_settings(call: &Call<'_>, org: &str) -> Result<Response, Refusal> {
    // The settings and each secret's hint are read at the same time, so the answer waits for
    // one round trip, not four. The Publora key's hint is the publishing key's (keys.rs), as
    // desktops from before Publora keys had their own table read it.
    let org_id = parse_org_id(org)?;
    let (org_settings, apify_token, publora_key, github_token) = try_join4(
        call.db.settings().read_org(&org_id),
        read_secret_hint(call, &org_id, Secret::ApifyToken),
        async {
            let publishing_key = call.db.keys().find_publishing(org).await?;
            Ok::<_, worker::Error>(publishing_key.map(|publishing_key| publishing_key.key.hint))
        },
        read_secret_hint(call, &org_id, Secret::GithubToken),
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

/// Reads the hint of `org`'s secret `secret`, such as "apify_api_4b…NoP6". `None` while it
/// isn't set.
async fn read_secret_hint(
    call: &Call<'_>,
    org: &OrgId,
    secret: Secret,
) -> worker::Result<Option<String>> {
    let sealed_secret = call.db.settings().read_secret(org, secret).await?;
    Ok(sealed_secret.map(|sealed_secret| sealed_secret.hint))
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

/// Parses the secret a path names: `apify-token` → `Secret::ApifyToken`. A name that is no
/// secret is refused with a 404.
fn parse_secret(name: &str) -> Result<Secret, Refusal> {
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
        assert_eq!(parse_secret("apify-token").unwrap(), Secret::ApifyToken);
        assert_eq!(
            parse_secret(PUBLORA_KEY).unwrap_err().status,
            404,
            "the Publora key is the publishing key now, not one of these secrets"
        );
        assert_eq!(parse_secret("github-token").unwrap(), Secret::GithubToken);
        assert_eq!(parse_secret("apify_token").unwrap_err().status, 404);
    }
}
