//! Reads and saves an org's settings, its secrets, and each member's settings in it.
//!
//! Each org and each member has one row of settings, made the first time one of them changes.
//! Until then, every setting has its default value. The tables are created in
//! migrations/0008_settings.sql (the org's made anew in 0064_posts_per_lead.sql).
//!
//! The actions in src/settings.rs read a row, change it in Rust, and save it back whole. The
//! rules for what a value may be live in packages/core (`settings`): nothing here decides a
//! value, it only stores it.

use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::{Membership, OrgId, UserId};
use xsocial_core::settings::{
    DEFAULT_POSTS_PER_LEAD, DEFAULT_RUN_BUDGET_CENTS, Effort, ImportanceLevels, Model,
};
use xsocial_core::stages::rule::{ColdRule, StageRule, WarmRule};
use xsocial_core::visits::LinkedinPlan;

use super::{Db, ms, optional};

/// The queries on the settings tables, reached as `db.settings()`.
pub struct Settings<'a> {
    pub(super) db: &'a Db,
}

/// An org's settings, as its members read them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrgSettings {
    /// The most one run may spend on Apify, in US cents.
    pub run_budget_cents: u32,
    /// How many of each lead's latest posts a run collects.
    pub posts_per_lead: u32,
    /// Whether runs collect the leads' comments as well as their posts. Off by default: most
    /// leads rarely comment, and a comment costs as much to collect as a post.
    pub collect_comments: bool,
    /// When the automatic runs were last turned on, or 0 if they have always been on. `None`
    /// while they are off.
    pub auto_run_since: Option<i64>,
    /// What each level of importance means.
    pub importance: ImportanceLevels,
    /// The member every new lead goes to, whoever adds it. `None` gives each new lead to the
    /// member who added it.
    pub default_owner_id: Option<String>,
    /// Whether the API pretends to be Publora itself (src/mock.rs), for developing. Only a
    /// local API honours it (lib.rs, `mocks_allowed`).
    pub mock_publora: bool,
    /// The stage settings: the six numbers the org's leads are given their stage by
    /// (docs/warm.md, §3), stored as the `stage_lead_…` columns.
    pub stage_rule: StageRule,
}

impl Default for OrgSettings {
    /// Returns a new org's settings: a $1.00 run budget, each lead's latest 2 posts and no
    /// comments, the automatic runs on, no level of importance described, each new lead going
    /// to the member who added it, and the default stage settings.
    fn default() -> Self {
        Self {
            run_budget_cents: DEFAULT_RUN_BUDGET_CENTS,
            posts_per_lead: DEFAULT_POSTS_PER_LEAD,
            collect_comments: false,
            auto_run_since: Some(0),
            importance: ImportanceLevels::default(),
            default_owner_id: None,
            mock_publora: false,
            stage_rule: StageRule::DEFAULT,
        }
    }
}

/// A member's settings in an org, as they read them. Their instructions belong to their
/// strategy (models/strategies.rs), and src/settings.rs answers them beside these.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberSettings {
    /// The Claude model their desktop's AI engine runs.
    pub model: Model,
    /// How much the AI engine thinks before it answers.
    pub effort: Effort,
    /// The most proposals of one lead that go out in a day. `None` for no limit.
    pub daily_limit: Option<u32>,
    /// Whether the app reacts on its own when Claude suggests a reaction.
    pub auto_react: bool,
    /// Whether the app reposts on its own when Claude suggests a repost.
    pub auto_repost: bool,
    /// Whether the app sends engagements to LinkedIn through Publora. On by default, because
    /// the app always did.
    pub scheduling: bool,
    /// Whether the window shows its advanced views.
    pub advanced: bool,
    /// Which of the org's Publora connections is theirs, such as "linkedin-Tz9W5i6ZYG".
    pub publora_platform: Option<String>,
    /// The time zone their days are counted in (for the daily limit), by its IANA name, such
    /// as "Africa/Cairo". "UTC" until their desktop sets it.
    pub time_zone: String,
    /// Their own folders the AI engine reads, each a path on one of their devices and read
    /// only there, such as `["/Users/jane/Notes", "C:\\Users\\jane\\Bio"]`. None by default.
    pub folders: Vec<String>,
    /// Their LinkedIn subscription, which sets the limits their visits are weighed against
    /// (docs/visits.md, §3). `None` until they pick one, which weighs them as `free`.
    pub linkedin_plan: Option<LinkedinPlan>,
}

impl MemberSettings {
    /// Parses their time zone, for pacing what they send (`xsocial_core::pacing`).
    ///
    /// Falls back to UTC for a name the API doesn't know. That can only happen if a newer time
    /// zone database than the Worker's let the name in.
    pub fn parse_zone(&self) -> Tz {
        self.time_zone.parse().unwrap_or(Tz::UTC)
    }
}

impl Default for MemberSettings {
    /// Returns a new member's settings: Sonnet at high effort, no daily limit, scheduling on,
    /// nothing done on its own, the UTC time zone, and no LinkedIn plan picked yet.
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
            linkedin_plan: None,
        }
    }
}

/// The time zone a member is in until their desktop sets theirs.
const UTC: &str = "UTC";

/// One of the org's secrets, by the name it is stored under in `org_secrets`. These are the
/// only names the API writes there (the table's CHECK is gone since 0055). Publora keys have a
/// table of their own (models/keys.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Secret {
    /// The token the desktop runs Apify with.
    ApifyToken,
    /// The token the API reads the org's GitHub repositories with (src/github.rs).
    GithubToken,
}

impl Secret {
    /// Returns the name the secret is stored under: `Secret::ApifyToken` → "apify-token".
    pub fn as_str(self) -> &'static str {
        match self {
            Secret::ApifyToken => "apify-token",
            Secret::GithubToken => "github-token",
        }
    }
}

/// A secret as it is stored: encrypted, with a hint of what it is.
#[derive(Debug, Deserialize)]
pub struct Sealed {
    /// The secret, encrypted (src/cipher.rs).
    pub sealed: String,
    /// Its first 12 and last 4 characters, with the middle hidden, so an admin can tell which
    /// secret is saved without seeing it.
    pub hint: String,
}

/// A secret to save with [`Settings::prepare_set_secret`].
pub struct SecretToSave<'a> {
    pub secret: Secret,
    /// The secret's value, already encrypted (src/cipher.rs).
    pub sealed: &'a str,
    /// What the secret's hint shows: its first 12 and last 4 characters.
    pub hint: &'a str,
    /// The admin saving it.
    pub admin: &'a UserId,
}

/// An `org_settings` row as D1 returns it, before it becomes [`OrgSettings`].
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrgRow {
    run_budget_cents: u32,
    posts_per_lead: u32,
    /// 1 for on, 0 for off.
    collect_comments: i64,
    auto_run_since: Option<i64>,
    importance_high: Option<String>,
    importance_medium: Option<String>,
    importance_low: Option<String>,
    default_owner_id: Option<String>,
    /// 1 for on, 0 for off.
    mock_publora: i64,
    /// The stage settings, each column `stage_lead_…`.
    stage_lead_warm_window_days: u32,
    stage_lead_warm_signals: u32,
    stage_lead_warm_comments: u32,
    stage_lead_cold_comments: u32,
    stage_lead_cold_silence_days: u32,
    stage_lead_invite_days: u32,
}

impl OrgRow {
    /// Reads the stage settings from the row's six `stage_lead_…` columns.
    fn read_stage_rule(&self) -> StageRule {
        StageRule {
            warm: WarmRule {
                window_days: self.stage_lead_warm_window_days,
                signals: self.stage_lead_warm_signals,
                comments: self.stage_lead_warm_comments,
            },
            cold: ColdRule {
                comments: self.stage_lead_cold_comments,
                silence_days: self.stage_lead_cold_silence_days,
            },
            invite_days: self.stage_lead_invite_days,
        }
    }
}

/// A `member_settings` row as D1 returns it, before it becomes [`MemberSettings`].
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MemberRow {
    /// Null for the default model.
    model: Option<Model>,
    /// Null for the default effort.
    effort: Option<Effort>,
    daily_limit: Option<u32>,
    /// Each flag is 1 for on, 0 for off.
    auto_react: i64,
    auto_repost: i64,
    scheduling: i64,
    advanced: i64,
    publora_platform: Option<String>,
    /// Null until their desktop sets it.
    time_zone: Option<String>,
    /// A JSON array of paths, such as `["/Users/jane/Notes"]`, or null for none.
    folders: Option<String>,
    /// Null until they pick a plan.
    linkedin_plan: Option<LinkedinPlan>,
}

/// Turns an on/off setting into the value D1 stores for it: `true` → 1, `false` → 0.
fn bind_flag(on: bool) -> D1Type<'static> {
    D1Type::Integer(i32::from(on))
}

/// Turns a member's folders into the text stored for them: a JSON array, or `None` (stored as
/// null) when there are none.
///
/// `["/Users/jane/Notes"]` → `Some("[\"/Users/jane/Notes\"]")`, and `[]` → `None`.
fn encode_folders(folders: &[String]) -> serde_json::Result<Option<String>> {
    if folders.is_empty() {
        return Ok(None);
    }
    serde_json::to_string(folders).map(Some)
}

/// Turns the stored text back into a member's folders: null → no folders, and the JSON array →
/// its paths.
fn decode_folders(stored_folders: Option<&str>) -> serde_json::Result<Vec<String>> {
    stored_folders.map_or_else(|| Ok(Vec::new()), serde_json::from_str)
}

impl Settings<'_> {
    /// Reads `org`'s settings. Until one of them changes, it has no row, and every setting has
    /// its default.
    pub async fn read_org(&self, org: &OrgId) -> worker::Result<OrgSettings> {
        let org_row: Option<OrgRow> = self
            .db
            .statement(
                "SELECT run_budget_cents AS runBudgetCents, posts_per_lead AS postsPerLead,
                        collect_comments AS collectComments, auto_run_since AS autoRunSince,
                        importance_high AS importanceHigh, importance_medium AS importanceMedium,
                        importance_low AS importanceLow, default_owner_id AS defaultOwnerId,
                        mock_publora AS mockPublora,
                        stage_lead_warm_window_days AS stageLeadWarmWindowDays,
                        stage_lead_warm_signals AS stageLeadWarmSignals,
                        stage_lead_warm_comments AS stageLeadWarmComments,
                        stage_lead_cold_comments AS stageLeadColdComments,
                        stage_lead_cold_silence_days AS stageLeadColdSilenceDays,
                        stage_lead_invite_days AS stageLeadInviteDays
                 FROM org_settings WHERE org_id = ?1",
                &[D1Type::Text(org.as_str())],
            )?
            .first(None)
            .await?;
        Ok(org_row.map_or_else(OrgSettings::default, |org_row| {
            let stage_rule = org_row.read_stage_rule();
            OrgSettings {
                run_budget_cents: org_row.run_budget_cents,
                posts_per_lead: org_row.posts_per_lead,
                collect_comments: org_row.collect_comments == 1,
                auto_run_since: org_row.auto_run_since,
                importance: ImportanceLevels {
                    high: org_row.importance_high,
                    medium: org_row.importance_medium,
                    low: org_row.importance_low,
                },
                default_owner_id: org_row.default_owner_id,
                mock_publora: org_row.mock_publora == 1,
                stage_rule,
            }
        }))
    }

    /// Saves all of `org`'s settings as `settings`, changed at `now`.
    pub async fn set_org(
        &self,
        org: &OrgId,
        settings: &OrgSettings,
        now: i64,
    ) -> worker::Result<()> {
        self.prepare_set_org(org, settings, now)?.run().await?;
        Ok(())
    }

    /// Prepares the statement [`Settings::set_org`] runs, for the caller to run in a batch with
    /// others.
    pub fn prepare_set_org(
        &self,
        org: &OrgId,
        settings: &OrgSettings,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        let auto_run_since = settings.auto_run_since.map_or(D1Type::Null, ms);
        let importance = &settings.importance;
        let stage_rule = &settings.stage_rule;
        // Each of the stage settings as D1 takes a whole number: none is over 365
        // (`check_stage_rule`), so the conversion never fails.
        let bind_count = |count: u32| D1Type::Integer(i32::try_from(count).unwrap_or(i32::MAX));
        self.db.statement(
            "INSERT INTO org_settings (org_id, run_budget_cents, posts_per_lead,
                                       collect_comments, auto_run_since, importance_high,
                                       importance_medium, importance_low, default_owner_id,
                                       mock_publora, stage_lead_warm_window_days,
                                       stage_lead_warm_signals, stage_lead_warm_comments,
                                       stage_lead_cold_comments, stage_lead_cold_silence_days,
                                       stage_lead_invite_days, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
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
                 stage_lead_warm_window_days = excluded.stage_lead_warm_window_days,
                 stage_lead_warm_signals = excluded.stage_lead_warm_signals,
                 stage_lead_warm_comments = excluded.stage_lead_warm_comments,
                 stage_lead_cold_comments = excluded.stage_lead_cold_comments,
                 stage_lead_cold_silence_days = excluded.stage_lead_cold_silence_days,
                 stage_lead_invite_days = excluded.stage_lead_invite_days,
                 updated_at = excluded.updated_at",
            &[
                D1Type::Text(org.as_str()),
                D1Type::Integer(settings.run_budget_cents as i32),
                D1Type::Integer(settings.posts_per_lead as i32),
                bind_flag(settings.collect_comments),
                auto_run_since,
                optional(importance.high.as_deref()),
                optional(importance.medium.as_deref()),
                optional(importance.low.as_deref()),
                optional(settings.default_owner_id.as_deref()),
                bind_flag(settings.mock_publora),
                bind_count(stage_rule.warm.window_days),
                bind_count(stage_rule.warm.signals),
                bind_count(stage_rule.warm.comments),
                bind_count(stage_rule.cold.comments),
                bind_count(stage_rule.cold.silence_days),
                bind_count(stage_rule.invite_days),
                ms(now),
            ],
        )
    }

    /// Checks whether `org`'s settings were ever changed. An import fills them in only while
    /// they are all still the defaults.
    pub async fn was_org_changed(&self, org: &OrgId) -> worker::Result<bool> {
        self.has_row(
            "SELECT 1 AS found FROM org_settings WHERE org_id = ?1",
            &[D1Type::Text(org.as_str())],
        )
        .await
    }

    /// Checks whether the settings of `membership`'s member in its org were ever changed, for
    /// the same reason.
    pub async fn was_member_changed(&self, membership: &Membership) -> worker::Result<bool> {
        self.has_row(
            "SELECT 1 AS found FROM member_settings WHERE org_id = ?1 AND member_id = ?2",
            &[
                D1Type::Text(membership.org.as_str()),
                D1Type::Text(membership.member.as_str()),
            ],
        )
        .await
    }

    /// Checks whether `sql` finds at least one row.
    async fn has_row(&self, sql: &str, values: &[D1Type<'_>]) -> worker::Result<bool> {
        let first_row: Option<serde_json::Value> =
            self.db.statement(sql, values)?.first(None).await?;
        Ok(first_row.is_some())
    }

    /// Reads the settings of `membership`'s member in its org. Until one of them changes, they
    /// have no row, and every setting has its default.
    pub async fn read_member(&self, membership: &Membership) -> worker::Result<MemberSettings> {
        let member_row: Option<MemberRow> = self
            .db
            .statement(
                "SELECT model, effort, daily_limit AS dailyLimit,
                        auto_react AS autoReact, auto_repost AS autoRepost, scheduling, advanced,
                        publora_platform AS publoraPlatform, time_zone AS timeZone, folders,
                        linkedin_plan AS linkedinPlan
                 FROM member_settings WHERE org_id = ?1 AND member_id = ?2",
                &[
                    D1Type::Text(membership.org.as_str()),
                    D1Type::Text(membership.member.as_str()),
                ],
            )?
            .first(None)
            .await?;

        // No row yet means they never changed a setting: every one has its default.
        let Some(member_row) = member_row else {
            return Ok(MemberSettings::default());
        };

        // Their folders, from the JSON array stored for them.
        let folders = decode_folders(member_row.folders.as_deref())
            .map_err(|error| worker::Error::RustError(format!("folders: {error}")))?;
        Ok(MemberSettings {
            model: member_row.model.unwrap_or_default(),
            effort: member_row.effort.unwrap_or_default(),
            daily_limit: member_row.daily_limit,
            auto_react: member_row.auto_react == 1,
            auto_repost: member_row.auto_repost == 1,
            scheduling: member_row.scheduling == 1,
            advanced: member_row.advanced == 1,
            publora_platform: member_row.publora_platform,
            time_zone: member_row.time_zone.unwrap_or_else(|| UTC.to_string()),
            folders,
            linkedin_plan: member_row.linkedin_plan,
        })
    }

    /// Saves all the settings of `membership`'s member in its org as `settings`, changed at
    /// `now`.
    pub async fn set_member(
        &self,
        membership: &Membership,
        settings: &MemberSettings,
        now: i64,
    ) -> worker::Result<()> {
        self.prepare_set_member(membership, settings, now)?
            .run()
            .await?;
        Ok(())
    }

    /// Prepares the statement [`Settings::set_member`] runs, for the caller to run in a batch
    /// with others.
    pub fn prepare_set_member(
        &self,
        membership: &Membership,
        settings: &MemberSettings,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        // Their folders as the JSON array stored, or null for none.
        let encoded_folders = encode_folders(&settings.folders)
            .map_err(|error| worker::Error::RustError(format!("folders: {error}")))?;

        self.db.statement(
            "INSERT INTO member_settings (org_id, member_id, model, effort,
                                          daily_limit, auto_react, auto_repost, scheduling,
                                          advanced, publora_platform, time_zone, folders,
                                          linkedin_plan, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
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
                 linkedin_plan = excluded.linkedin_plan,
                 updated_at = excluded.updated_at",
            &[
                D1Type::Text(membership.org.as_str()),
                D1Type::Text(membership.member.as_str()),
                D1Type::Text(settings.model.as_str()),
                D1Type::Text(settings.effort.as_str()),
                settings
                    .daily_limit
                    .map_or(D1Type::Null, |limit| D1Type::Integer(limit as i32)),
                bind_flag(settings.auto_react),
                bind_flag(settings.auto_repost),
                bind_flag(settings.scheduling),
                bind_flag(settings.advanced),
                optional(settings.publora_platform.as_deref()),
                D1Type::Text(&settings.time_zone),
                optional(encoded_folders.as_deref()),
                optional(settings.linkedin_plan.map(LinkedinPlan::as_str)),
                ms(now),
            ],
        )
    }

    /// Reads `org`'s secret `secret`, encrypted, with its hint. `None` until an admin sets it.
    pub async fn read_secret(&self, org: &OrgId, secret: Secret) -> worker::Result<Option<Sealed>> {
        self.db
            .statement(
                "SELECT sealed, hint FROM org_secrets WHERE org_id = ?1 AND name = ?2",
                &[D1Type::Text(org.as_str()), D1Type::Text(secret.as_str())],
            )?
            .first(None)
            .await
    }

    /// Prepares the statement that saves `secret_to_save` as one of `org`'s secrets, at `now`,
    /// replacing the value it had, for the caller to run in a batch with others.
    pub fn prepare_set_secret(
        &self,
        org: &OrgId,
        secret_to_save: &SecretToSave,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO org_secrets (org_id, name, sealed, hint, updated_by, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (org_id, name) DO UPDATE SET
                 sealed = excluded.sealed, hint = excluded.hint,
                 updated_by = excluded.updated_by, updated_at = excluded.updated_at",
            &[
                D1Type::Text(org.as_str()),
                D1Type::Text(secret_to_save.secret.as_str()),
                D1Type::Text(secret_to_save.sealed),
                D1Type::Text(secret_to_save.hint),
                D1Type::Text(secret_to_save.admin.as_str()),
                ms(now),
            ],
        )
    }

    /// Prepares the statement that deletes `org`'s secret `secret`, for the caller to run in a
    /// batch with others.
    pub fn prepare_clear_secret(
        &self,
        org: &OrgId,
        secret: Secret,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "DELETE FROM org_secrets WHERE org_id = ?1 AND name = ?2",
            &[D1Type::Text(org.as_str()), D1Type::Text(secret.as_str())],
        )
    }

    /// Prepares the statement that forgets which Publora connection each of `org`'s members
    /// chose, for the caller to run in a batch with others.
    ///
    /// This runs when the org gets a new Publora key: the key may belong to another Publora
    /// account, whose LinkedIn connections are different. The desktop does the same.
    pub fn prepare_forget_platforms(&self, org: &OrgId) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE member_settings SET publora_platform = NULL
             WHERE org_id = ?1 AND publora_platform IS NOT NULL",
            &[D1Type::Text(org.as_str())],
        )
    }
}
