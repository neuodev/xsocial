//! The user's account with our API (docs/cloud.md, §3): who is signed in on this device, the
//! orgs they belong to and the one they work in, and every account action, on the API
//! (cloud.rs) with the session the vault keeps (vault.rs). AppState (state.rs) holds one, and
//! wraps each action for the window (commands.rs) and MCP (mcp.rs).
//!
//! For now the app's data stays in its local database: signing in only proves who the user is,
//! and the org they work in is only remembered, until the app's data moves to the API
//! (docs/cloud.md, stage 10).
//!
//! The session's token never leaves the native side: not to the window, not to MCP. A 401 from
//! the API (the session ended: signed out elsewhere, the password changed, 90 days unused)
//! forgets it, so the next look at the account shows the user signed out.

use std::sync::Mutex;

use schemars::JsonSchema;
use serde::Serialize;

use crate::channel;
use crate::cloud::{
    Cloud, Credentials, Invitation, Made, Member, Org, Refused, Role, Session, Started, User,
};
use crate::state::Error;
use crate::vault::{Saved, Vault};

/// The account on this device.
pub struct Account {
    cloud: Cloud,
    vault: Box<dyn Vault>,
    /// What this device is called in the user's sessions: "Xsocial on Jane's MacBook Pro".
    device: String,
    /// The vault's contents, read once at the start and kept in step with it.
    saved: Mutex<Option<Saved>>,
}

/// Who is signed in, as the window and MCP see it: the user, their orgs with their role in
/// each, and the one this device works in (`None` until they create or join one).
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Signed {
    pub user: User,
    pub orgs: Vec<Org>,
    pub org: Option<String>,
}

impl Account {
    /// The account of the session `vault` keeps, if any. A vault that can't be read (the
    /// credential store locked or refusing) starts signed out, rather than stopping the app.
    pub fn new(cloud: Cloud, vault: Box<dyn Vault>) -> Self {
        let saved = vault.load().unwrap_or_else(|error| {
            eprintln!("{error}");
            None
        });
        Self {
            cloud,
            vault,
            device: device_name(&gethostname::gethostname().to_string_lossy()),
            saved: Mutex::new(saved),
        }
    }

    /// Who is signed in, asked of the API; `None` when signed out.
    pub async fn signed(&self) -> Result<Option<Signed>, Error> {
        let Some(token) = self.token() else {
            return Ok(None);
        };
        match self.cloud.me(&token).await {
            Ok(user) => Ok(Some(self.with_orgs(user, &token).await?)),
            Err(Refused::SignedOut(_)) => {
                self.forget()?;
                Ok(None)
            }
            Err(refused) => Err(Error(refused.message().to_string())),
        }
    }

    /// Signs in with `email` and `password`.
    pub async fn sign_in(&self, email: &str, password: &str) -> Result<Signed, Error> {
        let credentials = self.credentials(email, password);
        let started = self.cloud.sign_in(&credentials).await.map_err(said)?;
        self.start(started).await
    }

    /// Creates an account with an invitation `code`, and signs it in. An org's code also makes
    /// the user a member of that org, which becomes the one they work in.
    pub async fn create_account(
        &self,
        code: &str,
        email: &str,
        password: &str,
    ) -> Result<Signed, Error> {
        let credentials = self.credentials(email, password);
        let started = self
            .cloud
            .create_account(code, &credentials)
            .await
            .map_err(said)?;
        self.start(started).await
    }

    /// Signs out: ends the session on the API, then forgets it here. Forgotten even when the API
    /// can't be reached, so signing out always signs out this device.
    pub async fn sign_out(&self) -> Result<(), Error> {
        if let Some(token) = self.token() {
            let _ = self.cloud.sign_out(&token).await;
        }
        self.forget()
    }

    /// Works in `org` from now on, on this device; one of the user's orgs.
    pub async fn switch_org(&self, org: &str) -> Result<Signed, Error> {
        let token = self.signed_token()?;
        let user = self.call(self.cloud.me(&token).await)?;
        let orgs = self.call(self.cloud.orgs(&token).await)?;
        if !orgs.iter().any(|joined| joined.id == org) {
            return Err(Error("You're not a member of that org.".into()));
        }
        self.remember_org(Some(org.to_string()))?;
        Ok(Signed {
            user,
            orgs,
            org: Some(org.to_string()),
        })
    }

    /// Creates the org `name`, whose admin the user becomes, and works in it.
    pub async fn create_org(&self, name: &str) -> Result<Signed, Error> {
        let token = self.signed_token()?;
        let org = self.call(self.cloud.create_org(&token, name).await)?;
        self.switch_org(&org.id).await
    }

    /// Joins an org with its invitation `code`, and works in it.
    pub async fn join_org(&self, code: &str) -> Result<Signed, Error> {
        let token = self.signed_token()?;
        let org = self.call(self.cloud.join_org(&token, code).await)?;
        self.switch_org(&org.id).await
    }

    /// The members of `org`.
    pub async fn members(&self, org: &str) -> Result<Vec<Member>, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.members(&token, org).await)
    }

    /// Gives `user` the role `role` in `org`; admins only.
    pub async fn set_role(&self, org: &str, user: &str, role: Role) -> Result<(), Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.set_role(&token, org, user, role).await)
    }

    /// Removes `user` from `org`; an admin's action, or the user leaving.
    pub async fn remove_member(&self, org: &str, user: &str) -> Result<(), Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.remove_member(&token, org, user).await)
    }

    /// Makes an invitation to `org` with `role`, and its code, shown this once; admins only.
    pub async fn invite(&self, org: &str, role: Role) -> Result<Made, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.invite(&token, org, role).await)
    }

    /// `org`'s open invitations; admins only.
    pub async fn invitations(&self, org: &str) -> Result<Vec<Invitation>, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.invitations(&token, org).await)
    }

    /// Takes back `org`'s invitation `id`; admins only.
    pub async fn revoke(&self, org: &str, id: &str) -> Result<(), Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.revoke(&token, org, id).await)
    }

    /// The user's sessions, this device's marked current.
    pub async fn sessions(&self) -> Result<Vec<Session>, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.sessions(&token).await)
    }

    /// Ends one of the user's sessions; this device's signs it out.
    pub async fn end_session(&self, id: &str) -> Result<(), Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.end_session(&token, id).await)
    }

    /// Changes the password, given the current one; every other device is signed out.
    pub async fn change_password(&self, current: &str, password: &str) -> Result<(), Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.change_password(&token, current, password).await)
    }

    // --- The session ----------------------------------------------------------------------------

    fn credentials<'a>(&'a self, email: &'a str, password: &'a str) -> Credentials<'a> {
        Credentials {
            email,
            password,
            device: &self.device,
        }
    }

    /// Keeps a new session, working in the org it came with (an org's invitation's), and who it
    /// signs in.
    async fn start(&self, started: Started) -> Result<Signed, Error> {
        let saved = Saved {
            token: started.token,
            org: started.org_id,
        };
        self.vault.save(&saved)?;
        let token = saved.token.clone();
        *self.lock() = Some(saved);
        self.with_orgs(started.user, &token).await
    }

    /// `user` with their orgs, and the one this device works in: the one remembered, if they're
    /// still a member of it, else their first, which is remembered from now on.
    async fn with_orgs(&self, user: User, token: &str) -> Result<Signed, Error> {
        let orgs = self.call(self.cloud.orgs(token).await)?;
        let remembered = self.lock().as_ref().and_then(|saved| saved.org.clone());
        let org = active(remembered.as_deref(), &orgs);
        if org != remembered {
            self.remember_org(org.clone())?;
        }
        Ok(Signed { user, orgs, org })
    }

    /// The session's token; `None` when signed out.
    fn token(&self) -> Option<String> {
        self.lock().as_ref().map(|saved| saved.token.clone())
    }

    /// The session's token, or the error an action asked while signed out answers.
    fn signed_token(&self) -> Result<String, Error> {
        self.token()
            .ok_or_else(|| Error("You're signed out. Sign in again.".into()))
    }

    /// `result` as the app's error, forgetting the session when the API says it ended.
    fn call<T>(&self, result: Result<T, Refused>) -> Result<T, Error> {
        if let Err(Refused::SignedOut(_)) = &result {
            self.forget()?;
        }
        result.map_err(said)
    }

    /// Remembers `org` as the one this device works in.
    fn remember_org(&self, org: Option<String>) -> Result<(), Error> {
        let mut saved = self.lock();
        let Some(current) = saved.as_mut() else {
            return Ok(());
        };
        current.org = org;
        self.vault.save(current)
    }

    /// Forgets the session: signed out on this device.
    fn forget(&self) -> Result<(), Error> {
        *self.lock() = None;
        self.vault.clear()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Saved>> {
        // A poisoned lock (a panic while holding it) still holds a whole value: the vault's
        // contents are only ever replaced, never left half-written.
        self.saved
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A refusal as the app's error, in the API's words.
fn said(refused: Refused) -> Error {
    Error(refused.message().to_string())
}

/// The org a device works in: `remembered`, if the user is still a member of it; else their
/// first org; `None` if they have none. Remembered "b" of [a, b] → "b"; remembered "c" (they
/// left it) of [a, b] → "a"; of [] → None.
fn active(remembered: Option<&str>, orgs: &[Org]) -> Option<String> {
    remembered
        .filter(|id| orgs.iter().any(|org| org.id == *id))
        .map(str::to_string)
        .or_else(|| orgs.first().map(|org| org.id.clone()))
}

/// What this device is called in the user's sessions: the app and the machine, "Xsocial on
/// Janes-MacBook-Pro", without the ".local" macOS adds, and cut to the API's 100 characters.
fn device_name(host: &str) -> String {
    let host = host.trim().trim_end_matches(".local");
    let name = if host.is_empty() {
        channel::CURRENT.name().to_string()
    } else {
        format!("{} on {host}", channel::CURRENT.name())
    };
    name.chars().take(100).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn org(id: &str) -> Org {
        Org {
            id: id.into(),
            name: id.to_uppercase(),
            role: Role::Member,
        }
    }

    #[test]
    fn works_in_the_remembered_org_while_a_member_of_it() {
        let orgs = [org("a"), org("b")];

        assert_eq!(active(Some("b"), &orgs).as_deref(), Some("b"));
        assert_eq!(active(Some("c"), &orgs).as_deref(), Some("a"), "left c");
        assert_eq!(active(None, &orgs).as_deref(), Some("a"));
        assert_eq!(active(Some("b"), &[]), None);
    }

    #[test]
    fn names_the_device_after_the_app_and_the_machine() {
        assert_eq!(
            device_name("Janes-MacBook-Pro.local"),
            "Xsocial Dev on Janes-MacBook-Pro"
        );
        assert_eq!(device_name("  "), "Xsocial Dev");
        assert_eq!(device_name(&"x".repeat(300)).chars().count(), 100);
    }

    // The whole life of an account, on the API `pnpm api dev` serves (the dev channel's), with
    // vaults in memory: create it with an account invitation from `./scripts/invite.sh`, create
    // an org, invite someone who joins with the code, change their role, see the sessions,
    // change the password, sign out.
    //
    //   XSOCIAL_INVITE=<code> cargo test -- --ignored lives_a_whole_account
    #[tokio::test]
    #[ignore = "calls the API `pnpm api dev` serves, with a code from scripts/invite.sh"]
    async fn lives_a_whole_account() {
        use crate::vault::Memory;

        let code = std::env::var("XSOCIAL_INVITE").expect("XSOCIAL_INVITE holds a code");
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let (jane, omar) = (
            format!("jane-{stamp}@example.com"),
            format!("omar-{stamp}@example.com"),
        );
        let password = "correct horse battery";
        let account = Account::new(Cloud::new(), Box::new(Memory::default()));

        let signed = account
            .create_account(&code, &jane, password)
            .await
            .unwrap();
        assert_eq!(
            (signed.user.email.as_str(), signed.org.as_deref()),
            (jane.as_str(), None)
        );

        let signed = account.create_org("Acme").await.unwrap();
        let org = signed.org.clone().unwrap();
        assert_eq!(
            signed.orgs,
            [Org {
                id: org.clone(),
                name: "Acme".into(),
                role: Role::Admin
            }]
        );

        let made = account.invite(&org, Role::Member).await.unwrap();
        assert_eq!(account.invitations(&org).await.unwrap().len(), 1);
        let other = Account::new(Cloud::new(), Box::new(Memory::default()));
        let joined = other
            .create_account(&made.code, &omar, password)
            .await
            .unwrap();
        assert_eq!(joined.org.as_deref(), Some(org.as_str()));

        let members = account.members(&org).await.unwrap();
        assert_eq!(members.len(), 2);
        account
            .set_role(&org, &joined.user.id, Role::Admin)
            .await
            .unwrap();
        let refused = other.invitations("not-their-org").await.unwrap_err();
        assert_eq!(refused.0, "Not found.");

        let sessions = account.sessions().await.unwrap();
        assert!(
            sessions
                .iter()
                .any(|session| session.current && session.device.starts_with("Xsocial Dev"))
        );
        account
            .change_password(password, "a brand new password")
            .await
            .unwrap();
        assert!(account.sign_in(&jane, password).await.is_err());

        account.sign_out().await.unwrap();
        assert!(account.signed().await.unwrap().is_none());
        assert_eq!(
            other
                .signed()
                .await
                .unwrap()
                .map(|signed| signed.user.email),
            Some(omar)
        );
    }
}
