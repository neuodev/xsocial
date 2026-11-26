//! The org's settings and the member's own, on the API (api/src/settings.rs), split as the org's
//! data is (docs/cloud.md, §2): the org's (its runs' budget, posts per lead, comments, automatic
//! runs, what each level of importance means), set by its admins, with its secrets only as hints;
//! and each member's (their instructions, model, limits, scheduling, Publora account, time zone,
//! and the paths of their folders the AI engine reads).

use serde::Deserialize;
use serde_json::{Value, json};
use xsocial_core::limits::PaceNow;
use xsocial_core::stages::rule::StageRule;

use crate::cloud::segment;
use crate::models::settings::{Effort, Engine, ImportanceLevels, Model};
use crate::remote::Remote;
use crate::state::Error;

/// The org's settings, as its members read them (`GET /settings`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrgSettings {
    /// What one run may spend on Apify, in US cents.
    pub run_budget_cents: u32,
    /// The most posts a run collects of one lead, its latest.
    pub posts_per_lead: u32,
    /// Whether runs collect the leads' comments as well as their posts.
    pub collect_comments: bool,
    /// When the automatic runs were last turned on (0 for always); `None` while they are off.
    pub auto_run_since: Option<i64>,
    pub importance: ImportanceLevels,
    /// The member the org's new leads go to, whoever adds them; `None` for whoever adds them.
    pub default_owner_id: Option<String>,
    /// Whether the API answers for Publora itself, for developing (api/src/mock.rs).
    pub mock_publora: bool,
    /// The stage settings: the six numbers the org's leads are given their stage by
    /// (docs/warm.md, §3); the defaults from an API that has none yet.
    #[serde(default)]
    pub stage_rule: StageRule,
    /// The secrets, only as hints: "apify_api_4b…NoP6", or `None` when not set.
    pub secrets: Hints,
}

/// The org's secrets' hints.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hints {
    pub apify_token: Option<String>,
    pub publora_key: Option<String>,
    /// `None` too from an API older than GitHub's access, which answers no such hint.
    #[serde(default)]
    pub github_token: Option<String>,
}

/// The member's own settings in the org (`GET /me/settings`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberSettings {
    pub instructions: Option<String>,
    pub model: Model,
    pub effort: Effort,
    /// The most proposals of one lead that go out a day; `None` for no limit.
    pub daily_limit: Option<u32>,
    pub auto_react: bool,
    pub auto_repost: bool,
    pub scheduling: bool,
    pub advanced: bool,
    pub publora_platform: Option<String>,
    /// Their time zone's IANA name, "Africa/Cairo", as their desktop last said.
    pub time_zone: String,
    /// The folders of their own the AI engine reads, each a path on one of their devices, read
    /// only there (src/knowledge.rs): `["/Users/jane/Notes", "C:\\Users\\jane\\Bio"]`.
    pub folders: Vec<String>,
    /// Their pace as it stands, learned from LinkedIn's limits (api/src/publisher.rs): paused
    /// until when, the gaps between two parts, the most a day; not a setting, only shown.
    pub pace: PaceNow,
}

impl MemberSettings {
    /// The model and the thinking level the AI engine answers the member with.
    pub fn engine(&self) -> Engine {
        Engine {
            model: self.model,
            effort: self.effort,
        }
    }
}

#[derive(Deserialize)]
struct Token {
    token: String,
}

#[derive(Deserialize)]
struct Hint {
    hint: String,
}

impl Remote {
    /// The org's settings.
    pub async fn org_settings(&self) -> Result<OrgSettings, Error> {
        self.get("/settings").await
    }

    /// Changes the org's settings named in `change` (admins only): `{"collectComments": true}`.
    pub async fn change_org_settings(&self, change: Value) -> Result<OrgSettings, Error> {
        self.put("/settings", change).await
    }

    /// The member's own settings.
    pub async fn member_settings(&self) -> Result<MemberSettings, Error> {
        self.get("/me/settings").await
    }

    /// Changes the member's own settings named in `change`; `null` clears one that can be:
    /// `{"dailyLimit": null}`.
    pub async fn change_member_settings(&self, change: Value) -> Result<MemberSettings, Error> {
        self.put("/me/settings", change).await
    }

    /// Sets the org's secret `name` ("apify-token", "publora-key" or "github-token") to `value`
    /// (admins only);
    /// its hint, "apify_api_4b…NoP6". A new Publora key forgets every member's account on it.
    pub async fn set_secret(&self, name: &str, value: &str) -> Result<String, Error> {
        let hint: Hint = self
            .put(
                &format!("/secrets/{}", segment(name)),
                json!({ "value": value }),
            )
            .await?;
        Ok(hint.hint)
    }

    /// Clears the org's secret `name` (admins only).
    pub async fn clear_secret(&self, name: &str) -> Result<(), Error> {
        self.removed(&format!("/secrets/{}", segment(name)))
            .await
            .map(|_| ())
    }

    /// The org's Apify token, whole, for a run or a research this desktop runs; `None` until an
    /// admin sets it.
    pub async fn apify_token(&self) -> Result<Option<String>, Error> {
        let token: Option<Token> = self.maybe("/secrets/apify-token").await?;
        Ok(token.map(|token| token.token))
    }
}
