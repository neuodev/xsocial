//! App settings, one row per key. Each setting has its own typed getter, so callers never
//! handle the raw key or its text value. Only launch at login, the device's own, is still
//! written here; the rest are what the user had set before the cloud, which the move to the
//! cloud reads (backup.rs, `local_settings`), and which the API keeps since.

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
// level of importance means, the run budget's, the posts per lead's and the daily limit's bounds,
// and a secret's hint.
pub use xsocial_core::settings::{
    DEFAULT_RUN_BUDGET_CENTS, Effort, ImportanceLevels, Model, check_apify_token,
    check_daily_limit, check_posts_per_lead, check_run_budget,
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

    /// The LinkedIn connection to comment as: its id in Publora, "linkedin-Tz9W5i6ZYG"; `None`
    /// until the user chooses one.
    pub fn publora_platform(&self) -> rusqlite::Result<Option<String>> {
        self.get(Setting::PubloraPlatform)
    }

    /// The user's instructions, followed in everything the AI engine writes for them; `None`
    /// until they write some.
    pub fn instructions(&self) -> rusqlite::Result<Option<String>> {
        self.get(Setting::Instructions)
    }

    /// Whether runs collect the leads' comments as well as their posts. Off until turned on:
    /// most leads rarely comment, and comments cost as much per item as posts.
    pub fn collect_comments(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::CollectComments)?.as_deref() == Some("true"))
    }

    /// Whether the app reacts on its own to the posts Xsocial suggests reacting to, with the
    /// reaction it suggests, paced like the comments. Off until turned on: it acts on LinkedIn
    /// without the user looking first.
    pub fn auto_react(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::AutoReact)?.as_deref() == Some("true"))
    }

    /// Whether the app reposts on its own the posts Xsocial suggests reposting, paced like the
    /// comments. Off until turned on, as [`Self::auto_react`] is.
    pub fn auto_repost(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::AutoRepost)?.as_deref() == Some("true"))
    }

    /// Whether the window shows its advanced views, such as what Claude was given and did for
    /// each proposal. Off until turned on: they are for looking under the hood.
    pub fn advanced(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::Advanced)?.as_deref() == Some("true"))
    }

    /// Whether the app makes things on LinkedIn through Publora: the paced queue, "Post now" and
    /// the reactions and reposts made at once or on their own. On until turned off, as the app
    /// always scheduled; off, the user engages by hand on LinkedIn instead, and what is queued
    /// waits until it is turned back on.
    pub fn scheduling(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Setting::Scheduling)?.as_deref() != Some("false"))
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

    /// The most proposals of one lead that go out on LinkedIn a day, through the queue
    /// (packages/core, `pacing`); `None`, the default, for no limit. A proposal counts on each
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

    /// What the user said each level of importance means; every level `None` until they
    /// describe some.
    pub fn importance_levels(&self) -> rusqlite::Result<ImportanceLevels> {
        Ok(ImportanceLevels {
            high: self.get(importance_key(Importance::High))?,
            medium: self.get(importance_key(Importance::Medium))?,
            low: self.get(importance_key(Importance::Low))?,
        })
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
}

#[cfg(test)]
mod tests {
    use rusqlite::params;

    use super::{Effort, Engine, ImportanceLevels, Model};
    use crate::db::Database;
    use crate::models::activities::Importance;

    /// A database with `stored` saved as its settings, as an app before the cloud saved them.
    fn with(stored: &[(&str, &str)]) -> Database {
        let db = Database::open_in_memory().unwrap();
        for (key, value) in stored {
            db.connection()
                .execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)",
                    params![key, value],
                )
                .unwrap();
        }
        db
    }

    // What each reads before anything was saved: the defaults the import sends for it.
    #[test]
    fn reads_each_setting_unsaved_as_its_default() {
        let settings = with(&[]);
        let read = settings.settings();

        assert_eq!(
            read.importance_levels().unwrap(),
            ImportanceLevels::default()
        );
        assert_eq!(
            read.engine().unwrap(),
            Engine {
                model: Model::Sonnet,
                effort: Effort::High,
            }
        );
        assert!(!read.collect_comments().unwrap());
        assert!(!read.auto_react().unwrap() && !read.auto_repost().unwrap());
        assert!(!read.advanced().unwrap());
        assert!(read.scheduling().unwrap(), "on until turned off");
        assert_eq!(read.auto_run().unwrap(), Some(0), "on since forever");
        assert_eq!(read.daily_limit().unwrap(), None);
        assert_eq!(read.run_budget_cents().unwrap(), 100);
        assert_eq!(read.apify_token().unwrap(), None);
        assert_eq!(read.publora_key().unwrap(), None);
        assert_eq!(read.publora_platform().unwrap(), None);
        assert_eq!(read.instructions().unwrap(), None);
        assert!(read.launch_at_login().unwrap());
    }

    // What each reads once saved, in the text each was saved as.
    #[test]
    fn reads_each_setting_as_it_was_saved() {
        let db = with(&[
            ("importance-high", "A lead's launch."),
            ("importance-low", "Job posts."),
            ("model", Model::Opus.as_str()),
            ("effort", Effort::Max.as_str()),
            ("collect-comments", "true"),
            ("auto-react", "true"),
            ("advanced", "true"),
            ("scheduling", "false"),
            ("auto-run", "9000"),
            ("daily-limit", "3"),
            ("run-budget", "350"),
            ("apify-token", "apify_api_123"),
            ("instructions", "Write as me."),
        ]);
        let read = db.settings();

        let levels = read.importance_levels().unwrap();
        assert_eq!(levels.of(Importance::High), Some("A lead's launch."));
        assert_eq!(levels.of(Importance::Medium), None);
        assert_eq!(levels.of(Importance::Low), Some("Job posts."));
        assert_eq!(
            read.engine().unwrap(),
            Engine {
                model: Model::Opus,
                effort: Effort::Max,
            }
        );
        assert!(read.collect_comments().unwrap() && read.auto_react().unwrap());
        assert!(!read.auto_repost().unwrap());
        assert!(read.advanced().unwrap());
        assert!(!read.scheduling().unwrap());
        assert_eq!(read.auto_run().unwrap(), Some(9_000));
        assert_eq!(read.daily_limit().unwrap(), Some(3));
        assert_eq!(read.run_budget_cents().unwrap(), 350);
        assert_eq!(
            read.apify_token().unwrap().as_deref(),
            Some("apify_api_123")
        );
        assert_eq!(
            read.instructions().unwrap().as_deref(),
            Some("Write as me.")
        );
        assert_eq!(
            with(&[("auto-run", "off")]).settings().auto_run().unwrap(),
            None
        );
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
}
