//! Where this device keeps its session with the API (docs/cloud.md, §3): the token the API gave
//! it at sign-in, and the org it last worked in. In the operating system's credential store
//! (macOS Keychain, Windows Credential Manager), one entry per channel (channel.rs,
//! `vault_service`), never in a file, the database or the window.
//!
//! Behind the [`Vault`] trait, so the account's rules (account.rs) are tested with [`Memory`],
//! without touching the machine's real credential store.

use serde::{Deserialize, Serialize};

use crate::channel;
use crate::state::Error;

/// What the device keeps: the session's token, and the org it works in (`None` before it picks
/// one). Stored as one JSON text:
///
/// ```json
/// { "token": "q3Z…", "org": "0d6b0e8e-…" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub token: String,
    pub org: Option<String>,
}

/// A place to keep [`Saved`].
pub trait Vault: Send + Sync {
    /// What is kept; `None` when signed out.
    fn load(&self) -> Result<Option<Saved>, Error>;
    /// Keeps `saved`, in place of anything before.
    fn save(&self, saved: &Saved) -> Result<(), Error>;
    /// Forgets it: signed out.
    fn clear(&self) -> Result<(), Error>;
}

/// The operating system's credential store, under this channel's service name, as the user
/// "session".
pub struct Keychain;

impl Keychain {
    fn entry() -> Result<keyring::Entry, Error> {
        keyring::Entry::new(channel::CURRENT.vault_service(), "session").map_err(store_failed)
    }
}

impl Vault for Keychain {
    fn load(&self) -> Result<Option<Saved>, Error> {
        let text = match Self::entry()?.get_password() {
            Ok(text) => text,
            Err(keyring::Error::NoEntry) => return Ok(None),
            Err(error) => return Err(store_failed(error)),
        };
        // An entry this version can't read (left by another, or damaged) is no session: the user
        // signs in again, rather than the app failing at every start.
        Ok(serde_json::from_str(&text).ok())
    }

    fn save(&self, saved: &Saved) -> Result<(), Error> {
        let text = serde_json::to_string(saved).map_err(|error| Error(error.to_string()))?;
        Self::entry()?.set_password(&text).map_err(store_failed)
    }

    fn clear(&self) -> Result<(), Error> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(store_failed(error)),
        }
    }
}

fn store_failed(error: keyring::Error) -> Error {
    Error(format!("the system's credential store failed: {error}"))
}

/// A vault in memory, for tests: empty (signed out) by default, or [`Memory::holding`] a session.
#[cfg(test)]
#[derive(Default)]
pub struct Memory(std::sync::Mutex<Option<Saved>>);

#[cfg(test)]
impl Memory {
    pub fn holding(saved: Saved) -> Self {
        Self(std::sync::Mutex::new(Some(saved)))
    }
}

#[cfg(test)]
impl Vault for Memory {
    fn load(&self) -> Result<Option<Saved>, Error> {
        Ok(self.0.lock().expect("the vault's lock").clone())
    }

    fn save(&self, saved: &Saved) -> Result<(), Error> {
        *self.0.lock().expect("the vault's lock") = Some(saved.clone());
        Ok(())
    }

    fn clear(&self) -> Result<(), Error> {
        *self.0.lock().expect("the vault's lock") = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(org: Option<&str>) -> Saved {
        Saved {
            token: "q3Z".into(),
            org: org.map(str::to_string),
        }
    }

    #[test]
    fn keeps_what_it_is_given_until_cleared() {
        let vault = Memory::default();
        assert_eq!(vault.load().unwrap(), None);

        vault.save(&saved(None)).unwrap();
        vault.save(&saved(Some("acme"))).unwrap();
        assert_eq!(vault.load().unwrap(), Some(saved(Some("acme"))));

        vault.clear().unwrap();
        assert_eq!(vault.load().unwrap(), None);
    }

    #[test]
    fn keeps_the_session_as_one_json_text() {
        let text = serde_json::to_string(&saved(Some("acme"))).unwrap();

        assert_eq!(text, r#"{"token":"q3Z","org":"acme"}"#);
    }
}
