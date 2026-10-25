//! The org's strategy and each member's, on the API (api/src/strategy.rs; docs/strategy.md): the
//! org's, which every member reads and its admins save, and each member's own, which they save
//! and every member reads; every save a version. The answers are packages/core's
//! (`strategy::versions`), as the API writes them.

use serde_json::json;
use xsocial_core::strategy::member::MemberStrategy;
use xsocial_core::strategy::org::Strategy;
use xsocial_core::strategy::versions::{Draft, History, Versioned};

use crate::cloud::segment;
use crate::remote::{Remote, query};
use crate::state::Error;

impl Remote {
    /// The org's strategy, as last saved: empty, of no version, until an admin saves it.
    pub async fn strategy(&self) -> Result<Versioned<Strategy>, Error> {
        self.get("/strategy").await
    }

    /// Saves `strategy` as the org's, whole (admins only); unchanged, it keeps no new version.
    pub async fn save_strategy(&self, strategy: &Strategy) -> Result<Versioned<Strategy>, Error> {
        self.put("/strategy", json!(strategy)).await
    }

    /// Up to `limit` of the org's strategy's versions, the latest first, from the version `from`
    /// on (the previous page's `next`).
    pub async fn strategy_versions(
        &self,
        from: Option<&str>,
        limit: u32,
    ) -> Result<History<Strategy>, Error> {
        self.get(&versions("/strategy/versions", from, limit)).await
    }

    /// Deletes the org's strategy's version `id`, an older one (admins only): false for no
    /// version of the org's. The latest is refused, with why.
    pub async fn delete_strategy_version(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/strategy/versions/{}", segment(id)))
            .await
    }

    /// Deletes the member's own strategy's older version `id`, as the org's above.
    pub async fn delete_own_strategy_version(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/me/strategy/versions/{}", segment(id)))
            .await
    }

    /// The member's own strategy, as last saved: empty, of no version, until they save it.
    pub async fn own_strategy(&self) -> Result<Versioned<MemberStrategy>, Error> {
        self.get("/me/strategy").await
    }

    /// Saves `strategy` as the member's own, whole; unchanged, it keeps no new version.
    pub async fn save_own_strategy(
        &self,
        strategy: &MemberStrategy,
    ) -> Result<Versioned<MemberStrategy>, Error> {
        self.put("/me/strategy", json!(strategy)).await
    }

    /// Up to `limit` of the member's own strategy's versions, the latest first, from `from` on.
    pub async fn own_strategy_versions(
        &self,
        from: Option<&str>,
        limit: u32,
    ) -> Result<History<MemberStrategy>, Error> {
        self.get(&versions("/me/strategy/versions", from, limit))
            .await
    }

    /// What the admins are editing of the org's strategy (admins only); `None` when nothing is.
    pub async fn strategy_draft(&self) -> Result<Option<Draft<Strategy>>, Error> {
        self.get("/strategy/draft").await
    }

    /// Saves `strategy` as what the admins are editing of the org's, whole, not held to its
    /// limits (admins only); answers the draft as saved.
    pub async fn save_strategy_draft(
        &self,
        strategy: &Strategy,
    ) -> Result<Option<Draft<Strategy>>, Error> {
        self.put("/strategy/draft", json!(strategy)).await
    }

    /// Drops what the admins were editing of the org's strategy (admins only).
    pub async fn discard_strategy_draft(&self) -> Result<(), Error> {
        self.removed("/strategy/draft").await.map(drop)
    }

    /// What the member is editing of their own strategy; `None` when nothing is.
    pub async fn own_strategy_draft(&self) -> Result<Option<Draft<MemberStrategy>>, Error> {
        self.get("/me/strategy/draft").await
    }

    /// Saves `strategy` as what the member is editing of their own, whole, not held to its limits.
    pub async fn save_own_strategy_draft(
        &self,
        strategy: &MemberStrategy,
    ) -> Result<Option<Draft<MemberStrategy>>, Error> {
        self.put("/me/strategy/draft", json!(strategy)).await
    }

    /// Drops what the member was editing of their own strategy.
    pub async fn discard_own_strategy_draft(&self) -> Result<(), Error> {
        self.removed("/me/strategy/draft").await.map(drop)
    }

    /// The strategy of the org's member `member` (a user id); `None` for someone not in it.
    pub async fn member_strategy(
        &self,
        member: &str,
    ) -> Result<Option<Versioned<MemberStrategy>>, Error> {
        self.maybe(&format!("/members/{}/strategy", segment(member)))
            .await
    }
}

/// A page of versions' path: `versions("/strategy/versions", Some("v3"), 20)` →
/// "/strategy/versions?from=v3&limit=20".
fn versions(path: &str, from: Option<&str>, limit: u32) -> String {
    query(
        path,
        &[
            ("from", from.map(str::to_string)),
            ("limit", Some(limit.to_string())),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::Role;
    use crate::remote::tests::Test;
    use xsocial_core::strategy::voice::Trait;

    // The admin saves the org's strategy, which a member reads; the member saves their own,
    // which the admin reads; each save a version, paged through.
    #[tokio::test]
    async fn saves_and_reads_the_orgs_strategy_and_each_members() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_jane = jane.remote().unwrap();
        let as_omar = omar.remote().unwrap();

        assert_eq!(as_omar.strategy().await.unwrap().version, None);
        let mut strategy = Strategy::default();
        strategy.positioning.category = Some("payroll software".to_string());
        as_jane.save_strategy(&strategy).await.unwrap();
        strategy.style.avoid = vec!["game-changer".to_string()];
        let saved = as_jane.save_strategy(&strategy).await.unwrap();
        assert_eq!(saved.version.map(|version| version.number), Some(2));
        assert_eq!(as_omar.strategy().await.unwrap().strategy, strategy);
        assert!(
            as_omar.save_strategy(&strategy).await.is_err(),
            "admins only"
        );

        let page = as_omar.strategy_versions(None, 1).await.unwrap();
        assert_eq!(page.versions.len(), 1);
        let rest = as_omar
            .strategy_versions(page.next.as_deref(), 1)
            .await
            .unwrap();
        assert_eq!(
            rest.versions[0].strategy.positioning.category.as_deref(),
            Some("payroll software")
        );
        assert_eq!(rest.next, None);

        let mut own = MemberStrategy::default();
        own.voice.traits = vec![Trait {
            is: "warm".to_string(),
            is_not: Some("cute".to_string()),
            example: None,
        }];
        as_omar.save_own_strategy(&own).await.unwrap();
        let omar_id = jane
            .members(as_jane.org())
            .await
            .unwrap()
            .into_iter()
            .find(|member| member.email == test.email("omar"))
            .unwrap()
            .user_id;
        let read = as_jane.member_strategy(&omar_id).await.unwrap().unwrap();
        assert_eq!(read.strategy, own);
        assert_eq!(
            as_omar
                .own_strategy_versions(None, 10)
                .await
                .unwrap()
                .versions
                .len(),
            1
        );
        assert!(as_jane.member_strategy("no-one").await.unwrap().is_none());
    }

    // What is edited is drafted, saved over and over, until it is published as the next version
    // or discarded; the org's is its admins' alone.
    #[tokio::test]
    async fn drafts_a_strategy_until_it_is_published_or_discarded() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_jane = jane.remote().unwrap();
        let as_omar = omar.remote().unwrap();

        assert_eq!(as_jane.strategy_draft().await.unwrap(), None);
        let mut strategy = Strategy::default();
        strategy.positioning.category = Some("payroll software".to_string());
        let drafted = as_jane.save_strategy_draft(&strategy).await.unwrap();
        assert_eq!(
            drafted.map(|draft| draft.based_on),
            Some(None),
            "never published"
        );
        assert!(as_omar.strategy_draft().await.is_err(), "admins only");
        as_jane.save_strategy(&strategy).await.unwrap();
        assert_eq!(as_jane.strategy_draft().await.unwrap(), None, "published");

        let own = MemberStrategy {
            role: Some("Sales".to_string()),
            ..MemberStrategy::default()
        };
        as_omar.save_own_strategy_draft(&own).await.unwrap();
        let read = as_omar.own_strategy_draft().await.unwrap();
        assert_eq!(read.map(|draft| draft.strategy), Some(own));
        as_omar.discard_own_strategy_draft().await.unwrap();
        assert_eq!(as_omar.own_strategy_draft().await.unwrap(), None);
    }

    // An older version is deleted, once; the current one is refused, with why.
    #[tokio::test]
    async fn deletes_an_older_version_never_the_current_one() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let as_jane = jane.remote().unwrap();
        let mut strategy = Strategy::default();
        let older = as_jane.save_strategy(&strategy).await.unwrap();
        strategy.positioning.category = Some("payroll software".to_string());
        let current = as_jane.save_strategy(&strategy).await.unwrap();
        let id = |versioned: &Versioned<Strategy>| versioned.version.clone().unwrap().id;

        assert!(as_jane.delete_strategy_version(&id(&older)).await.unwrap());
        assert!(
            !as_jane.delete_strategy_version(&id(&older)).await.unwrap(),
            "gone"
        );
        let refused = as_jane.delete_strategy_version(&id(&current)).await;
        assert_eq!(
            refused.unwrap_err().0,
            "The current version can't be deleted: publish another one first."
        );
    }
}
