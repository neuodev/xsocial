//! The org's strategy and each member's, on the API (api/src/strategy.rs; docs/strategy.md): the
//! org's, which every member reads and its admins save, and each member's own, which they save
//! and every member reads; every save a version. The answers are packages/core's
//! (`strategy::versions`), as the API writes them.

use serde_json::json;
use xsocial_core::strategy::member::MemberStrategy;
use xsocial_core::strategy::org::Strategy;
use xsocial_core::strategy::versions::{History, Versioned};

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
}
