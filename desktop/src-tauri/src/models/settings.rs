//! App settings, one row per key. Each setting has its own typed getter and setter, so callers
//! never handle the raw key or its text value.

use rusqlite::{OptionalExtension, params};

use crate::db::Database;
use crate::models::activities::Importance;
use crate::models::text_enum;

/// A setting's key in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    ApifyToken,
    LaunchAtLogin,
    PubloraKey,
    PubloraPlatform,
    Instructions,
    CollectComments,
    AutoReact,
    AutoRepost,
    Advanced,
    AutoRun,
    DailyLimit,
    Scheduling,
    Model,
    Effort,
    ImportanceHigh,
    ImportanceMedium,
    ImportanceLow,
    RunBudget,
}

text_enum!(Setting {
    ApifyToken => "apify-token",
    LaunchAtLogin => "launch-at-login",
    PubloraKey => "publora-key",
    PubloraPlatform => "publora-platform",
    Instructions => "instructions",
    CollectComments => "collect-comments",
    AutoReact => "auto-react",
    AutoRepost => "auto-repost",
    Advanced => "advanced",
    AutoRun => "auto-run",
    DailyLimit => "daily-limit",
    Scheduling => "scheduling",
    Model => "model",
    Effort => "effort",
    ImportanceHigh => "importance-high",
    ImportanceMedium => "importance-medium",
    ImportanceLow => "importance-low",
    RunBudget => "run-budget",
});

// The setting holding what a level of importance means.
fn importance_key(level: Importance) -> Setting {
    match level {
        Importance::High => Setting::ImportanceHigh,
        Importance::Medium => Setting::ImportanceMedium,
        Importance::Low => Setting::ImportanceLow,
    }
}

// What the settings' values are and the rules they are checked by, shared with the API
// (packages/core): the Claude model the AI engine answers with and how much it thinks, what each
// level of importance means, the run budget's and the daily limit's bounds, and a secret's hint.
pub use xsocial_core::settings::{
    DEFAULT_RUN_BUDGET_CENTS, Effort, ImportanceLevels, Model, check_apify_token,
    check_daily_limit, check_run_budget, hint,
};

/// The model and the thinking level every run of the AI engine uses: the proposals it writes
/// and the agent's chats alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Engine {
    pub model: Model,
    pub effort: Effort,
}

pub struct Settings<'a> {
    db: &'a Database,
}

impl<'a> Settings<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// The Apify API token the monitor runs actors with; `None` until one is saved.
    pub fn apify_token(&self) -> rusqlite::Result<Option<String>> {
        self.get(Setting::ApifyToken)
    }

    /// Saves the Apify API token, trimmed; an empty one clears it. Check it first with
    /// [`check_apify_token`].
    pub fn set_apify_token(&self, token: &str) -> rusqlite::Result<()> {
        match token.trim() {
            "" => self.clear(Setting::ApifyToken),
            token => self.set(Setting::ApifyToken, token),
        }
    }

    /// The saved Apify token with its middle hidden, so the user can tell which token is saved
    /// without it ever leaving the native side in full; `None` until one is saved. See [`hint`].
    pub fn apify_token_hint(&self) -> rusqlite::Result<Option<String>> {
        Ok(self.apify_token()?.as_deref().map(hint))
    }

    /// Whether the app starts when the user logs in, so the 8am and 1pm runs happen without
    /// opening it. On until turned off.
    pub fn launch_at_login(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::LaunchAtLogin)?.as_deref() != Some("false"))
    }

    pub fn set_launch_at_login(&self, enabled: bool) -> rusqlite::Result<()> {
        self.set(
            Setting::LaunchAtLogin,
            if enabled { "true" } else { "false" },
        )
    }

    /// The Publora API key approved comments are published with; `None` until one is saved.
    pub fn publora_key(&self) -> rusqlite::Result<Option<String>> {
        self.get(Setting::PubloraKey)
    }

    /// Saves the Publora API key, trimmed; an empty one clears it. A new key may belong to
    /// another Publora account, whose LinkedIn connections differ, so the chosen connection is
    /// cleared with it, for the user to choose again.
    pub fn set_publora_key(&self, key: &str) -> rusqlite::Result<()> {
        self.clear(Setting::PubloraPlatform)?;
        match key.trim() {
            "" => self.clear(Setting::PubloraKey),
            key => self.set(Setting::PubloraKey, key),
        }
    }

    /// The saved Publora key with its middle hidden, like [`apify_token_hint`](Self::apify_token_hint).
    pub fn publora_key_hint(&self) -> rusqlite::Result<Option<String>> {
        Ok(self.publora_key()?.as_deref().map(hint))
    }

    /// The LinkedIn connection to comment as: its id in Publora, "linkedin-Tz9W5i6ZYG"; `None`
    /// until the user chooses one.
    pub fn publora_platform(&self) -> rusqlite::Result<Option<String>> {
        self.get(Setting::PubloraPlatform)
    }

    pub fn set_publora_platform(&self, platform_id: &str) -> rusqlite::Result<()> {
        self.set(Setting::PubloraPlatform, platform_id.trim())
    }

    /// The user's instructions, followed in everything the AI engine writes for them; `None`
    /// until they write some.
    pub fn instructions(&self) -> rusqlite::Result<Option<String>> {
        self.get(Setting::Instructions)
    }

    /// Saves the user's instructions, trimmed; empty ones clear them.
    pub fn set_instructions(&self, text: &str) -> rusqlite::Result<()> {
        match text.trim() {
            "" => self.clear(Setting::Instructions),
            text => self.set(Setting::Instructions, text),
        }
    }

    /// Whether runs collect the leads' comments as well as their posts. Off until turned on:
    /// most leads rarely comment, and comments cost as much per item as posts.
    pub fn collect_comments(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::CollectComments)?.as_deref() == Some("true"))
    }

    pub fn set_collect_comments(&self, enabled: bool) -> rusqlite::Result<()> {
        self.set(
            Setting::CollectComments,
            if enabled { "true" } else { "false" },
        )
    }

    /// Whether the app reacts on its own to the posts Xsocial suggests reacting to, with the
    /// reaction it suggests, paced like the comments. Off until turned on: it acts on LinkedIn
    /// without the user looking first.
    pub fn auto_react(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::AutoReact)?.as_deref() == Some("true"))
    }

    pub fn set_auto_react(&self, enabled: bool) -> rusqlite::Result<()> {
        self.set(Setting::AutoReact, if enabled { "true" } else { "false" })
    }

    /// Whether the app reposts on its own the posts Xsocial suggests reposting, paced like the
    /// comments. Off until turned on, as [`Self::auto_react`] is.
    pub fn auto_repost(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::AutoRepost)?.as_deref() == Some("true"))
    }

    pub fn set_auto_repost(&self, enabled: bool) -> rusqlite::Result<()> {
        self.set(Setting::AutoRepost, if enabled { "true" } else { "false" })
    }

    /// Whether the window shows its advanced views, such as what Claude was given and did for
    /// each proposal. Off until turned on: they are for looking under the hood.
    pub fn advanced(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::Advanced)?.as_deref() == Some("true"))
    }

    pub fn set_advanced(&self, enabled: bool) -> rusqlite::Result<()> {
        self.set(Setting::Advanced, if enabled { "true" } else { "false" })
    }

    /// Whether the app makes things on LinkedIn through Publora: the paced queue, "Post now" and
    /// the reactions and reposts made at once or on their own. On until turned off, as the app
    /// always scheduled; off, the user engages by hand on LinkedIn instead, and what is queued
    /// waits until it is turned back on.
    pub fn scheduling(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::Scheduling)?.as_deref() != Some("false"))
    }

    pub fn set_scheduling(&self, enabled: bool) -> rusqlite::Result<()> {
        self.set(Setting::Scheduling, if enabled { "true" } else { "false" })
    }

    /// When the automatic runs (8am and 1pm) were last turned on, in milliseconds; `None` while
    /// they are off. On until turned off, as since forever (0): the app has always run them.
    /// Stored as `"off"`, or the time they were turned on.
    ///
    /// | stored            | read           |
    /// | ----------------- | -------------- |
    /// | nothing           | `Some(0)`      |
    /// | `"off"`           | `None`         |
    /// | `"1791450000000"` | `Some(1791450000000)` |
    /// | anything else     | `Some(0)`, on, as before the setting existed |
    pub fn auto_run(&self) -> rusqlite::Result<Option<i64>> {
        let stored = self.get(Setting::AutoRun)?;
        if stored.as_deref() == Some("off") {
            return Ok(None);
        }
        Ok(Some(
            stored.and_then(|since| since.parse().ok()).unwrap_or(0),
        ))
    }

    /// Turns the automatic runs on, as of `now`, so a slot that passed while they were off is
    /// not run (schedule::covers); or off.
    pub fn set_auto_run(&self, enabled: bool, now: i64) -> rusqlite::Result<()> {
        if !enabled {
            return self.set(Setting::AutoRun, "off");
        }
        self.set(Setting::AutoRun, &now.to_string())
    }

    /// The most proposals of one lead that go out on LinkedIn a day, through the queue
    /// (src/pacing.rs, `slot`); `None`, the default, for no limit. A proposal counts on each
    /// day one of its parts (its reaction, repost or comment) is due or made. "Post now" is not
    /// held to it. A saved value that is not a number reads as no limit.
    ///
    /// | stored    | read      |
    /// | --------- | --------- |
    /// | nothing   | `None`    |
    /// | `"3"`     | `Some(3)` |
    /// | `"x"`     | `None`    |
    pub fn daily_limit(&self) -> rusqlite::Result<Option<u32>> {
        Ok(self
            .get(Setting::DailyLimit)?
            .and_then(|value| value.parse().ok()))
    }

    /// Saves the daily limit, or removes it (`None`); the caller checks it is within 1 and
    /// [`MAX_DAILY_LIMIT`] ([`check_daily_limit`]).
    pub fn set_daily_limit(&self, limit: Option<u32>) -> rusqlite::Result<()> {
        match limit {
            Some(limit) => self.set(Setting::DailyLimit, &limit.to_string()),
            None => self.clear(Setting::DailyLimit),
        }
    }

    /// What one run may spend on Apify, in US cents: [`DEFAULT_RUN_BUDGET_CENTS`] until the user
    /// sets one. Each run, scheduled or manual, starts with all of it. The table's CHECK keeps a
    /// saved value digits only; one too large for a number reads as the default.
    ///
    /// | stored  | read  |
    /// | ------- | ----- |
    /// | nothing | 100   |
    /// | `"350"` | 350   |
    pub fn run_budget_cents(&self) -> rusqlite::Result<u32> {
        let saved = self.get(Setting::RunBudget)?;
        Ok(saved
            .and_then(|value| value.parse().ok())
            .unwrap_or(DEFAULT_RUN_BUDGET_CENTS))
    }

    /// Saves the run budget, in cents; the caller checks it is within [`MIN_RUN_BUDGET_CENTS`]
    /// and [`MAX_RUN_BUDGET_CENTS`] ([`check_run_budget`]).
    pub fn set_run_budget_cents(&self, cents: u32) -> rusqlite::Result<()> {
        self.set(Setting::RunBudget, &cents.to_string())
    }

    /// The model and thinking level the AI engine runs with: Sonnet 5.5 and high until the user
    /// picks others. The table's CHECKs keep a saved value one of them.
    pub fn engine(&self) -> rusqlite::Result<Engine> {
        let connection = self.db.connection();
        let mut statement = connection.prepare("SELECT value FROM settings WHERE key = ?1")?;
        let model: Option<Model> = statement
            .query_row([Setting::Model], |row| row.get(0))
            .optional()?;
        let effort: Option<Effort> = statement
            .query_row([Setting::Effort], |row| row.get(0))
            .optional()?;
        Ok(Engine {
            model: model.unwrap_or_default(),
            effort: effort.unwrap_or_default(),
        })
    }

    pub fn set_model(&self, model: Model) -> rusqlite::Result<()> {
        self.set(Setting::Model, model.as_str())
    }

    pub fn set_effort(&self, effort: Effort) -> rusqlite::Result<()> {
        self.set(Setting::Effort, effort.as_str())
    }

    /// What the user said each level of importance means; every level `None` until they
    /// describe some.
    pub fn importance_levels(&self) -> rusqlite::Result<ImportanceLevels> {
        Ok(ImportanceLevels {
            high: self.get(importance_key(Importance::High))?,
            medium: self.get(importance_key(Importance::Medium))?,
            low: self.get(importance_key(Importance::Low))?,
        })
    }

    /// Saves what each level of importance means, all three at once, each trimmed; an empty or
    /// missing one clears that level's.
    pub fn set_importance_levels(&self, levels: &ImportanceLevels) -> rusqlite::Result<()> {
        for level in Importance::ALL {
            let key = importance_key(level);
            match levels.of(level).map(str::trim) {
                None | Some("") => self.clear(key)?,
                Some(text) => self.set(key, text)?,
            }
        }
        Ok(())
    }

    fn get(&self, key: Setting) -> rusqlite::Result<Option<String>> {
        self.db
            .connection()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
    }

    fn set(&self, key: Setting, value: &str) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    fn clear(&self, key: Setting) -> rusqlite::Result<()> {
        self.db
            .connection()
            .execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::check_daily_limit;
    use crate::db::Database;

    // Nothing described at first; saved trimmed, all three at once; a blank one clears its own.
    #[test]
    fn saves_what_each_level_of_importance_means() {
        use super::ImportanceLevels;
        use crate::models::activities::Importance;

        let db = Database::open_in_memory().unwrap();
        let levels = db.settings().importance_levels().unwrap();
        assert_eq!(levels, ImportanceLevels::default());

        db.settings()
            .set_importance_levels(&ImportanceLevels {
                high: Some("  A lead's launch. ".to_string()),
                medium: None,
                low: Some("Job posts.".to_string()),
            })
            .unwrap();
        let levels = db.settings().importance_levels().unwrap();
        assert_eq!(levels.of(Importance::High), Some("A lead's launch."));
        assert_eq!(levels.of(Importance::Medium), None);
        assert_eq!(levels.of(Importance::Low), Some("Job posts."));

        db.settings()
            .set_importance_levels(&ImportanceLevels {
                high: Some("A lead's launch.".to_string()),
                medium: None,
                low: Some("   ".to_string()),
            })
            .unwrap();
        let levels = db.settings().importance_levels().unwrap();
        assert_eq!(levels.of(Importance::Low), None);
        assert_eq!(levels.of(Importance::High), Some("A lead's launch."));
    }

    // Sonnet 5.5, thinking hard, until the user picks others; each is saved on its own.
    #[test]
    fn runs_the_engine_as_the_user_picked_it() {
        use super::{Effort, Engine, Model};

        let db = Database::open_in_memory().unwrap();
        let engine = db.settings().engine().unwrap();
        assert_eq!(
            engine,
            Engine {
                model: Model::Sonnet,
                effort: Effort::High,
            }
        );

        db.settings().set_model(Model::Opus).unwrap();
        assert_eq!(db.settings().engine().unwrap().model, Model::Opus);
        assert_eq!(db.settings().engine().unwrap().effort, Effort::High);

        db.settings().set_effort(Effort::Max).unwrap();
        assert_eq!(db.settings().engine().unwrap().effort, Effort::Max);
    }

    #[test]
    fn collects_comments_only_once_turned_on() {
        let db = Database::open_in_memory().unwrap();
        assert!(!db.settings().collect_comments().unwrap());

        db.settings().set_collect_comments(true).unwrap();
        assert!(db.settings().collect_comments().unwrap());

        db.settings().set_collect_comments(false).unwrap();
        assert!(!db.settings().collect_comments().unwrap());
    }

    #[test]
    fn reacts_and_reposts_on_its_own_only_once_each_is_turned_on() {
        let db = Database::open_in_memory().unwrap();
        assert!(!db.settings().auto_react().unwrap());
        assert!(!db.settings().auto_repost().unwrap());

        db.settings().set_auto_react(true).unwrap();
        assert!(db.settings().auto_react().unwrap());
        assert!(!db.settings().auto_repost().unwrap());

        db.settings().set_auto_repost(true).unwrap();
        db.settings().set_auto_react(false).unwrap();
        assert!(!db.settings().auto_react().unwrap());
        assert!(db.settings().auto_repost().unwrap());
    }

    #[test]
    fn runs_automatically_until_turned_off_and_from_when_turned_back_on() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.settings().auto_run().unwrap(), Some(0));

        db.settings().set_auto_run(false, 5_000).unwrap();
        assert_eq!(db.settings().auto_run().unwrap(), None);

        db.settings().set_auto_run(true, 9_000).unwrap();
        assert_eq!(db.settings().auto_run().unwrap(), Some(9_000));
    }

    #[test]
    fn shows_the_advanced_views_only_once_turned_on() {
        let db = Database::open_in_memory().unwrap();
        assert!(!db.settings().advanced().unwrap());

        db.settings().set_advanced(true).unwrap();
        assert!(db.settings().advanced().unwrap());
    }

    #[test]
    fn schedules_until_turned_off() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.settings().scheduling().unwrap());

        db.settings().set_scheduling(false).unwrap();
        assert!(!db.settings().scheduling().unwrap());

        db.settings().set_scheduling(true).unwrap();
        assert!(db.settings().scheduling().unwrap());
    }

    #[test]
    fn limits_proposals_per_lead_a_day_only_once_set() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.settings().daily_limit().unwrap(), None);

        db.settings().set_daily_limit(Some(3)).unwrap();
        assert_eq!(db.settings().daily_limit().unwrap(), Some(3));

        db.settings().set_daily_limit(None).unwrap();
        assert_eq!(db.settings().daily_limit().unwrap(), None);
        assert_eq!(check_daily_limit(1), None);
        assert_eq!(check_daily_limit(50), None);
        assert!(check_daily_limit(0).is_some());
        assert!(check_daily_limit(51).is_some());
    }

    #[test]
    fn hints_at_the_saved_apify_token_only() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.settings().apify_token_hint().unwrap(), None);

        db.settings()
            .set_apify_token("apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6")
            .unwrap();

        let shown = db.settings().apify_token_hint().unwrap();
        assert_eq!(shown.as_deref(), Some("apify_api_4b…NoP6"));
    }

    #[test]
    fn saves_and_clears_the_apify_token() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.settings().apify_token().unwrap(), None);

        db.settings().set_apify_token("  apify_api_123  ").unwrap();
        assert_eq!(
            db.settings().apify_token().unwrap().as_deref(),
            Some("apify_api_123")
        );

        db.settings().set_apify_token("apify_api_456").unwrap();
        assert_eq!(
            db.settings().apify_token().unwrap().as_deref(),
            Some("apify_api_456")
        );

        db.settings().set_apify_token("   ").unwrap();
        assert_eq!(db.settings().apify_token().unwrap(), None);
    }

    #[test]
    fn forgets_the_linkedin_connection_with_the_publora_key() {
        let db = Database::open_in_memory().unwrap();
        db.settings().set_publora_key(" sk_publora_1 ").unwrap();
        db.settings()
            .set_publora_platform("linkedin-Tz9W5i6ZYG")
            .unwrap();
        assert_eq!(
            db.settings().publora_key().unwrap().as_deref(),
            Some("sk_publora_1")
        );
        assert_eq!(
            db.settings().publora_platform().unwrap().as_deref(),
            Some("linkedin-Tz9W5i6ZYG")
        );

        db.settings().set_publora_key("sk_publora_2").unwrap();

        assert_eq!(db.settings().publora_platform().unwrap(), None);
        db.settings().set_publora_key("").unwrap();
        assert_eq!(db.settings().publora_key().unwrap(), None);
    }

    #[test]
    fn saves_and_clears_the_instructions() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.settings().instructions().unwrap(), None);

        db.settings().set_instructions("  Write as me.  ").unwrap();
        assert_eq!(
            db.settings().instructions().unwrap().as_deref(),
            Some("Write as me.")
        );

        db.settings().set_instructions(" ").unwrap();
        assert_eq!(db.settings().instructions().unwrap(), None);
    }

    #[test]
    fn launches_at_login_until_turned_off() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.settings().launch_at_login().unwrap());

        db.settings().set_launch_at_login(false).unwrap();
        assert!(!db.settings().launch_at_login().unwrap());

        db.settings().set_launch_at_login(true).unwrap();
        assert!(db.settings().launch_at_login().unwrap());
    }

    #[test]
    fn keeps_the_run_budget_in_cents_one_dollar_until_set() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.settings().run_budget_cents().unwrap(), 100);

        db.settings().set_run_budget_cents(350).unwrap();
        assert_eq!(db.settings().run_budget_cents().unwrap(), 350);
    }
}
