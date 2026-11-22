//! Imports (routes.rs): a member's local database moving into an org, once, from their desktop
//! (docs/cloud.md, §5), safe to stop and start again at any point. Every route enters the org
//! first (orgs.rs, `enter`): a 404 for anyone outside it. An import is its member's own: another
//! member's is a 404.
//!
//! ```text
//! POST /v1/orgs/<org>/imports                  { "device": "Jane's MacBook Pro" }   start, or resume
//! GET  /v1/orgs/<org>/imports/<id>             how far each table got
//! POST /v1/orgs/<org>/imports/<id>/rows        { "table": "leads", "last": "<cursor>", "rows": [ … ] }
//! POST /v1/orgs/<org>/imports/<id>/check       { "table": "leads", "ids": [ … ] }   → { "missing": [ … ] }
//! PUT  /v1/orgs/<org>/imports/<id>/settings    the local settings (xsocial_core::imports::Settings)
//! POST /v1/orgs/<org>/imports/<id>/finish      verified: done
//! ```
//!
//! The desktop sends each table in turn (`Table::ALL`), in chunks of rows in its own order, in the
//! shapes `xsocial_core::imports` gives them, with its cursor after each (`last`), which the import
//! keeps for it to resume from. Every step can be repeated:
//!
//! - A row keeps its local id, and lands with `ON CONFLICT DO NOTHING`: sent again, it changes
//!   nothing.
//! - A row the org has already under another id, by its natural key (a lead of the same profile,
//!   a tag of the same name; models/imports.rs, `natural`), does not land again: its local id is
//!   mapped to the org's, and every row sent after it that points at it points at the org's.
//! - A row whose id another org holds (the same database imported into a second org) lands under
//!   an id of its own, mapped likewise.
//! - A row that cannot land (`xsocial_core::imports`' checks, or what it points at was not
//!   imported) is recorded as not imported, with why.
//!
//! Once every table is sent, the desktop asks, table by table, which of its rows the org lacks
//! (`check`); a row landed, mapped or not imported is accounted for. It sends the missing again,
//! and finishes the import once none is.
//!
//! A chunk's rows land in one statement, with the import's records and progress, in one batch;
//! the Apify items of activities, the transcripts, and the bytes of the importer's images, saved
//! pages and files go to R2 first, keyed by their row's id (a file's, by its name), so writing
//! one again writes the same. A file of a name the importer has in the org already keeps the
//! org's: it was uploaded since, on another of their desktops.

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use worker::{Request, Response};
use xsocial_core::activities::Kind;
use xsocial_core::imports::{
    Activity, ActivityTag, Blocked, Chat, Choice, Engagement, File, Lead, Link, Message,
    MessageImage, Note, ProfileView, Proposal, Ref, Research, Response as Responded, Run, Schedule,
    Scrape, Settings, Table, Tag, Transcript, Usage,
};
use xsocial_core::media;
use xsocial_core::refs::filled;
use xsocial_core::settings::{check_apify_token, check_daily_limit, check_run_budget, hint};
use xsocial_core::strategy::check::check_member_strategy;
use xsocial_core::strategy::member::MemberStrategy;

use crate::Call;
use crate::chats::image_key;
use crate::collection::{bundle_key, item_key};
use crate::http::{self, Refusal};
use crate::ids::build_membership;
use crate::keys;
use crate::knowledge::{file_key, link_key};
use crate::models::imports::{Import, Landed, api_table};
use crate::models::settings::{MemberSettings, OrgSettings, Secret, SecretToSave};
use crate::models::strategies::Whose;
use crate::orgs::{self, Entered};
use crate::proposals::transcript_key;
use crate::random;
use crate::settings::{PUBLORA_KEY, cipher, place};
use crate::strategy;

/// The most rows a chunk holds; fewer for activities, transcripts, images, links and files,
/// whose items and bytes go to R2 one by one.
const MAX_ROWS: usize = 500;
const MAX_LARGE_ROWS: usize = 100;

/// The largest image, saved page or file: 10 MB, as the desktop takes a file (its knowledge.rs).
const MAX_BYTES: usize = 10 * 1024 * 1024;

/// The most ids a check asks about at once.
const MAX_IDS: usize = 1000;

/// The most JSON one statement takes as its rows: D1 takes a value of up to 2 MB; a chunk
/// bigger than this lands in more statements, still in one batch.
const MAX_STATEMENT_JSON: usize = 900_000;

/// `POST /v1/orgs/<org>/imports`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Started {
    device: String,
}

/// `POST /v1/orgs/<org>/imports/<id>/rows`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Chunk {
    table: Table,
    /// The desktop's cursor after these rows, to resume from.
    last: String,
    rows: Vec<Value>,
}

/// `POST /v1/orgs/<org>/imports/<id>/check`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    table: Table,
    ids: Vec<String>,
}

/// What came of a chunk: how many rows it held, how many landed or were there already under
/// their own id, how many the org had under another id, and those not imported, with why.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Landing {
    table: Table,
    received: usize,
    landed: usize,
    merged: usize,
    skipped: Vec<Skipped>,
}

#[derive(Debug, Clone, Serialize)]
struct Skipped {
    id: String,
    reason: String,
}

#[derive(Serialize)]
struct Missing {
    missing: Vec<String>,
}

/// What the local settings filled: the org's, the importer's own, and which secrets.
#[derive(Serialize)]
struct Filled {
    org: bool,
    member: bool,
    secrets: Vec<&'static str>,
}

/// A row of a chunk, prepared, on its way: its local key (its id; an activity tag's two; a
/// file's name), the row as it lands, and what goes to R2: an activity's Apify item, or the
/// bytes of an image, a saved page or a file.
#[derive(Debug)]
struct Ready {
    key: String,
    row: Value,
    raw: Option<Value>,
    bytes: Option<Vec<u8>>,
}

/// `POST /v1/orgs/<org>/imports`: starts the user's import into the org from `device`, or
/// resumes the one started before, and answers it with how far each table got.
pub async fn start(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Started = http::body(request).await?;
    let device = body.device.trim();
    if device.is_empty() || device.chars().count() > 100 {
        return Err(Refusal::bad_request(
            "Name the device in 1 to 100 characters.",
        ));
    }
    let import = call
        .db
        .imports()
        .start(org, &entered.user, device, &random::id()?, call.now)
        .await?
        .ok_or_else(|| Refusal::internal("an import started, and was not found"))?;
    Ok(http::json(200, &import)?)
}

/// `GET /v1/orgs/<org>/imports/<id>`: the user's import, with how far each table got.
pub async fn show(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let import = own(call, &entered, org, id).await?;
    Ok(http::json(200, &import)?)
}

/// `POST /v1/orgs/<org>/imports/<id>/rows`: lands a chunk of one table's rows, as the module's
/// documentation says, and moves the table's progress on to `last`. Answers what came of them
/// ([`Landing`]). A 400 for a row not in its table's shape, or more than a chunk holds (500, or
/// 100 activities, transcripts, images, links or files); a 409 once the import is done.
pub async fn rows(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let import = importing(call, &entered, org, id).await?;
    let chunk: Chunk = http::body(request).await?;
    let most = match chunk.table {
        Table::Activities
        | Table::Transcripts
        | Table::MessageImages
        | Table::Links
        | Table::Files => MAX_LARGE_ROWS,
        _ => MAX_ROWS,
    };
    if chunk.rows.len() > most {
        return Err(Refusal::bad_request(format!(
            "A chunk of {} holds at most {most} rows.",
            chunk.table.as_str()
        )));
    }
    if chunk.last.is_empty() {
        return Err(Refusal::bad_request(
            "Give `last`, where the table is up to.",
        ));
    }
    let table = chunk.table;
    let received = chunk.rows.len();
    let (mut ready, mut skipped) = accept(table, chunk.rows)?;
    dress(table, &mut ready, &import, call.now);
    let lander = Lander {
        call,
        org,
        member: &entered.user,
        import: &import.id,
        table,
    };
    let ready = lander.point(ready, &mut skipped).await?;
    let mut landed: Vec<Landed> = skipped
        .iter()
        .map(|skip| Landed {
            local: skip.id.clone(),
            remote: None,
            reason: Some(skip.reason.clone()),
        })
        .collect();
    let (ready, mapped) = lander.map(ready).await?;
    let merged = mapped.len();
    landed.extend(mapped);
    landed.extend(lander.kept_by_key(&ready));
    lander.store(&ready).await?;

    let imports = call.db.imports();
    let mut statements = Vec::new();
    if !landed.is_empty() {
        statements.push(imports.record(&import.id, table, &landed)?);
    }
    for rows in pieces(&ready)? {
        if let Some(statement) = imports.land(table, org, &entered.user, &rows)? {
            statements.push(statement);
        }
    }
    statements.push(imports.progress(&import.id, table, &chunk.last, received, call.now)?);
    call.db.batch(statements).await?;

    let landing = Landing {
        table,
        received,
        landed: ready.len(),
        merged,
        skipped,
    };
    Ok(http::json(200, &landing)?)
}

/// `POST /v1/orgs/<org>/imports/<id>/check`: which of the local rows `ids` of `table` the org
/// lacks: not landed under their own id, nor mapped to the org's, nor recorded as not imported.
/// The desktop sends those again. A 400 for more than 1,000 ids.
pub async fn check(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let import = own(call, &entered, org, id).await?;
    let body: Check = http::body(request).await?;
    if body.ids.len() > MAX_IDS {
        return Err(Refusal::bad_request(format!(
            "A check asks about at most {MAX_IDS} rows."
        )));
    }
    let imports = call.db.imports();
    let accounted: BTreeSet<String> = imports
        .landed(&import.id, body.table, &json(&body.ids)?)
        .await?
        .into_iter()
        .map(|landed| landed.local)
        .collect();
    let rest: Vec<&String> = body
        .ids
        .iter()
        .filter(|id| !accounted.contains(*id))
        .collect();
    let held: BTreeSet<String> = match (keyed(body.table), api_table(body.table)) {
        (false, Some(table)) if !rest.is_empty() => imports
            .held(table, org, &json(&rest)?)
            .await?
            .into_iter()
            .collect(),
        _ => BTreeSet::new(),
    };
    let missing = rest
        .into_iter()
        .filter(|id| !held.contains(*id))
        .cloned()
        .collect();
    Ok(http::json(200, &Missing { missing })?)
}

/// `PUT /v1/orgs/<org>/imports/<id>/settings`: fills in, from the importer's local settings,
/// what the org and the importer haven't set yet, and answers what was filled in.
///
/// - The org's settings are filled in only while none of them was ever changed.
/// - The importer's own settings, likewise, only while none of theirs was.
/// - Each of the org's secrets is filled in only while the org doesn't have it.
/// - The local Publora key becomes the org's first key, only while the org publishes through
///   none (keys.rs). The importer's LinkedIn connection comes along only with the Publora key
///   it belongs to.
/// - A local setting outside what the API allows falls back to its default.
pub async fn settings(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    importing(call, &entered, org, id).await?;
    let local_settings: Settings = http::body(request).await?;
    let db = call.db;
    let settings_table = db.settings();
    let membership = build_membership(org, &entered.user)?;
    let mut filled_secrets = Vec::new();

    // The org's secrets the org doesn't have yet, saved encrypted, in one batch. A local token
    // that is plainly not one is left behind.
    let mut secret_statements = Vec::new();
    let local_secrets = [(
        Secret::ApifyToken,
        local_settings
            .apify_token
            .clone()
            .filter(|token| check_apify_token(token).is_none()),
    )];
    for (secret, local_value) in local_secrets {
        let Some(secret_value) = local_value else {
            continue;
        };
        if settings_table
            .read_secret(&membership.org, secret)
            .await?
            .is_some()
        {
            continue;
        }
        let sealed_value = cipher(call)?
            .seal(&secret_value, &place(org, secret))
            .map_err(Refusal::internal)?;
        let secret_hint = hint(&secret_value);
        let secret_to_save = SecretToSave {
            secret,
            sealed: &sealed_value,
            hint: &secret_hint,
            admin: &membership.member,
        };
        secret_statements.push(settings_table.prepare_set_secret(
            &membership.org,
            &secret_to_save,
            call.now,
        )?);
        filled_secrets.push(secret.as_str());
    }
    if !secret_statements.is_empty() {
        db.batch(secret_statements).await?;
    }
    // The local Publora key becomes the org's first key, while it publishes through none.
    let is_local_key_brought = match filled(local_settings.publora_key.clone()) {
        Some(local_key) if db.keys().find_publishing(org).await?.is_none() => {
            let origin = request.url()?.origin().ascii_serialization();
            keys::save_publishing_key(call, org, &local_key, &entered.user, &origin).await?;
            filled_secrets.push(PUBLORA_KEY);
            true
        }
        _ => false,
    };

    let is_org_filled = !settings_table.was_org_changed(&membership.org).await?;
    if is_org_filled {
        let org_settings = OrgSettings {
            run_budget_cents: Some(local_settings.run_budget_cents)
                .filter(|cents| check_run_budget(*cents).is_none())
                .unwrap_or(OrgSettings::default().run_budget_cents),
            collect_comments: local_settings.collect_comments,
            auto_run_since: local_settings.auto_run_since,
            importance: local_settings.importance.clone().trimmed(),
            ..OrgSettings::default()
        };
        settings_table
            .set_org(&membership.org, &org_settings, call.now)
            .await?;
    }
    let is_member_filled = !settings_table.was_member_changed(&membership).await?;
    if is_member_filled {
        let member_settings = MemberSettings {
            model: local_settings.model,
            effort: local_settings.effort,
            daily_limit: local_settings
                .daily_limit
                .filter(|limit| check_daily_limit(*limit).is_none()),
            auto_react: local_settings.auto_react,
            auto_repost: local_settings.auto_repost,
            scheduling: local_settings.scheduling,
            advanced: local_settings.advanced,
            publora_platform: filled(local_settings.publora_platform)
                .filter(|_| is_local_key_brought),
            ..MemberSettings::default()
        };
        settings_table
            .set_member(&membership, &member_settings, call.now)
            .await?;

        // Their local instructions become their strategy's (src/strategy.rs), while it has no
        // version yet. Instructions past the strategy's limits are left behind, as settings
        // outside what the API allows are.
        let whose = Whose::Member(&entered.user);
        let own_strategy = MemberStrategy {
            instructions: filled(local_settings.instructions),
            ..MemberStrategy::default()
        };
        let has_no_version = db.strategies().latest(org, whose).await?.is_none();
        if has_no_version
            && own_strategy.instructions.is_some()
            && check_member_strategy(&own_strategy).is_none()
        {
            let version_statements =
                strategy::next_version(call, org, whose, &own_strategy, &entered.user).await?;
            db.batch(version_statements.into_iter().collect()).await?;
        }
    }
    let filled_answer = Filled {
        org: is_org_filled,
        member: is_member_filled,
        secrets: filled_secrets,
    };
    Ok(http::json(200, &filled_answer)?)
}

/// `POST /v1/orgs/<org>/imports/<id>/finish`: the desktop verified every table: the import is
/// done. Answers it. A 409 once done already.
pub async fn finish(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    own(call, &entered, org, id).await?;
    if !call
        .db
        .imports()
        .finish(org, &entered.user, id, call.now)
        .await?
    {
        return Err(Refusal::new(409, "This import is done already."));
    }
    let import = own(call, &entered, org, id).await?;
    Ok(http::json(200, &import)?)
}

// --- Landing a chunk ------------------------------------------------------------------------

/// One chunk of one table, on its way into the org.
struct Lander<'a> {
    call: &'a Call<'a>,
    org: &'a str,
    member: &'a str,
    import: &'a str,
    table: Table,
}

impl Lander<'_> {
    /// Points each row at the org's rows it relies on, as its parents landed (`Table::parents`):
    /// at the org's id for one mapped. A row whose parent was not imported, or is not in the org
    /// at all, is not imported either, with why. The rows that remain.
    async fn point(
        &self,
        mut ready: Vec<Ready>,
        skipped: &mut Vec<Skipped>,
    ) -> Result<Vec<Ready>, Refusal> {
        let imports = self.call.db.imports();
        for (field, parent) in self.table.parents() {
            let locals: BTreeSet<String> = ready
                .iter()
                .filter_map(|ready| ready.row[field].as_str().map(str::to_string))
                .collect();
            if locals.is_empty() {
                continue;
            }
            let landed: BTreeMap<String, Landed> = imports
                .landed(self.import, *parent, &json(&locals)?)
                .await?
                .into_iter()
                .map(|landed| (landed.local.clone(), landed))
                .collect();
            let what = singular(*parent);
            let mut kept = Vec::with_capacity(ready.len());
            for mut row in ready {
                let Some(local) = row.row[field].as_str().map(str::to_string) else {
                    kept.push(row);
                    continue;
                };
                match landed.get(&local) {
                    Some(Landed {
                        remote: Some(remote),
                        ..
                    }) => {
                        row.row[field] = Value::String(remote.clone());
                        kept.push(row);
                    }
                    Some(Landed { remote: None, .. }) => skipped.push(Skipped {
                        id: row.key,
                        reason: format!("its {what} was not imported"),
                    }),
                    None => kept.push(row),
                }
            }
            ready = kept;
            let Some(parents) = api_table(*parent) else {
                continue;
            };
            let pointed: BTreeSet<String> = ready
                .iter()
                .filter_map(|ready| ready.row[field].as_str().map(str::to_string))
                .collect();
            if pointed.is_empty() {
                continue;
            }
            let held: BTreeSet<String> = imports
                .held(parents, self.org, &json(&pointed)?)
                .await?
                .into_iter()
                .collect();
            let (there, gone): (Vec<Ready>, Vec<Ready>) = ready.into_iter().partition(|ready| {
                ready.row[field]
                    .as_str()
                    .is_none_or(|parent| held.contains(parent))
            });
            skipped.extend(gone.into_iter().map(|row| Skipped {
                id: row.key,
                reason: format!("its {what} is not in the import"),
            }));
            ready = there;
        }
        for (field, parent) in self.table.loose() {
            self.point_loosely(&mut ready, field, *parent).await?;
        }
        Ok(ready)
    }

    /// Points each row's `field` at the org's row of `parent` it landed as, as [`Self::point`]
    /// does, but clears it, keeping the row, when that row was not imported or is not in the org
    /// (`Table::loose`): a message whose proposal did not land shows no card.
    async fn point_loosely(
        &self,
        ready: &mut [Ready],
        field: &str,
        parent: Table,
    ) -> Result<(), Refusal> {
        let imports = self.call.db.imports();
        let locals: BTreeSet<String> = ready
            .iter()
            .filter_map(|ready| ready.row[field].as_str().map(str::to_string))
            .collect();
        if locals.is_empty() {
            return Ok(());
        }
        let landed: BTreeMap<String, Option<String>> = imports
            .landed(self.import, parent, &json(&locals)?)
            .await?
            .into_iter()
            .map(|landed| (landed.local, landed.remote))
            .collect();
        for row in ready.iter_mut() {
            let Some(local) = row.row[field].as_str() else {
                continue;
            };
            row.row[field] = match landed.get(local) {
                Some(Some(remote)) => Value::String(remote.clone()),
                Some(None) => Value::Null,
                None => continue,
            };
        }
        let Some(parents) = api_table(parent) else {
            return Ok(());
        };
        let pointed: BTreeSet<String> = ready
            .iter()
            .filter_map(|ready| ready.row[field].as_str().map(str::to_string))
            .collect();
        if pointed.is_empty() {
            return Ok(());
        }
        let held: BTreeSet<String> = imports
            .held(parents, self.org, &json(&pointed)?)
            .await?
            .into_iter()
            .collect();
        for row in ready.iter_mut() {
            if row.row[field].as_str().is_some_and(|id| !held.contains(id)) {
                row.row[field] = Value::Null;
            }
        }
        Ok(())
    }

    /// Maps the rows that cannot land under their own id: those whose id another org holds get
    /// one of their own, and those the org has already under another id, by its natural key,
    /// land as that one (and are left out of the rows to land). The rows to land, and the
    /// mappings.
    async fn map(&self, mut ready: Vec<Ready>) -> Result<(Vec<Ready>, Vec<Landed>), Refusal> {
        let mut mapped = Vec::new();
        let Some(table) = api_table(self.table).filter(|_| !keyed(self.table)) else {
            return Ok((ready, mapped));
        };
        let imports = self.call.db.imports();
        let ids: Vec<&str> = ready
            .iter()
            .filter_map(|ready| ready.row["id"].as_str())
            .collect();
        if ids.is_empty() {
            return Ok((ready, mapped));
        }
        let elsewhere: BTreeSet<String> = imports
            .elsewhere(table, self.org, &json(&ids)?)
            .await?
            .into_iter()
            .collect();
        for row in &mut ready {
            if elsewhere.contains(&row.key) {
                let own = random::id()?;
                row.row["id"] = Value::String(own.clone());
                mapped.push(Landed {
                    local: row.key.clone(),
                    remote: Some(own),
                    reason: None,
                });
            }
        }
        let rows: Vec<&Value> = ready.iter().map(|ready| &ready.row).collect();
        let same: BTreeMap<String, String> = imports
            .same(self.table, self.org, self.member, &json(&rows)?)
            .await?
            .into_iter()
            .map(|pair| (pair.local, pair.remote))
            .collect();
        let mut landing = Vec::with_capacity(ready.len());
        for row in ready {
            let id = row.row["id"].as_str().unwrap_or_default();
            match same.get(id) {
                Some(remote) => {
                    mapped.retain(|landed: &Landed| landed.local != row.key);
                    mapped.push(Landed {
                        local: row.key,
                        remote: Some(remote.clone()),
                        reason: None,
                    });
                }
                None => landing.push(row),
            }
        }
        Ok((landing, mapped))
    }

    /// For the tables told by a key rather than an id of their own (activity tags, by their
    /// two ids; transcripts, by their proposal's; files, by their name), every row's landing, so
    /// a check can tell it is there: its key as it landed.
    fn kept_by_key(&self, ready: &[Ready]) -> Vec<Landed> {
        let remote = |ready: &Ready| match self.table {
            Table::ActivityTags => Some(format!(
                "{}:{}",
                ready.row["activityId"].as_str().unwrap_or_default(),
                ready.row["tagId"].as_str().unwrap_or_default()
            )),
            Table::Transcripts => ready.row["proposalId"].as_str().map(str::to_string),
            Table::Files => Some(ready.key.clone()),
            _ => None,
        };
        ready
            .iter()
            .filter_map(|ready| {
                remote(ready).map(|remote| Landed {
                    local: ready.key.clone(),
                    remote: Some(remote),
                    reason: None,
                })
            })
            .collect()
    }

    /// Writes to R2 what the rows keep there: each activity's Apify item, into the bundle of the
    /// scrape that found it (`orgs/<org>/scrapes/<scrape>.json`, as collection.rs writes them);
    /// each transcript, as its proposal's, unless the proposal is the org's own already (mapped
    /// to another), which keeps its own; and the importer's images, saved pages and files, where
    /// chats.rs and knowledge.rs keep them, but no file of a name they have already.
    async fn store(&self, ready: &[Ready]) -> Result<(), Refusal> {
        let files = self.call.files;
        match self.table {
            Table::Activities => {
                let mut bundles: BTreeMap<&str, Vec<&Ready>> = BTreeMap::new();
                for row in ready {
                    let scrape = row.row["scrapeId"].as_str().unwrap_or_default();
                    bundles.entry(scrape).or_default().push(row);
                }
                for (scrape, rows) in bundles {
                    let key = bundle_key(self.org, scrape);
                    let mut bundle: Map<String, Value> = match files.get(&key).execute().await? {
                        Some(object) => match object.body() {
                            Some(body) => {
                                serde_json::from_str(&body.text().await?).unwrap_or_default()
                            }
                            None => Map::new(),
                        },
                        None => Map::new(),
                    };
                    for row in rows {
                        let kind: Kind = serde_json::from_value(row.row["kind"].clone())
                            .map_err(|error| Refusal::internal(format!("a kind: {error}")))?;
                        let external = row.row["externalId"].as_str().unwrap_or_default();
                        bundle.insert(
                            item_key(kind, external),
                            row.raw.clone().unwrap_or_default(),
                        );
                    }
                    files.put(key, json(&bundle)?).execute().await?;
                }
            }
            Table::Transcripts => {
                for row in ready {
                    let proposal = row.row["proposalId"].as_str().unwrap_or_default();
                    if proposal != row.key {
                        continue;
                    }
                    files
                        .put(transcript_key(self.org, proposal), json(&row.row["body"])?)
                        .execute()
                        .await?;
                }
            }
            Table::MessageImages | Table::Links => {
                for row in ready {
                    let (Some(id), Some(bytes)) = (row.row["id"].as_str(), &row.bytes) else {
                        continue;
                    };
                    let key = match self.table {
                        Table::MessageImages => image_key(self.org, self.member, id),
                        _ => link_key(self.org, self.member, &saved_page(&row.row, id)),
                    };
                    files.put(key, bytes.clone()).execute().await?;
                }
            }
            Table::Files => {
                let theirs: BTreeSet<String> = self
                    .call
                    .db
                    .knowledge()
                    .files(self.org, self.member)
                    .await?
                    .into_iter()
                    .map(|file| file.name)
                    .collect();
                for row in ready.iter().filter(|row| !theirs.contains(&row.key)) {
                    let Some(bytes) = &row.bytes else {
                        continue;
                    };
                    files
                        .put(file_key(self.org, self.member, &row.key), bytes.clone())
                        .execute()
                        .await?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Reads and checks each row of `table` (`xsocial_core::imports`): the rows ready to land, and
/// those not imported, with why. A 400 for a row not in the table's shape, naming it.
fn accept(table: Table, rows: Vec<Value>) -> Result<(Vec<Ready>, Vec<Skipped>), Refusal> {
    let mut ready = Vec::with_capacity(rows.len());
    let mut skipped = Vec::new();
    for (index, row) in rows.into_iter().enumerate() {
        let outcome = match table {
            Table::Leads => prepare_row(row, Lead::prepare_for_import, |row| row.id.clone()),
            Table::Blocklist => prepare_row(row, Blocked::prepare_for_import, |row| row.id.clone()),
            Table::Tags => prepare_row(row, Tag::prepare_for_import, |row| row.id.clone()),
            Table::Notes => prepare_row(row, Note::prepare_for_import, |row| row.id.clone()),
            Table::Runs => prepare_row(row, Run::prepare_for_import, |row| row.id.clone()),
            Table::Scrapes => prepare_row(row, Scrape::prepare_for_import, |row| row.id.clone()),
            Table::Usage => prepare_row(row, Usage::prepare_for_import, |row| row.id.clone()),
            Table::Researches => {
                prepare_row(row, Research::prepare_for_import, |row| row.id.clone())
            }
            Table::Activities => {
                prepare_row(row, Activity::prepare_for_import, |row| row.id.clone())
            }
            Table::ActivityTags => {
                prepare_row(row, ActivityTag::prepare_for_import, ActivityTag::key)
            }
            Table::Proposals => {
                prepare_row(row, Proposal::prepare_for_import, |row| row.id.clone())
            }
            Table::Choices => prepare_row(row, Choice::prepare_for_import, |row| row.id.clone()),
            Table::Transcripts => prepare_row(row, Transcript::prepare_for_import, |row| {
                row.proposal_id.clone()
            }),
            Table::Engagements => {
                prepare_row(row, Engagement::prepare_for_import, |row| row.id.clone())
            }
            Table::Schedules => {
                prepare_row(row, Schedule::prepare_for_import, |row| row.id.clone())
            }
            Table::Responses => {
                prepare_row(row, Responded::prepare_for_import, |row| row.id.clone())
            }
            Table::ProfileViews => {
                prepare_row(row, ProfileView::prepare_for_import, |row| row.id.clone())
            }
            Table::Refs => prepare_row(row, Ref::prepare_for_import, |row| row.id.clone()),
            Table::Chats => prepare_row(row, Chat::prepare_for_import, |row| row.id.clone()),
            Table::Messages => prepare_row(row, Message::prepare_for_import, |row| row.id.clone()),
            Table::MessageImages => {
                prepare_row(row, MessageImage::prepare_for_import, |row| row.id.clone())
            }
            Table::Links => prepare_row(row, Link::prepare_for_import, |row| row.id.clone()),
            Table::Files => prepare_row(row, File::prepare_for_import, |row| row.name.clone()),
        }
        .map_err(|error| {
            Refusal::bad_request(format!(
                "Row {index} isn't one of {}: {error}.",
                table.as_str()
            ))
        })?;
        match outcome.and_then(|(key, row)| taken_out(table, key, row)) {
            Ok(row) => ready.push(row),
            Err((key, reason)) => skipped.push(Skipped { id: key, reason }),
        }
    }
    Ok((ready, skipped))
}

/// What reading one row came to: ready, as its key and row, or not imported, as its key and
/// why.
type Outcome = Result<(String, Value), (String, String)>;

/// `row` read as a `T` and prepared by `prepare_for_import` (its type's: tidied, or refused with
/// why), told by `key_of`; an error when it isn't a `T`.
fn prepare_row<T: DeserializeOwned + Serialize>(
    row: Value,
    prepare_for_import: fn(T) -> Result<T, String>,
    key_of: fn(&T) -> String,
) -> Result<Outcome, serde_json::Error> {
    let typed_row: T = serde_json::from_value(row)?;
    let row_key = key_of(&typed_row);
    Ok(match prepare_for_import(typed_row) {
        Ok(prepared_row) => Ok((row_key, serde_json::to_value(prepared_row)?)),
        Err(reason) => Err((row_key, reason)),
    })
}

/// A prepared row, ready, with what goes to R2 taken out of it: an activity's Apify item, with
/// what it shows read from the item (`media`), as collection.rs reads it; or the bytes of an
/// image, a saved page or a file (its `data`, in base64), with a file's size as `bytes`. Not
/// imported when those bytes are no base64, or over 10 MB.
///
/// ```text
/// { "name": "cv.md", "data": "IyBDVg==" } → { "name": "cv.md", "bytes": 4 }, and 4 bytes for R2
/// ```
fn taken_out(table: Table, key: String, mut row: Value) -> Result<Ready, (String, String)> {
    let taken = row.as_object_mut().and_then(|row| match table {
        Table::Activities => row.remove("raw"),
        Table::MessageImages | Table::Links | Table::Files => row.remove("data"),
        _ => None,
    });
    let Some(taken) = taken else {
        return Ok(Ready {
            key,
            row,
            raw: None,
            bytes: None,
        });
    };
    if table == Table::Activities {
        let kind = serde_json::from_value(row["kind"].clone()).unwrap_or(Kind::Post);
        row["media"] = serde_json::to_value(media::of_item(&taken, kind)).unwrap_or_default();
        return Ok(Ready {
            key,
            row,
            raw: Some(taken),
            bytes: None,
        });
    }
    let bytes = match taken.as_str().map(|data| STANDARD.decode(data)) {
        Some(Ok(bytes)) => bytes,
        _ => return Err((key, "its bytes are not valid base64".to_string())),
    };
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err((key, "it holds no bytes, or more than 10 MB".to_string()));
    }
    if table == Table::Files {
        row["bytes"] = Value::from(bytes.len());
    }
    Ok(Ready {
        key,
        row,
        raw: None,
        bytes: Some(bytes),
    })
}

/// Fills in what only the import knows, before the rows land: a chat's session is on the
/// device the import comes from, and a file was received `now`.
fn dress(table: Table, ready: &mut [Ready], import: &Import, now: i64) {
    for row in ready {
        match table {
            Table::Chats if row.row["sessionId"].is_string() => {
                row.row["sessionDevice"] = Value::String(import.device.clone());
            }
            Table::Files => row.row["updatedAt"] = Value::from(now),
            _ => {}
        }
    }
}

/// The file a link's page is saved as, named by the id it lands under (`id`, which may be the
/// org's own): "<id>.pdf" for a PDF, "<id>.md" for a page read as Markdown.
fn saved_page(row: &Value, id: &str) -> String {
    match row["file"].as_str() {
        Some(file) if file.ends_with(".pdf") => format!("{id}.pdf"),
        _ => format!("{id}.md"),
    }
}

/// The rows to land as JSON arrays, each small enough for one statement.
fn pieces(ready: &[Ready]) -> Result<Vec<String>, Refusal> {
    let mut pieces = Vec::new();
    let mut piece: Vec<&Value> = Vec::new();
    let mut size = 0;
    for row in ready {
        let length = json(&row.row)?.len();
        if !piece.is_empty() && size + length > MAX_STATEMENT_JSON {
            pieces.push(json(&piece)?);
            piece.clear();
            size = 0;
        }
        piece.push(&row.row);
        size += length + 1;
    }
    if !piece.is_empty() {
        pieces.push(json(&piece)?);
    }
    Ok(pieces)
}

/// Whether `table`'s rows are told by a key rather than an id of their own: an activity tag
/// (its two ids), a transcript (its proposal's), a file (its name).
fn keyed(table: Table) -> bool {
    matches!(
        table,
        Table::ActivityTags | Table::Transcripts | Table::Files
    )
}

/// One row of `table`, in words: "lead", "activity".
fn singular(table: Table) -> &'static str {
    match table {
        Table::Leads => "lead",
        Table::Blocklist => "blocked profile",
        Table::Tags => "tag",
        Table::Notes => "note",
        Table::Runs => "run",
        Table::Scrapes => "scrape",
        Table::Usage => "usage",
        Table::Researches => "research",
        Table::Activities => "activity",
        Table::ActivityTags => "activity's tag",
        Table::Proposals => "proposal",
        Table::Choices => "choice",
        Table::Transcripts => "transcript",
        Table::Engagements => "engagement",
        Table::Schedules => "schedule",
        Table::Responses => "response",
        Table::ProfileViews => "profile view",
        Table::Refs => "ref",
        Table::Chats => "chat",
        Table::Messages => "message",
        Table::MessageImages => "message's image",
        Table::Links => "link",
        Table::Files => "file",
    }
}

/// `value` as JSON text.
fn json<T: Serialize + ?Sized>(value: &T) -> Result<String, Refusal> {
    serde_json::to_string(value).map_err(|error| Refusal::internal(format!("JSON: {error}")))
}

/// The user's import `id` in the org, or a 404.
async fn own(call: &Call<'_>, entered: &Entered, org: &str, id: &str) -> Result<Import, Refusal> {
    call.db
        .imports()
        .get(org, &entered.user, id)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// The user's import `id` in the org, still importing: a 404 for none, a 409 once done.
async fn importing(
    call: &Call<'_>,
    entered: &Entered,
    org: &str,
    id: &str,
) -> Result<Import, Refusal> {
    let import = own(call, entered, org, id).await?;
    if import.status != "importing" {
        return Err(Refusal::new(409, "This import is done already."));
    }
    Ok(import)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_each_row_and_keeps_out_those_that_cannot_land() {
        let rows = vec![
            json!({ "id": "a", "linkedinUrl": "linkedin.com/in/jane-doe", "createdAt": 1 }),
            json!({ "id": "b", "linkedinUrl": "https://example.com", "createdAt": 1 }),
        ];

        let (ready, skipped) = accept(Table::Leads, rows).unwrap();

        assert_eq!(ready.len(), 1);
        assert_eq!(
            ready[0].row["linkedinUrl"],
            "https://www.linkedin.com/in/jane-doe"
        );
        assert_eq!(skipped[0].id, "b");
        let refused = accept(Table::Leads, vec![json!({ "id": "c" })]).unwrap_err();
        assert_eq!(refused.status, 400);
    }

    #[test]
    fn takes_an_activitys_item_out_for_r2() {
        let activity = json!({
            "id": "a", "leadId": "l", "scrapeId": "s", "kind": "post", "externalId": "7001",
            "url": "https://www.linkedin.com/feed/update/urn:li:activity:7001",
            "raw": { "id": "7001" }, "createdAt": 1,
        });

        let (ready, _) = accept(Table::Activities, vec![activity]).unwrap();

        assert_eq!(ready[0].raw, Some(json!({ "id": "7001" })));
        assert!(ready[0].row.get("raw").is_none());
        assert!(ready[0].row["media"].is_object());
    }

    #[test]
    fn splits_what_one_statement_cannot_take() {
        let row = |id: &str| Ready {
            key: id.to_string(),
            row: json!({ "id": id, "text": "x".repeat(400_000) }),
            raw: None,
            bytes: None,
        };

        assert_eq!(pieces(&[row("a"), row("b"), row("c")]).unwrap().len(), 2);
        assert!(pieces(&[]).unwrap().is_empty());
    }
}
