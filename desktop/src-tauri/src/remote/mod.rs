//! The org this device works in, on our API, as the signed-in user: what AppState's actions
//! (state.rs) and the background work call now that the org's data lives there (docs/cloud.md,
//! stage 10). A [`Remote`] is the session's token and the org, from the account (account.rs);
//! each domain adds its routes in a module of its own here, as an `impl Remote` block, with
//! the answers read into the app's own types, which the window and MCP keep receiving as before.
//!
//! Paths are the org's, `/v1/orgs/<org>/…`: `remote.get("/leads")` asks
//! `GET /v1/orgs/<org>/leads`. A 401 forgets the session, as every call to the API does, so the
//! window then shows the user signed out.

pub mod analytics;
pub mod annotations;
pub mod assets;
pub mod channels;
pub mod chats;
pub mod collection;
pub mod companies;
pub mod diffs;
pub mod engagements;
pub mod github;
pub mod ideas;
pub mod issues;
pub mod keys;
pub mod knowledge;
pub mod leads;
pub mod notes;
pub mod projects;
pub mod proposals;
pub mod publications;
pub mod pulls;
pub mod refs;
pub mod review;
pub mod schedules;
pub mod settings;
pub mod skills;
pub mod socials;
pub mod stages;
pub mod strategy;
pub mod tagging;
pub mod tags;
pub mod views;
pub mod visits;

use std::sync::Arc;

use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::account::Account;
use crate::cloud::{Refused, segment};
use crate::state::Error;

/// The org `org` on the API, as the session `token` of `account`: a handle to keep as long as
/// needed and clone at will, as a run's checks each take one into a task of their own.
#[derive(Clone)]
pub struct Remote {
    pub(crate) account: Arc<Account>,
    pub(crate) token: String,
    pub(crate) org: String,
}

impl Remote {
    /// The org's id.
    pub fn org(&self) -> &str {
        &self.org
    }

    /// `GET` the org's `path`, its answer read as `T`.
    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        self.json(Method::GET, path, None).await
    }

    /// `POST` `body` to the org's `path`, its answer read as `T`.
    pub async fn post<T: DeserializeOwned>(&self, path: &str, body: Value) -> Result<T, Error> {
        self.json(Method::POST, path, Some(body)).await
    }

    /// `PUT` `body` to the org's `path`, its answer read as `T`.
    pub async fn put<T: DeserializeOwned>(&self, path: &str, body: Value) -> Result<T, Error> {
        self.json(Method::PUT, path, Some(body)).await
    }

    /// `GET` the org's `path`, `None` when it isn't there (404): one run, one proposal.
    pub async fn maybe<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, Error> {
        match self.call(Method::GET, path, None).await {
            Err(Refused::NotFound(_)) => Ok(None),
            answer => self.account.checked(answer).map(Some),
        }
    }

    /// `PUT` `body` to the org's `path`, `None` when what it names isn't there (404).
    pub async fn put_or_missing<T: DeserializeOwned>(
        &self,
        path: &str,
        body: Value,
    ) -> Result<Option<T>, Error> {
        match self.call(Method::PUT, path, Some(body)).await {
            Err(Refused::NotFound(_)) => Ok(None),
            answer => self.account.checked(answer).map(Some),
        }
    }

    /// `POST` `body` to the org's `path`, `None` when what it names isn't there (404): leads
    /// linked to a company removed meanwhile.
    pub async fn post_or_missing<T: DeserializeOwned>(
        &self,
        path: &str,
        body: Value,
    ) -> Result<Option<T>, Error> {
        match self.call(Method::POST, path, Some(body)).await {
            Err(Refused::NotFound(_)) => Ok(None),
            answer => self.account.checked(answer).map(Some),
        }
    }

    /// `POST` `body` to the org's `path`, or the API's word for why it can't be done now (a
    /// 409): a run while another is under way, a retry of what didn't fail.
    pub async fn attempt<T: DeserializeOwned>(
        &self,
        path: &str,
        body: Value,
    ) -> Result<Result<T, String>, Error> {
        match self.call(Method::POST, path, Some(body)).await {
            Err(Refused::Conflict(why)) => Ok(Err(why)),
            answer => self.account.checked(answer).map(Ok),
        }
    }

    /// `POST` `body` to the org's `path`, its answer read as `T`, or `None` when it answers
    /// nothing (204): no proposal waiting to be written.
    pub async fn post_or_nothing<T: DeserializeOwned>(
        &self,
        path: &str,
        body: Value,
    ) -> Result<Option<T>, Error> {
        let path = self.path(path);
        let answer = self
            .account
            .cloud()
            .json_or_nothing(Method::POST, &path, &self.token, Some(body))
            .await;
        self.account.checked(answer)
    }

    /// `method` with `body` on the org's `path`, which answers nothing (204).
    pub async fn done(&self, method: Method, path: &str, body: Value) -> Result<(), Error> {
        let path = self.path(path);
        let done = self
            .account
            .cloud()
            .empty(method, &path, &self.token, Some(body))
            .await;
        self.account.checked(done)
    }

    /// `DELETE` the org's `path`; whether there was one to delete (a 404 is `false`).
    pub async fn removed(&self, path: &str) -> Result<bool, Error> {
        let path = self.path(path);
        let done = self
            .account
            .cloud()
            .empty(Method::DELETE, &path, &self.token, None)
            .await;
        match done {
            Err(Refused::NotFound(_)) => Ok(false),
            done => self.account.checked(done).map(|()| true),
        }
    }

    /// `method` on the org's `path` with `body`, its answer read as `T`.
    async fn json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T, Error> {
        let answer = self.call(method, path, body).await;
        self.account.checked(answer)
    }

    /// `method` on the org's `path` with `body`, the API's own refusal kept.
    async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T, Refused> {
        let path = self.path(path);
        self.account
            .cloud()
            .json(method, &path, &self.token, body)
            .await
    }

    /// The API's path of the org's `path`: "/leads" → "/v1/orgs/<org>/leads".
    fn path(&self, path: &str) -> String {
        format!("/v1/orgs/{}{path}", segment(&self.org))
    }

    /// `result`, forgetting the session when the API says it ended; for the calls that keep the
    /// API's own refusal (the backup's, backup.rs).
    pub(crate) fn checked<T>(&self, result: Result<T, Refused>) -> Result<T, Refused> {
        if let Err(Refused::SignedOut(_)) = &result {
            self.account.forget_session();
        }
        result
    }
}

/// A path with its query: the pairs whose value is given, each escaped, in order.
///
/// ```text
/// query("/leads", &[("search", Some("jane doe")), ("from", None), ("limit", Some("50"))])
///   → "/leads?search=jane%20doe&limit=50"
/// query("/leads", &[("from", None)]) → "/leads"
/// ```
pub fn query(path: &str, pairs: &[(&str, Option<String>)]) -> String {
    let given: Vec<String> = pairs
        .iter()
        .filter_map(|(name, value)| value.as_ref().map(|value| (name, value)))
        .map(|(name, value)| format!("{name}={}", segment(value)))
        .collect();
    if given.is_empty() {
        return path.to_string();
    }
    format!("{path}?{}", given.join("&"))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::cloud::{Cloud, Role};
    use crate::vault::Memory;
    use xsocial_testing::people::{PASSWORD, code, email};

    /// A test on the API every test shares (packages/testing, `shared`), with a number of its
    /// own, so its people ("jane-7@example.com") and their orgs are its own.
    pub struct Test {
        n: u32,
    }

    impl Test {
        /// A test with a number of its own, the shared API started first if no test has yet.
        pub fn new() -> Self {
            xsocial_testing::shared();
            Self {
                n: xsocial_testing::number(),
            }
        }

        /// `name` ("jane", "omar", … packages/testing's PEOPLE) signed in, in a vault of their
        /// own, with no org yet: their account created with the invitation made out to them.
        pub async fn person(&self, name: &str) -> Arc<Account> {
            let account = Arc::new(Account::new(
                Cloud::at(xsocial_testing::shared().base()),
                Box::new(Memory::default()),
            ));
            account
                .accept_invitation(&code(self.n, name), PASSWORD)
                .await
                .expect("the seeded invitation makes the account");
            account
        }

        /// `name` signed in, admin of an org of their own, "Acme", which they work in.
        pub async fn admin(&self, name: &str) -> Arc<Account> {
            let account = self.person(name).await;
            account.create_org("Acme").await.expect("the org is made");
            account
        }

        /// `name` signed in as a member (`role`) of the org `admin` works in, working in it.
        pub async fn member(&self, admin: &Arc<Account>, name: &str, role: Role) -> Arc<Account> {
            let account = self.person(name).await;
            let org = admin.remote().expect("the admin works in an org");
            let made = admin
                .invite(org.org(), &self.email(name), role)
                .await
                .expect("the admin invites");
            account.join_org(&made.code).await.expect("they join");
            account
        }

        /// This test's `name`'s email: "jane-7@example.com".
        pub fn email(&self, name: &str) -> String {
            email(self.n, name)
        }
    }

    // An org's member works on its data as its admin does: the same leads, whoever added them.
    #[tokio::test]
    async fn works_in_the_org_with_its_other_members() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let added = jane
            .remote()
            .unwrap()
            .add_leads("linkedin.com/in/lina", &[])
            .await
            .unwrap();

        let theirs = omar.remote().unwrap();
        let leads = theirs.leads().await.unwrap();

        assert_eq!(theirs.org(), jane.remote().unwrap().org());
        assert_eq!(leads, added.leads);
    }

    #[test]
    fn writes_a_query_of_the_values_given() {
        assert_eq!(
            query(
                "/leads",
                &[
                    ("search", Some("jane doe".into())),
                    ("from", None),
                    ("limit", Some("50".into())),
                ],
            ),
            "/leads?search=jane%20doe&limit=50"
        );
        assert_eq!(query("/leads", &[("from", None)]), "/leads");
    }
}
