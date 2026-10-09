//! App settings, one row per key. Each setting has its own typed getter and setter, so callers
//! never handle the raw key or its text value.

use std::sync::MutexGuard;

use rusqlite::{Connection, OptionalExtension, params};

use crate::models::text_enum;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    ApifyToken,
    LaunchAtLogin,
}

text_enum!(Key {
    ApifyToken => "apify-token",
    LaunchAtLogin => "launch-at-login",
});

pub struct Settings<'a> {
    connection: MutexGuard<'a, Connection>,
}

impl<'a> Settings<'a> {
    pub(crate) fn new(connection: MutexGuard<'a, Connection>) -> Self {
        Self { connection }
    }

    /// The Apify API token the monitor runs actors with; `None` until one is saved.
    pub fn apify_token(&self) -> rusqlite::Result<Option<String>> {
        self.get(Key::ApifyToken)
    }

    /// Saves the Apify API token, trimmed; an empty one clears it.
    pub fn set_apify_token(&self, token: &str) -> rusqlite::Result<()> {
        match token.trim() {
            "" => self.clear(Key::ApifyToken),
            token => self.set(Key::ApifyToken, token),
        }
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
        self.connection
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
    }

    fn set(&self, key: Key, value: &str) -> rusqlite::Result<()> {
        self.connection.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    fn clear(&self, key: Key) -> rusqlite::Result<()> {
        self.connection
            .execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::db::Database;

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
