//! The user's account with our API (docs/cloud.md, §3): who is signed in on this device, the
//! orgs they belong to and the one they work in, and every account action, on the API
//! (cloud.rs) with the session the vault keeps (vault.rs). AppState (state.rs) holds one, and
//! wraps each action for the window (commands.rs) and MCP (mcp.rs).
//!
//! The app's data lives on the API, in the org the user works in (docs/cloud.md, §2), reached as
//! them through `remote()`; the org they work in is remembered on this device.
//!
//! The session's token never leaves the native side: not to the window, not to MCP. A 401 from
//! the API (the session ended: signed out elsewhere, the password changed, 90 days unused)
//! forgets it, so the next look at the account shows the user signed out.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;
use xsocial_core::imports::{Settings, Table};

use crate::backup::Destination;
use crate::channel;
use crate::cloud::{
    AccountChange, Cloud, Credentials, Fetched, Import, Invitation, Invited, Landing, Made, Member,
    Org, Refused, Role, Session, Started, User,
};
use crate::remote::Remote;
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
    /// Whether `saved` holds a session, for whoever must not act while signed out.
    presence: Presence,
}

/// Whether someone is signed in on this device, as a session kept in the vault: what the
/// background work (scheduler.rs, writer.rs) and MCP (mcp.rs) check before acting,
/// so nothing happens on a signed-out device. Asks no server, so a session the server can't
/// confirm right now (offline) counts as signed in; a 401 later forgets it, and this with it.
///
/// It also holds the device still while its local data moves to the cloud (backup.rs): the
/// background work acts only when someone is signed in and the device is not held ([`active`]).
///
/// A cheap handle to share: each clone reads the same flags, which the account sets as sessions
/// start and end, and the backup as it holds and lets go.
///
/// [`active`]: Presence::active
#[derive(Clone, Default)]
pub struct Presence {
    signed_in: Arc<AtomicBool>,
    held: Arc<AtomicBool>,
}

impl Presence {
    pub fn signed_in(&self) -> bool {
        self.signed_in.load(Ordering::Relaxed)
    }

    /// Whether the background work and MCP may act: someone is signed in, and the device is not
    /// held while its data moves to the cloud.
    ///
    /// | signed in | held | active |
    /// | --------- | ---- | ------ |
    /// | yes       | no   | yes    |
    /// | yes       | yes  | no     |
    /// | no        | any  | no     |
    pub fn active(&self) -> bool {
        self.signed_in() && !self.held()
    }

    /// Whether the device is held while its local data moves to the cloud. In one order with the
    /// writer's own flag (`SeqCst`), so the two never miss each other (writer.rs).
    pub fn held(&self) -> bool {
        self.held.load(Ordering::SeqCst)
    }

    /// Holds the device still (`true`), or lets it go once its data is in the cloud.
    pub fn hold(&self, held: bool) {
        self.held.store(held, Ordering::SeqCst);
    }

    fn set(&self, signed_in: bool) {
        self.signed_in.store(signed_in, Ordering::Relaxed);
    }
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

/// Where this device stands with its account, as the window and MCP see it, tagged by `state`:
///
/// ```text
/// {"state":"signed-out"}                                   the window shows only signing in
/// {"state":"signed-in","user":{…},"orgs":[…],"org":"…"}    who, their orgs, the one worked in
/// {"state":"unreachable","reason":"Xsocial couldn't …"}    a session the API couldn't confirm
/// ```
///
/// `unreachable` still counts as signed in, so the app keeps working offline.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Standing {
    SignedOut,
    SignedIn(Signed),
    Unreachable { reason: String },
}

impl Account {
    /// The account of the session `vault` keeps, if any. A vault that can't be read (its file
    /// unreadable) starts signed out, rather than stopping the app.
    pub fn new(cloud: Cloud, vault: Box<dyn Vault>) -> Self {
        let saved = vault.load().unwrap_or_else(|error| {
            eprintln!("{error}");
            None
        });
        let presence = Presence::default();
        presence.set(saved.is_some());
        Self {
            cloud,
            vault,
            device: device_name(&gethostname::gethostname().to_string_lossy()),
            saved: Mutex::new(saved),
            presence,
        }
    }

    /// The handle telling whether someone is signed in, for the work that waits on it.
    pub fn presence(&self) -> Presence {
        self.presence.clone()
    }

    /// Where this device stands, asked of the API: signed out; signed in, as whom; or holding a
    /// session the API couldn't be asked about (offline, or the API down), which still counts as
    /// signed in. A 401 forgets the session: signed out.
    pub async fn standing(&self) -> Result<Standing, Error> {
        let Some(token) = self.token() else {
            return Ok(Standing::SignedOut);
        };
        // Who, and their orgs, asked at once: the window asks on every change, and two round
        // trips one after another were twice the wait.
        let (user, orgs) = tokio::join!(self.cloud.me(&token), self.cloud.orgs(&token));
        let user = match user {
            Ok(user) => user,
            Err(Refused::SignedOut(_)) => {
                self.forget()?;
                return Ok(Standing::SignedOut);
            }
            Err(refused) => return Ok(unreachable(refused.message())),
        };
        match self.call(orgs).and_then(|orgs| self.signed(user, orgs)) {
            Ok(signed) => Ok(Standing::SignedIn(signed)),
            // A 401 there forgot the session too.
            Err(_) if self.token().is_none() => Ok(Standing::SignedOut),
            Err(error) => Ok(unreachable(&error.0)),
        }
    }

    /// Signs in with `email` and `password`.
    pub async fn sign_in(&self, email: &str, password: &str) -> Result<Signed, Error> {
        let credentials = self.credentials(email, password);
        let started = self.cloud.sign_in(&credentials).await.map_err(said)?;
        self.start(started).await
    }

    /// What the invitation `code` is for: whom, and which org, if any.
    pub async fn look_up_invitation(&self, code: &str) -> Result<Invited, Error> {
        self.cloud.look_up_invitation(code).await.map_err(said)
    }

    /// Accepts the invitation `code` with `password`, signed in: creates the account it is made
    /// out to, or, when that email has one already, signs in to it. An org's code makes the user
    /// a member of that org, which becomes the one they work in; an account's code (ours,
    /// scripts/invite.sh) leaves them to create their first org.
    pub async fn accept_invitation(&self, code: &str, password: &str) -> Result<Signed, Error> {
        let invited = self.look_up_invitation(code).await?;
        if !invited.has_account {
            let started = self
                .cloud
                .create_account(code, password, &self.device)
                .await
                .map_err(said)?;
            return self.start(started).await;
        }
        let signed = self.sign_in(&invited.email, password).await?;
        match invited.org {
            Some(_) => self.join_org(code).await,
            None => Ok(signed),
        }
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
        // Who, and their orgs, asked at once.
        let (user, orgs) = tokio::join!(self.cloud.me(&token), self.cloud.orgs(&token));
        let (user, orgs) = (self.call(user)?, self.call(orgs)?);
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

    /// Who is signed in: their id and email, asked of the API.
    pub async fn me(&self) -> Result<User, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.me(&token).await)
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

    /// Makes an invitation to `org` for `email` with `role`, and its code, shown this once;
    /// admins only.
    pub async fn invite(&self, org: &str, email: &str, role: Role) -> Result<Made, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.invite(&token, org, email, role).await)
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

    /// Changes what `change` gives of the account (its name), and the account as it is now.
    pub async fn update_me(&self, change: &AccountChange) -> Result<User, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.update_me(&token, change).await)
    }

    /// Sets the account's picture to `jpeg` (pictures.rs, `square`), and the account.
    pub async fn set_picture(&self, jpeg: Vec<u8>) -> Result<User, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.set_picture(&token, jpeg).await)
    }

    /// Takes the account's picture off, so its initials show, and the account.
    pub async fn remove_picture(&self) -> Result<User, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.remove_picture(&token).await)
    }

    /// The picture of `user`, a member of `org`: its bytes and type.
    pub async fn member_picture(&self, org: &str, user: &str) -> Result<Fetched, Error> {
        let token = self.signed_token()?;
        self.call(self.cloud.member_picture(&token, org, user).await)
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
        self.presence.set(true);
        self.with_orgs(started.user, &token).await
    }

    /// `user` with their orgs, and the one this device works in: the one remembered, if they're
    /// still a member of it, else their first, which is remembered from now on.
    async fn with_orgs(&self, user: User, token: &str) -> Result<Signed, Error> {
        let orgs = self.call(self.cloud.orgs(token).await)?;
        self.signed(user, orgs)
    }

    /// `user` with their `orgs`, as [`Self::with_orgs`] does once it has read them.
    fn signed(&self, user: User, orgs: Vec<Org>) -> Result<Signed, Error> {
        let remembered = self.lock().as_ref().and_then(|saved| saved.org.clone());
        let org = active(remembered.as_deref(), &orgs);
        if org != remembered {
            self.remember_org(org.clone())?;
        }
        Ok(Signed { user, orgs, org })
    }

    /// Forgets this device's session, without asking the API: the first start after the update
    /// that moves the data to the cloud (backup.rs) opens signed out, for the user to sign in.
    pub fn sign_out_here(&self) -> Result<(), Error> {
        self.forget()
    }

    /// The org this device works in, on the API, as the signed-in user (remote/): what every
    /// action on the org's data calls. Refused while signed out, or before an org is chosen.
    pub fn remote(self: &Arc<Self>) -> Result<Remote, Error> {
        let saved = self.lock().clone();
        let Some(saved) = saved else {
            return Err(Error("You're signed out. Sign in again.".into()));
        };
        let Some(org) = saved.org else {
            return Err(Error("Choose the org you work in first.".into()));
        };
        Ok(Remote {
            account: Arc::clone(self),
            token: saved.token,
            org,
        })
    }

    /// Where this device's local data goes (backup.rs): the org it works in, as the signed-in
    /// user. `None` while signed out, or before they work in an org.
    pub fn importing(self: &Arc<Self>) -> Option<Remote> {
        self.remote().ok()
    }

    /// What this device is called in the user's sessions, and the chats' (remote/chats.rs).
    pub fn device(&self) -> &str {
        &self.device
    }

    /// The API's client.
    pub(crate) fn cloud(&self) -> &Cloud {
        &self.cloud
    }

    /// `result` as the app's error, forgetting the session when the API says it ended.
    pub(crate) fn checked<T>(&self, result: Result<T, Refused>) -> Result<T, Error> {
        self.call(result)
    }

    /// Forgets the session, after the API said it ended; a vault that can't be cleared is only
    /// logged, since the session is gone either way.
    pub(crate) fn forget_session(&self) {
        if let Err(error) = self.forget() {
            eprintln!("{error}");
        }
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
        self.presence.set(false);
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

fn unreachable(reason: &str) -> Standing {
    Standing::Unreachable {
        reason: reason.to_string(),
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

/// The API's import routes, as the signed-in user, into the org this device works in, from this
/// device: where the backup sends the local data (backup.rs). A 401 forgets the session, as
/// every call does.
impl Destination for Remote {
    async fn start(&self) -> Result<Import, Refused> {
        let cloud = self.account.cloud();
        let started = cloud
            .start_import(&self.token, &self.org, &self.account.device)
            .await;
        self.checked(started)
    }

    async fn send(
        &self,
        import: &str,
        table: Table,
        last: &str,
        rows: &[Value],
    ) -> Result<Landing, Refused> {
        let cloud = self.account.cloud();
        let sent = cloud
            .send_rows(&self.token, &self.org, import, table, last, rows)
            .await;
        self.checked(sent)
    }

    async fn missing(
        &self,
        import: &str,
        table: Table,
        ids: &[String],
    ) -> Result<Vec<String>, Refused> {
        let cloud = self.account.cloud();
        let missing = cloud
            .missing_rows(&self.token, &self.org, import, table, ids)
            .await;
        self.checked(missing)
    }

    async fn settings(&self, import: &str, settings: &Settings) -> Result<(), Refused> {
        let cloud = self.account.cloud();
        let filled = cloud
            .import_settings(&self.token, &self.org, import, settings)
            .await;
        self.checked(filled)
    }

    async fn finish(&self, import: &str) -> Result<(), Refused> {
        let cloud = self.account.cloud();
        let finished = cloud.finish_import(&self.token, &self.org, import).await;
        self.checked(finished)
    }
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

    // A session in the vault counts as signed in from the start, without asking the API (it may
    // be offline); none, signed out. Every clone of the handle reads the same.
    #[test]
    fn counts_a_kept_session_as_signed_in() {
        use crate::vault::Memory;

        let cloud = || Cloud::at("http://127.0.0.1:9");
        let kept = Saved {
            token: "q3Z".into(),
            org: None,
        };
        let signed_in = Account::new(cloud(), Box::new(Memory::holding(kept)));
        let signed_out = Account::new(cloud(), Box::new(Memory::default()));

        assert!(signed_in.presence().signed_in());
        assert!(!signed_out.presence().signed_in());

        // Held while its data moves to the cloud: signed in, but not acting.
        let handle = signed_in.presence();
        assert!(handle.active());
        handle.hold(true);
        assert!(handle.signed_in() && !signed_in.presence().active());
        handle.hold(false);
        assert!(handle.active());

        signed_in.forget().unwrap();
        assert!(!handle.signed_in() && !handle.active());
    }

    // A session the API can't be asked about (nothing listens on port 9) is unreachable, still
    // signed in; no session is signed out, without asking.
    #[tokio::test]
    async fn stands_unreachable_offline_and_signed_out_without_a_session() {
        use crate::vault::Memory;

        let kept = Saved {
            token: "q3Z".into(),
            org: None,
        };
        let offline = Account::new(
            Cloud::at("http://127.0.0.1:9"),
            Box::new(Memory::holding(kept)),
        );
        let none = Account::new(Cloud::at("http://127.0.0.1:9"), Box::new(Memory::default()));

        assert!(matches!(
            offline.standing().await.unwrap(),
            Standing::Unreachable { .. }
        ));
        assert!(offline.presence().signed_in());
        assert!(matches!(
            none.standing().await.unwrap(),
            Standing::SignedOut
        ));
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
    // vaults in memory: read and accept an account invitation from `./scripts/invite.sh`, create
    // an org, invite someone who accepts the code with only a password, change their role, see
    // the sessions, change the password, sign out.
    //
    //   ./scripts/invite.sh jane@example.com   # prints the code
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
        let omar = format!("omar-{stamp}@example.com");
        let password = "correct horse battery";
        let account = Account::new(Cloud::new(), Box::new(Memory::default()));

        let invited = account.look_up_invitation(&code).await.unwrap();
        assert!(invited.org.is_none() && !invited.has_account);
        let signed = account.accept_invitation(&code, password).await.unwrap();
        let jane = signed.user.email.clone();
        assert_eq!(
            (jane.as_str(), signed.org.as_deref()),
            (invited.email.as_str(), None)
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

        let made = account.invite(&org, &omar, Role::Member).await.unwrap();
        assert_eq!(account.invitations(&org).await.unwrap().len(), 1);
        let other = Account::new(Cloud::new(), Box::new(Memory::default()));
        let invited = other.look_up_invitation(&made.code).await.unwrap();
        assert_eq!(invited.org.map(|org| org.name).as_deref(), Some("Acme"));
        let joined = other.accept_invitation(&made.code, password).await.unwrap();
        assert_eq!(joined.org.as_deref(), Some(org.as_str()));
        assert_eq!(joined.user.email, omar);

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
        assert!(!account.presence().signed_in());
        assert!(matches!(
            account.standing().await.unwrap(),
            Standing::SignedOut
        ));
        assert!(matches!(
            other.standing().await.unwrap(),
            Standing::SignedIn(signed) if signed.user.email == omar
        ));
    }

    // The local database moves into the org on the API, chats and knowledge with it: the chat
    // shows its messages and image, its session on this device, and the saved page and upload
    // are the member's on every desktop.
    #[tokio::test]
    async fn moves_the_local_chats_and_knowledge_into_the_org() {
        use crate::backup::{Copy, local_settings, upload};
        use crate::db::Database;

        let test = crate::remote::tests::Test::new();
        let jane = test.admin("jane").await;
        let remote = jane.remote().unwrap();
        let dir = std::env::temp_dir().join(format!("xsocial-move-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::open(dir.join("xsocial.db")).unwrap();
        let chat = uuid::Uuid::new_v4().to_string();
        let link = uuid::Uuid::new_v4().to_string();
        db.connection()
            .execute_batch(&format!(
                "INSERT INTO chats (id, title, session_id, created_at, updated_at)
                     VALUES ('{chat}', 'Hi', 'session-1', 1, 2);
                 INSERT INTO messages (id, chat_id, role, text, created_at)
                     VALUES ('{chat}-m', '{chat}', 'user', 'Hi', 1);
                 INSERT INTO message_images (id, message_id, position, media_type, data)
                     VALUES ('{chat}-i', '{chat}-m', 0, 'image/png', x'89504e47');
                 INSERT INTO links (id, url, title, file, fetched_at, created_at)
                     VALUES ('{link}', 'https://janedoe.com/about', 'About', '{link}.md', 1, 1);"
            ))
            .unwrap();
        let knowledge = dir.join(crate::knowledge::FOLDER);
        std::fs::create_dir_all(knowledge.join("links")).unwrap();
        std::fs::create_dir_all(knowledge.join("files")).unwrap();
        std::fs::write(
            knowledge.join("links").join(format!("{link}.md")),
            "# About",
        )
        .unwrap();
        std::fs::write(knowledge.join("files").join("cv.md"), "# CV").unwrap();
        let path = dir.join("copy.db");
        db.connection()
            .execute("VACUUM INTO ?1", [path.to_string_lossy().to_string()])
            .unwrap();
        let copy = Copy::open(&path, &knowledge).unwrap();

        let outcomes = upload(&copy, &local_settings(&db).unwrap(), &remote, &|_, _| {})
            .await
            .unwrap();

        assert!(outcomes.iter().all(|outcome| outcome.skipped.is_empty()));
        let shown = remote.chat(&chat).await.unwrap().unwrap();
        assert_eq!(shown.messages.len(), 1);
        let session = shown.session.unwrap();
        assert_eq!(session.device, jane.device());
        let image = &shown.messages[0].images[0];
        assert_eq!(
            remote.image(&image.id).await.unwrap().unwrap().data,
            "iVBORw=="
        );
        let kept = remote.knowledge().await.unwrap();
        assert_eq!(kept.files[0].name, "cv.md");
        assert_eq!(kept.links[0].id, link);
        assert_eq!(remote.link_body(&link).await.unwrap().unwrap(), b"# About");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
