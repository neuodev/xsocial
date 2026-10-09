//! App settings, one row per key. Each setting has its own typed getter and setter, so callers
//! never handle the raw key or its text value.

use rusqlite::{OptionalExtension, params};

use crate::db::Database;
use crate::models::text_enum;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    ApifyToken,
    LaunchAtLogin,
    McpToken,
}

text_enum!(Key {
    ApifyToken => "apify-token",
    LaunchAtLogin => "launch-at-login",
    McpToken => "mcp-token",
});

pub struct Settings<'a> {
    db: &'a Database,
}

impl<'a> Settings<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// The Apify API token the monitor runs actors with; `None` until one is saved.
    pub fn apify_token(&self) -> rusqlite::Result<Option<String>> {
        self.get(Key::ApifyToken)
    }

    /// Saves the Apify API token, trimmed; an empty one clears it. Check it first with
    /// [`check_apify_token`].
    pub fn set_apify_token(&self, token: &str) -> rusqlite::Result<()> {
        match token.trim() {
            "" => self.clear(Key::ApifyToken),
            token => self.set(Key::ApifyToken, token),
        }
    }

    /// The saved Apify token with its middle hidden, so the user can tell which token is saved
    /// without it ever leaving the native side in full; `None` until one is saved. See [`hint`].
    pub fn apify_token_hint(&self) -> rusqlite::Result<Option<String>> {
        Ok(self.apify_token()?.as_deref().map(hint))
    }

    /// The token MCP clients present to the app's MCP server (src/mcp.rs), created the first
    /// time it is asked for and then kept, so a client set up once keeps working. 64 random hex
    /// characters after an `xsocial_` prefix.
    pub fn mcp_token(&self) -> rusqlite::Result<String> {
        let fresh = format!(
            "xsocial_{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        // Inserting only when absent, then reading back, keeps the first token even when two
        // callers ask at once.
        self.db.connection().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO NOTHING",
            params![Key::McpToken, fresh],
        )?;
        self.db.connection().query_row(
            "SELECT value FROM settings WHERE key = ?1",
            [Key::McpToken],
            |row| row.get(0),
        )
    }

    /// Whether the app starts when the user logs in, so the 8am and 1pm runs happen without
    /// opening it. On until turned off.
    pub fn launch_at_login(&self) -> rusqlite::Result<bool> {
        Ok(self.get(Key::LaunchAtLogin)?.as_deref() != Some("false"))
    }

    pub fn set_launch_at_login(&self, enabled: bool) -> rusqlite::Result<()> {
        self.set(Key::LaunchAtLogin, if enabled { "true" } else { "false" })
    }

    fn get(&self, key: Key) -> rusqlite::Result<Option<String>> {
        self.db
            .connection()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
    }

    fn set(&self, key: Key, value: &str) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    fn clear(&self, key: Key) -> rusqlite::Result<()> {
        self.db
            .connection()
            .execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }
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
    use super::{check_apify_token, hint};
    use crate::db::Database;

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
    fn creates_the_mcp_token_once_and_keeps_it() {
        let db = Database::open_in_memory().unwrap();

        let first = db.settings().mcp_token().unwrap();
        let again = db.settings().mcp_token().unwrap();

        assert_eq!(first, again);
        assert!(first.starts_with("xsocial_"));
        assert_eq!(first.len(), "xsocial_".len() + 64);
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
    fn launches_at_login_until_turned_off() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.settings().launch_at_login().unwrap());

        db.settings().set_launch_at_login(false).unwrap();
        assert!(!db.settings().launch_at_login().unwrap());

        db.settings().set_launch_at_login(true).unwrap();
        assert!(db.settings().launch_at_login().unwrap());
    }
}
