//! What the settings' values are, and the rules they are checked by, the same on the desktop
//! (its models/settings.rs) and the API, which keeps them split between the org, its members
//! and their secrets (docs/cloud.md): the engine's model and effort, what each level of
//! importance means, the run budget, the posts per lead, the daily limit, the Apify token, and
//! how a secret is hinted at.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::activities::Importance;
use crate::text_enum;

/// The Claude model the AI engine answers with, by its full name, which Claude Code takes as
/// `--model` and which pins the version, unlike an alias such as "sonnet".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Model {
    /// Fast and able: the default.
    #[default]
    Sonnet,
    /// The most capable of the 5.5 models, slower and heavier on the user's plan.
    Opus,
    /// The most capable of all.
    Fable,
    /// The fastest and lightest.
    Haiku,
}

text_enum!(Model {
    Sonnet => "claude-sonnet-5-5",
    Opus => "claude-opus-5-5",
    Fable => "claude-fable-5-1",
    Haiku => "claude-haiku-5-5",
});

/// How much the AI engine thinks before it answers, as Claude Code takes `--effort`: more is
/// slower and heavier on the user's plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Effort {
    Low,
    Medium,
    #[default]
    High,
    Xhigh,
    Max,
}

text_enum!(Effort {
    Low => "low",
    Medium => "medium",
    High => "high",
    Xhigh => "xhigh",
    Max => "max",
});

/// What the user said each level of importance means, which Claude follows to rank each activity
/// (the desktop's engagement.rs); `None` for a level they did not describe. In JSON:
/// `{ "high": "A lead's launch or funding.", "medium": null, "low": "Job posts." }`.
///
/// Medium needs no description: an activity that fits neither high nor low is medium anyway.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportanceLevels {
    /// What makes a post or comment matter most: "A lead announcing a new role, funding or a
    /// launch".
    pub high: Option<String>,
    /// Optional: what fits neither high nor low is medium anyway.
    pub medium: Option<String>,
    /// What matters least: "Job posts, hiring announcements and event promotions".
    pub low: Option<String>,
}

impl ImportanceLevels {
    /// What `level` means, as the user described it; `None` when they did not.
    pub fn of(&self, level: Importance) -> Option<&str> {
        match level {
            Importance::High => self.high.as_deref(),
            Importance::Medium => self.medium.as_deref(),
            Importance::Low => self.low.as_deref(),
        }
    }

    /// Each level trimmed, an empty one as none, as they are kept:
    /// `{ high: "  A launch. ", medium: "", low: None }` → `{ high: "A launch.", medium: None,
    /// low: None }`.
    pub fn trimmed(self) -> Self {
        let trim = |text: Option<String>| {
            text.map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty())
        };
        Self {
            high: trim(self.high),
            medium: trim(self.medium),
            low: trim(self.low),
        }
    }
}

/// The most proposals of one lead the user may let go out a day.
pub const MAX_DAILY_LIMIT: u32 = 50;

/// What one run may spend on Apify until the user sets another run budget, in US cents: $1.00.
/// Checking a lead costs $0.001 when it posted nothing new and $0.002 a post, so $1.00 checks
/// about 950 quiet leads, or fewer with posts.
pub const DEFAULT_RUN_BUDGET_CENTS: u32 = 100;

/// The smallest run budget the user may set, in cents: $0.10, about 95 checks.
pub const MIN_RUN_BUDGET_CENTS: u32 = 10;

/// The largest run budget the user may set, in cents: $50.00, so a typo (5000 for 50.00) cannot
/// spend a month's credit in one run.
pub const MAX_RUN_BUDGET_CENTS: u32 = 5_000;

/// Why `cents` cannot be the run budget, or `None` when it can.
///
/// | cents | result                  |
/// | ----- | ----------------------- |
/// | 100   | `None`                  |
/// | 9     | at least $0.10 a run    |
/// | 5001  | at most $50.00 a run    |
pub fn check_run_budget(cents: u32) -> Option<String> {
    if cents < MIN_RUN_BUDGET_CENTS {
        return Some(format!(
            "the run budget is at least {} a run",
            dollars(MIN_RUN_BUDGET_CENTS)
        ));
    }
    if cents > MAX_RUN_BUDGET_CENTS {
        return Some(format!(
            "the run budget is at most {} a run",
            dollars(MAX_RUN_BUDGET_CENTS)
        ));
    }
    None
}

// Cents as dollars, for a message: 10 → "$0.10", 5000 → "$50.00".
fn dollars(cents: u32) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

/// The most posts a run collects of one lead until the user sets another number: their latest 2.
pub const DEFAULT_POSTS_PER_LEAD: u32 = 2;

/// The most posts per lead the user may set: 30, the most a check ever asks Apify for.
pub const MAX_POSTS_PER_LEAD: u32 = 30;

/// Why `posts` cannot be the most posts a run collects of one lead, or `None` when it can.
///
/// | posts | result         |
/// | ----- | -------------- |
/// | 2     | `None`         |
/// | 0     | at least 1     |
/// | 31    | at most 30     |
pub fn check_posts_per_lead(posts: u32) -> Option<String> {
    if posts == 0 {
        return Some("a run collects at least 1 post per lead".to_string());
    }
    if posts > MAX_POSTS_PER_LEAD {
        return Some(format!(
            "a run collects at most {MAX_POSTS_PER_LEAD} posts per lead"
        ));
    }
    None
}

/// Why `limit` cannot be the most proposals per lead a day, or `None` when it can.
///
/// | limit | result         |
/// | ----- | -------------- |
/// | 3     | `None`         |
/// | 0     | at least 1     |
/// | 51    | at most 50     |
pub fn check_daily_limit(limit: u32) -> Option<String> {
    if limit == 0 {
        return Some("the limit is at least 1 a day: turn it off for no limit".to_string());
    }
    if limit > MAX_DAILY_LIMIT {
        return Some(format!(
            "the limit is at most {MAX_DAILY_LIMIT} a day per person"
        ));
    }
    None
}

/// The most folders of their own a member may have the AI engine read: far more than anyone
/// keeps material about themselves in, few enough that listing them stays quick.
pub const MAX_FOLDERS: usize = 20;

/// The longest folder path, in characters: deep enough for any folder someone picks, short
/// enough that a pasted document is no path.
pub const MAX_FOLDER_PATH: usize = 1_000;

/// Why `folders` cannot be the folders of their own a member has the AI engine read, or `None`
/// when they can. Each is a path on one of their devices, read there only, so the API checks
/// only its form: absolute, as other programs read it, never the same twice.
///
/// | folders                                   | result                                   |
/// | ----------------------------------------- | ---------------------------------------- |
/// | `/Users/jane/Notes`, `C:\Users\jane\Bio`  | `None`                                   |
/// | `\\nas\team\Talks` (a network share)      | `None`                                   |
/// | `Notes`, `~/Notes`, ``                    | not a full path                          |
/// | `\\?\C:\Users\jane\Notes`                 | Windows' long form, which Claude Code reads as another folder |
/// | `/Users/jane/Notes` twice                 | listed twice                             |
/// | 21 folders                                | at most 20                               |
pub fn check_folders(folders: &[String]) -> Option<String> {
    // The count first: 21 folders are refused whatever they are.
    if folders.len() > MAX_FOLDERS {
        return Some(format!("at most {MAX_FOLDERS} folders"));
    }

    // Then each folder, in order; the first refused says why.
    for (index, folder) in folders.iter().enumerate() {
        if let Some(problem) = check_folder(folder) {
            return Some(problem);
        }
        if folders.iter().take(index).any(|earlier| earlier == folder) {
            return Some(format!("{folder} is listed twice"));
        }
    }
    None
}

// Why one folder's path can't be kept, or `None`: absolute on macOS or Linux ("/Users/jane"),
// on a Windows drive ("C:\Users\jane", "C:/Users/jane") or share ("\\nas\team"); never Windows'
// verbatim form ("\\?\C:\Users\jane"), nor over 1,000 characters.
fn check_folder(folder: &str) -> Option<String> {
    if folder.chars().count() > MAX_FOLDER_PATH {
        return Some(format!(
            "a folder's path is at most {MAX_FOLDER_PATH} characters"
        ));
    }
    if folder.starts_with(r"\\?\") {
        return Some(format!(
            "{folder} is in Windows' long form: give it as C:\\… or \\\\server\\…"
        ));
    }

    // A drive's path is its letter, ":" and a separator: "C:\…" or "C:/…", never "C:Notes".
    let mut chars = folder.chars();
    let on_drive = chars
        .next()
        .is_some_and(|letter| letter.is_ascii_alphabetic())
        && chars.next() == Some(':')
        && matches!(chars.next(), Some('\\' | '/'));
    if folder.starts_with('/') || folder.starts_with(r"\\") || on_drive {
        return None;
    }
    Some(format!("{folder} is not a folder's full path"))
}

/// Why `token` cannot be an Apify API token, or `None` when it could be. Only what is plainly
/// something else is refused: older Apify tokens do not all start with `apify_api_`, so the
/// prefix is not required.
///
/// | token                                            | result                             |
/// | ------------------------------------------------ | ---------------------------------- |
/// | `apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6` | `None`                             |
/// | `  apify_api_4bWn  ` (spaces around)             | `None`: they are trimmed on saving |
/// | `https://www.linkedin.com/in/jane-doe`           | looks like a link                  |
/// | `apify api 4bWn`                                 | has spaces in it                   |
pub fn check_apify_token(token: &str) -> Option<&'static str> {
    let token = token.trim();
    if token.contains("://") || token.starts_with("www.") {
        return Some("that looks like a link, not an Apify API token");
    }
    if token.chars().any(char::is_whitespace) {
        return Some("an Apify API token has no spaces in it");
    }
    None
}

/// A secret with its middle hidden: the first 12 and last 4 characters, enough to tell two
/// tokens apart and nowhere near enough to use one. A short secret shows only its end, so the
/// visible part never adds up to most of it.
///
/// | secret                                            | hint               |
/// | ------------------------------------------------- | ------------------ |
/// | `apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6`  | `apify_api_4b…NoP6`|
/// | `short-secret-123` (16 characters or fewer)       | `…-123`            |
/// | `abc`                                             | `…`                |
pub fn hint(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    let end: String = chars.iter().skip(chars.len().saturating_sub(4)).collect();
    if chars.len() <= 4 {
        return "…".to_string();
    }
    if chars.len() <= 16 {
        return format!("…{end}");
    }
    let start: String = chars.iter().take(12).collect();
    format!("{start}…{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_importance_levels_trimmed() {
        let levels = ImportanceLevels {
            high: Some("  A launch. ".to_string()),
            medium: Some(String::new()),
            low: None,
        };

        let trimmed = levels.trimmed();
        assert_eq!(trimmed.of(Importance::High), Some("A launch."));
        assert_eq!((trimmed.medium, trimmed.low), (None, None));
    }

    #[test]
    fn refuses_what_is_plainly_not_an_apify_token() {
        assert_eq!(
            check_apify_token("apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6"),
            None
        );
        assert_eq!(check_apify_token("  4bWnbAWuXzYqZfC1  "), None);
        assert_eq!(check_apify_token(""), None);
        assert!(check_apify_token("https://www.linkedin.com/in/jane-doe").is_some());
        assert!(check_apify_token("www.linkedin.com/in/jane-doe").is_some());
        assert!(check_apify_token("apify api 4bWn").is_some());
    }

    #[test]
    fn hides_the_middle_of_a_secret() {
        assert_eq!(
            hint("apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6"),
            "apify_api_4b…NoP6"
        );
        assert_eq!(hint("short-secret-123"), "…-123");
        assert_eq!(hint("abcd"), "…");
        assert_eq!(hint(""), "…");
    }

    #[test]
    fn refuses_a_run_budget_out_of_bounds() {
        assert_eq!(check_run_budget(100), None);
        assert_eq!(check_run_budget(10), None);
        assert_eq!(check_run_budget(5_000), None);
        assert_eq!(
            check_run_budget(9).as_deref(),
            Some("the run budget is at least $0.10 a run")
        );
        assert_eq!(
            check_run_budget(5_001).as_deref(),
            Some("the run budget is at most $50.00 a run")
        );
    }

    #[test]
    fn refuses_posts_per_lead_out_of_bounds() {
        assert_eq!(check_posts_per_lead(1), None);
        assert_eq!(check_posts_per_lead(DEFAULT_POSTS_PER_LEAD), None);
        assert_eq!(check_posts_per_lead(30), None);
        assert_eq!(
            check_posts_per_lead(0).as_deref(),
            Some("a run collects at least 1 post per lead")
        );
        assert_eq!(
            check_posts_per_lead(31).as_deref(),
            Some("a run collects at most 30 posts per lead")
        );
    }

    // Folders on any of a member's devices, as full paths other programs read, each once.
    #[test]
    fn keeps_only_full_paths_of_folders_each_once() {
        let folders = |paths: &[&str]| {
            paths
                .iter()
                .map(|path| path.to_string())
                .collect::<Vec<_>>()
        };

        assert_eq!(
            check_folders(&folders(&[
                "/Users/jane/Notes",
                r"C:\Users\jane\Bio",
                "D:/Talks",
                r"\\nas\team\Talks",
            ])),
            None
        );
        assert_eq!(check_folders(&[]), None);
        for refused in [
            "Notes",
            "~/Notes",
            "",
            "C:",
            "C:Notes",
            r"\\?\C:\Users\jane\Notes",
        ] {
            assert!(check_folders(&folders(&[refused])).is_some(), "{refused:?}");
        }
        assert_eq!(
            check_folders(&folders(&["/Notes", "/Bio", "/Notes"])).as_deref(),
            Some("/Notes is listed twice")
        );
        let many: Vec<String> = (0..=MAX_FOLDERS).map(|n| format!("/Notes/{n}")).collect();
        assert_eq!(check_folders(&many).as_deref(), Some("at most 20 folders"));
        let long = format!("/{}", "a".repeat(MAX_FOLDER_PATH));
        assert!(check_folders(&[long]).is_some());
    }

    #[test]
    fn refuses_a_daily_limit_out_of_bounds() {
        assert_eq!(check_daily_limit(1), None);
        assert_eq!(check_daily_limit(50), None);
        assert!(check_daily_limit(0).is_some());
        assert!(check_daily_limit(51).is_some());
    }
}
