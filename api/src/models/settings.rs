//! An org's settings, its secrets, and each member's settings in it: one row each, made on the
//! first change, every setting its default until then. See migrations/0008_settings.sql (the
//! org's made anew in 0064_posts_per_lead.sql). The actions (src/settings.rs) read a row, change
//! it in Rust, and write it whole: the rules are packages/core's (`settings`), and nothing here
//! decides a value.

use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::settings::{
    DEFAULT_POSTS_PER_LEAD, DEFAULT_RUN_BUDGET_CENTS, Effort, ImportanceLevels, Model,
};

use super::{Db, ms, optional};

pub struct Settings<'a> {
    pub(super) db: &'a Db,
}

/// An org's settings, as its members read them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrgSettings {
    /// What one run may spend on Apify, in US cents.
    pub run_budget_cents: u32,
    /// The most posts a run collects of one lead, its latest.
    pub posts_per_lead: u32,
    /// Whether runs collect the leads' comments as well as their posts. Off by default: most
    /// leads rarely comment, and comments cost as much per item as posts.
    pub collect_comments: bool,
    /// When the automatic runs were last turned on (0 for always); `None` while they are off.
    pub auto_run_since: Option<i64>,
    /// What each level of importance means.
    pub importance: ImportanceLevels,
    /// The member the org's new leads go to, whoever adds them; `None` for whoever adds them.
    pub default_owner_id: Option<String>,
    /// Whether the API answers for Publora itself (src/mock.rs), for developing; only a local
    /// API honours it (lib.rs, `mocks_allowed`).
    pub mock_publora: bool,
}

impl Default for OrgSettings {
    /// A new org's: a $1.00 run budget, each lead's latest 2 posts and no comments, the automatic
    /// runs on, no level described, and each new lead its adder's.
    fn default() -> Self {
        Self {
            run_budget_cents: DEFAULT_RUN_BUDGET_CENTS,
            posts_per_lead: DEFAULT_POSTS_PER_LEAD,
            collect_comments: false,
            auto_run_since: Some(0),
            importance: ImportanceLevels::default(),
            default_owner_id: None,
            mock_publora: false,
        }
    }
}

/// A member's settings in an org, as they read them. Their instructions are their strategy's
/// (models/strategies.rs), answered beside these by src/settings.rs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberSettings {
    pub model: Model,
    pub effort: Effort,
    /// The most proposals of one lead that go out a day; `None` for no limit.
    pub daily_limit: Option<u32>,
    pub auto_react: bool,
    pub auto_repost: bool,
    /// On by default: the app always scheduled.
    pub scheduling: bool,
    pub advanced: bool,
    pub publora_platform: Option<String>,
    /// The time zone their days (the daily limit's) are counted in, by its IANA name
    /// ("Africa/Cairo"); "UTC" until their desktop sets it.
    pub time_zone: String,
    /// The folders of their own the AI engine reads, each a path on one of their devices, read
    /// only there: `["/Users/jane/Notes", "C:\\Users\\jane\\Bio"]`; none by default.
    pub folders: Vec<String>,
}

impl MemberSettings {
    /// Their time zone, to pace in (`xsocial_core::pacing`): UTC for a name the API no longer
    /// knows, which only a newer IANA database than the Worker's could have let in.
    pub fn zone(&self) -> Tz {
        self.time_zone.parse().unwrap_or(Tz::UTC)
    }
}

impl Default for MemberSettings {
    /// A new member's: Sonnet at high effort, no limit, scheduling on, nothing on its own, in UTC.
    fn default() -> Self {
        Self {
            model: Model::default(),
            effort: Effort::default(),
            daily_limit: None,
            auto_react: false,
            auto_repost: false,
            scheduling: true,
            advanced: false,
            publora_platform: None,
            time_zone: UTC.to_string(),
            folders: Vec::new(),
        }
    }
}

/// The time zone a member is in until their desktop says: UTC.
const UTC: &str = "UTC";

/// One of the org's secrets, by its name in the table: the only names `org_secrets` holds, as
/// the API writes them (its CHECK gone since 0055). Publora keys are their own table's
/// (models/keys.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Secret {
    ApifyToken,
    /// The token the API reads the org's GitHub repositories with (src/github.rs).
    GithubToken,
}

impl Secret {
    pub fn as_str(self) -> &'static str {
        match self {
            Secret::ApifyToken => "apify-token",
            Secret::GithubToken => "github-token",
        }
    }
}

/// A secret as kept: sealed, and its hint.
#[derive(Debug, Deserialize)]
pub struct Sealed {
    pub sealed: String,
    pub hint: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrgRow {
    run_budget_cents: u32,
    posts_per_lead: u32,
    collect_comments: i64,
    auto_run_since: Option<i64>,
    importance_high: Option<String>,
    importance_medium: Option<String>,
    importance_low: Option<String>,
    default_owner_id: Option<String>,
    mock_publora: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MemberRow {
    model: Option<Model>,
    effort: Option<Effort>,
    daily_limit: Option<u32>,
    auto_react: i64,
    auto_repost: i64,
    scheduling: i64,
    advanced: i64,
    publora_platform: Option<String>,
    time_zone: Option<String>,
    /// A JSON array of paths, `["/Users/jane/Notes"]`; null for none.
    folders: Option<String>,
}

/// A flag as D1 takes it: 1 or 0.
fn flag(on: bool) -> D1Type<'static> {
    D1Type::Integer(i32::from(on))
}

/// A member's folders as kept: `["/Users/jane/Notes"]` → `Some("[\"/Users/jane/Notes\"]")`,
/// none → `None` (null), as the column's CHECK lets in.
fn folders_text(folders: &[String]) -> serde_json::Result<Option<String>> {
    if folders.is_empty() {
        return Ok(None);
    }
    serde_json::to_string(folders).map(Some)
}

/// A member's folders as read back: null → none; the JSON array → its paths.
fn folders_read(text: Option<&str>) -> serde_json::Result<Vec<String>> {
    text.map_or_else(|| Ok(Vec::new()), serde_json::from_str)
}

impl Settings<'_> {
    /// `org`'s settings: its defaults until one changes.
    pub async fn org(&self, org: &str) -> worker::Result<OrgSettings> {
        let row: Option<OrgRow> = self
            .db
            .statement(
                "SELECT run_budget_cents AS runBudgetCents, posts_per_lead AS postsPerLead,
                        collect_comments AS collectComments, auto_run_since AS autoRunSince, importance_high AS importanceHigh,
                        importance_medium AS importanceMedium, importance_low AS importanceLow,
                        default_owner_id AS defaultOwnerId, mock_publora AS mockPublora
                 FROM org_settings WHERE org_id = ?1",
                &[D1Type::Text(org)],
            )?
            .first(None)
            .await?;
        Ok(row.map_or_else(OrgSettings::default, |row| OrgSettings {
            run_budget_cents: row.run_budget_cents,
            posts_per_lead: row.posts_per_lead,
            collect_comments: row.collect_comments == 1,
            auto_run_since: row.auto_run_since,
            importance: ImportanceLevels {
                high: row.importance_high,
                medium: row.importance_medium,
                low: row.importance_low,
            },
            default_owner_id: row.default_owner_id,
            mock_publora: row.mock_publora == 1,
        }))
    }

    /// Saves `org`'s settings as `settings`, whole, at `now`.
    pub async fn set_org(&self, org: &str, settings: &OrgSettings, now: i64) -> worker::Result<()> {
        self.set_org_statement(org, settings, now)?.run().await?;
        Ok(())
    }

    /// [`Settings::set_org`] as a statement, for the caller's batch.
    pub fn set_org_statement(
        &self,
        org: &str,
        settings: &OrgSettings,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let since = settings.auto_run_since.map_or(D1Type::Null, ms);
        let importance = &settings.importance;
        self.db.statement(
            "INSERT INTO org_settings (org_id, run_budget_cents, posts_per_lead,
                                           collect_comments, auto_run_since, importance_high,
                                           importance_medium, importance_low, default_owner_id,
                                           mock_publora, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT (org_id) DO UPDATE SET
                     run_budget_cents = excluded.run_budget_cents,
                     posts_per_lead = excluded.posts_per_lead,
                     collect_comments = excluded.collect_comments,
                     auto_run_since = excluded.auto_run_since,
                     importance_high = excluded.importance_high,
                     importance_medium = excluded.importance_medium,
                     importance_low = excluded.importance_low,
                     default_owner_id = excluded.default_owner_id,
                     mock_publora = excluded.mock_publora,
                     updated_at = excluded.updated_at",
            &[
                D1Type::Text(org),
                D1Type::Integer(settings.run_budget_cents as i32),
                D1Type::Integer(settings.posts_per_lead as i32),
                flag(settings.collect_comments),
                since,
                optional(importance.high.as_deref()),
                optional(importance.medium.as_deref()),
                optional(importance.low.as_deref()),
                optional(settings.default_owner_id.as_deref()),
                flag(settings.mock_publora),
                ms(now),
            ],
        )
    }

    /// Whether `org`'s settings were ever changed, so an import fills them only while they are
    /// all still the defaults.
    pub async fn org_changed(&self, org: &str) -> worker::Result<bool> {
        self.exists(
            "SELECT 1 AS found FROM org_settings WHERE org_id = ?1",
            &[D1Type::Text(org)],
        )
        .await
    }

    /// Whether `member`'s settings in `org` were ever changed, likewise.
    pub async fn member_changed(&self, org: &str, member: &str) -> worker::Result<bool> {
        self.exists(
            "SELECT 1 AS found FROM member_settings WHERE org_id = ?1 AND member_id = ?2",
            &[D1Type::Text(org), D1Type::Text(member)],
        )
        .await
    }

    /// Whether `sql` finds a row.
    async fn exists(&self, sql: &str, values: &[D1Type<'_>]) -> worker::Result<bool> {
        let found: Option<serde_json::Value> = self.db.statement(sql, values)?.first(None).await?;
        Ok(found.is_some())
    }

    /// `member`'s settings in `org`: their defaults until one changes.
    pub async fn member(&self, org: &str, member: &str) -> worker::Result<MemberSettings> {
        let row: Option<MemberRow> = self
            .db
            .statement(
                "SELECT model, effort, daily_limit AS dailyLimit,
                        auto_react AS autoReact, auto_repost AS autoRepost, scheduling, advanced,
                        publora_platform AS publoraPlatform, time_zone AS timeZone, folders
                 FROM member_settings WHERE org_id = ?1 AND member_id = ?2",
                &[D1Type::Text(org), D1Type::Text(member)],
            )?
            .first(None)
            .await?;

        // No row until their first change: every setting its default.
        let Some(row) = row else {
            return Ok(MemberSettings::default());
        };

        // Their folders, from the JSON array the column's CHECK keeps there.
        let folders = folders_read(row.folders.as_deref())
            .map_err(|error| worker::Error::RustError(format!("folders: {error}")))?;
        Ok(MemberSettings {
            model: row.model.unwrap_or_default(),
            effort: row.effort.unwrap_or_default(),
            daily_limit: row.daily_limit,
            auto_react: row.auto_react == 1,
            auto_repost: row.auto_repost == 1,
            scheduling: row.scheduling == 1,
            advanced: row.advanced == 1,
            publora_platform: row.publora_platform,
            time_zone: row.time_zone.unwrap_or_else(|| UTC.to_string()),
            folders,
        })
    }

    /// Saves `member`'s settings in `org` as `settings`, whole, at `now`.
    pub async fn set_member(
        &self,
        org: &str,
        member: &str,
        settings: &MemberSettings,
        now: i64,
    ) -> worker::Result<()> {
        self.set_member_statement(org, member, settings, now)?
            .run()
            .await?;
        Ok(())
    }

    /// Saves `member`'s settings in `org`, as [`Settings::set_member`]; for the caller's batch.
    pub fn set_member_statement(
        &self,
        org: &str,
        member: &str,
        settings: &MemberSettings,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        // Their folders as the JSON array kept, or null for none.
        let folders = folders_text(&settings.folders)
            .map_err(|error| worker::Error::RustError(format!("folders: {error}")))?;

        self.db.statement(
            "INSERT INTO member_settings (org_id, member_id, model, effort,
                                              daily_limit, auto_react, auto_repost, scheduling,
                                              advanced, publora_platform, time_zone, folders,
                                              updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT (org_id, member_id) DO UPDATE SET
                     model = excluded.model,
                     effort = excluded.effort,
                     daily_limit = excluded.daily_limit,
                     auto_react = excluded.auto_react,
                     auto_repost = excluded.auto_repost,
                     scheduling = excluded.scheduling,
                     advanced = excluded.advanced,
                     publora_platform = excluded.publora_platform,
                     time_zone = excluded.time_zone,
                     folders = excluded.folders,
                     updated_at = excluded.updated_at",
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(settings.model.as_str()),
                D1Type::Text(settings.effort.as_str()),
                settings
                    .daily_limit
                    .map_or(D1Type::Null, |limit| D1Type::Integer(limit as i32)),
                flag(settings.auto_react),
                flag(settings.auto_repost),
                flag(settings.scheduling),
                flag(settings.advanced),
                optional(settings.publora_platform.as_deref()),
                D1Type::Text(&settings.time_zone),
                optional(folders.as_deref()),
                ms(now),
            ],
        )
    }

    /// `org`'s secret `secret`, sealed, with its hint; `None` until an admin sets it.
    pub async fn secret(&self, org: &str, secret: Secret) -> worker::Result<Option<Sealed>> {
        self.db
            .statement(
                "SELECT sealed, hint FROM org_secrets WHERE org_id = ?1 AND name = ?2",
                &[D1Type::Text(org), D1Type::Text(secret.as_str())],
            )?
            .first(None)
            .await
    }

    /// Keeps `sealed` as `org`'s secret `secret`, with its hint, set by `admin` at `now`; for the
    /// caller's batch.
    pub fn set_secret(
        &self,
        org: &str,
        secret: Secret,
        sealed: &str,
        hint: &str,
        admin: &str,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO org_secrets (org_id, name, sealed, hint, updated_by, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (org_id, name) DO UPDATE SET
                 sealed = excluded.sealed, hint = excluded.hint,
                 updated_by = excluded.updated_by, updated_at = excluded.updated_at",
            &[
                D1Type::Text(org),
                D1Type::Text(secret.as_str()),
                D1Type::Text(sealed),
                D1Type::Text(hint),
                D1Type::Text(admin),
                ms(now),
            ],
        )
    }

    /// Forgets `org`'s secret `secret`; for the caller's batch.
    pub fn clear_secret(&self, org: &str, secret: Secret) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "DELETE FROM org_secrets WHERE org_id = ?1 AND name = ?2",
            &[D1Type::Text(org), D1Type::Text(secret.as_str())],
        )
    }

    /// Forgets which Publora connection each of `org`'s members chose: a new Publora key may be
    /// another Publora account's, whose LinkedIn connections differ, as on the desktop. For the
    /// caller's batch.
    pub fn forget_platforms(&self, org: &str) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE member_settings SET publora_platform = NULL
             WHERE org_id = ?1 AND publora_platform IS NOT NULL",
            &[D1Type::Text(org)],
        )
    }
}
