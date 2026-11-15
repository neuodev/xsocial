//! The org's advocates on the API (api/src/advocates.rs; docs/advocacy.md, §3): chosen from the
//! org's accounts, each with what they commit to; an admin manages any, a member only their own
//! account's. Read into the app's types (models/advocates.rs).

use serde::Deserialize;
use serde_json::json;

use crate::cloud::segment;
use crate::models::advocates::{Advocate, AdvocateChange};
use crate::remote::Remote;
use crate::state::Error;

/// What the advocates routes answer: some of the org's advocates.
#[derive(Deserialize)]
struct AdvocateList {
    advocates: Vec<Advocate>,
}

impl Remote {
    /// The org's advocates, by their account's name.
    pub async fn advocates(&self) -> Result<Vec<Advocate>, Error> {
        let advocate_list: AdvocateList = self.get("/advocates").await?;
        Ok(advocate_list.advocates)
    }

    /// Makes each of the org's LinkedIn accounts `account_ids` an advocate, every part on; those
    /// already one stay as they are. The advocates of those accounts. Refused for an account
    /// that isn't one of the org's on LinkedIn (400), or a member's choosing one not theirs
    /// (403).
    pub async fn add_advocates(&self, account_ids: &[String]) -> Result<Vec<Advocate>, Error> {
        let advocate_list: AdvocateList = self
            .post("/advocates", json!({ "accountIds": account_ids }))
            .await?;
        Ok(advocate_list.advocates)
    }

    /// Changes the advocate `id` as `change` says; the advocate as it is then. Refused for every
    /// part off (400), or a member's changing one not theirs (403).
    pub async fn update_advocate(
        &self,
        id: &str,
        change: &AdvocateChange,
    ) -> Result<Advocate, Error> {
        let path = format!("/advocates/{}", segment(id));
        let change_body = serde_json::to_value(change)
            .map_err(|error| Error(format!("the advocate's change could not be sent: {error}")))?;
        self.put(&path, change_body).await
    }

    /// Removes the advocate `id`; false when the org has none such. Refused for a member's
    /// removing one not theirs (403).
    pub async fn remove_advocate(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/advocates/{}", segment(id))).await
    }
}

#[cfg(test)]
mod tests {
    use crate::cloud::Role;
    use crate::models::advocates::AdvocateChange;
    use crate::models::socials::AccountFilter;
    use crate::remote::tests::Test;
    use xsocial_core::channels::Platform;

    // The admin chooses every LinkedIn account the agency's key reaches (Jane and Tom: the
    // shared stand-in, packages/testing/src/publora.rs); a member lists them but changes none
    // not theirs; the admin opts Tom out of reposts and removes Jane.
    #[tokio::test]
    async fn chooses_changes_and_removes_the_orgs_advocates() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_jane = jane.remote().unwrap();
        let as_omar = omar.remote().unwrap();
        as_jane
            .add_publora_key("Agency", "key-desktop-agency-advocates")
            .await
            .unwrap();
        let account_ids: Vec<String> = as_jane
            .publora_accounts(&AccountFilter {
                platform: Some(Platform::Linkedin),
                key: None,
            })
            .await
            .unwrap()
            .into_iter()
            .map(|account| account.id)
            .collect();

        let chosen_advocates = as_jane.add_advocates(&account_ids).await.unwrap();
        assert_eq!(chosen_advocates.len(), 2);
        assert!(chosen_advocates.iter().all(|advocate| advocate.reposts));
        assert_eq!(as_omar.advocates().await.unwrap(), chosen_advocates);

        let without_reposts = AdvocateChange {
            reposts: Some(false),
            ..AdvocateChange::default()
        };
        assert!(
            as_omar
                .update_advocate(&chosen_advocates[1].id, &without_reposts)
                .await
                .is_err(),
            "not his"
        );
        let tom_advocate = as_jane
            .update_advocate(&chosen_advocates[1].id, &without_reposts)
            .await
            .unwrap();
        assert!(!tom_advocate.reposts && tom_advocate.reacts);

        assert!(
            as_jane
                .remove_advocate(&chosen_advocates[0].id)
                .await
                .unwrap()
        );
        assert!(
            !as_jane
                .remove_advocate(&chosen_advocates[0].id)
                .await
                .unwrap()
        );
        assert_eq!(as_omar.advocates().await.unwrap(), [tom_advocate]);
    }
}
