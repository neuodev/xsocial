//! The org's social accounts on the API (api/src/socials.rs; docs/publora.md, §3): every account
//! its Publora keys reach, once per org, with whose each is, read into the app's types
//! (models/socials.rs).

use serde::Deserialize;
use serde_json::json;
use xsocial_core::channels::Owner;

use crate::cloud::segment;
use crate::models::socials::{AccountFilter, PubloraAccount};
use crate::remote::{Remote, query};
use crate::state::Error;

/// `GET …/publora/accounts`'s answer.
#[derive(Deserialize)]
struct AccountList {
    accounts: Vec<PubloraAccount>,
}

impl Remote {
    /// The org's accounts by name, as `filter` narrows them; the API syncs the keys due first
    /// (each at most every 10 minutes).
    pub async fn publora_accounts(
        &self,
        filter: &AccountFilter,
    ) -> Result<Vec<PubloraAccount>, Error> {
        let path = query(
            "/publora/accounts",
            &[
                (
                    "platform",
                    filter
                        .platform
                        .map(|platform| platform.as_str().to_string()),
                ),
                ("key", filter.key.clone()),
            ],
        );
        let account_list: AccountList = self.get(&path).await?;
        Ok(account_list.accounts)
    }

    /// Makes `owner` whose the account `id` is (the org, or a member of it), or nobody's for
    /// `None`; the account, with its owner. An admin sets any; a member only takes an account
    /// nobody has as their own, or lets theirs go: the API refuses the rest (403).
    pub async fn set_publora_account_owner(
        &self,
        id: &str,
        owner: Option<&Owner>,
    ) -> Result<PubloraAccount, Error> {
        let path = format!("/publora/accounts/{}/owner", segment(id));
        self.put(&path, json!({ "owner": owner })).await
    }
}

#[cfg(test)]
mod tests {
    use crate::cloud::Role;
    use crate::models::socials::AccountFilter;
    use crate::remote::tests::Test;
    use xsocial_core::channels::{Owner, Platform};

    // Two keys reach Jane (the shared stand-in: packages/testing/src/publora.rs), one account
    // with both; a member takes Tom, whom only the agency's key reaches, as theirs.
    #[tokio::test]
    async fn lists_each_account_once_and_sets_whose_it_is() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_jane = jane.remote().unwrap();
        let as_omar = omar.remote().unwrap();
        as_jane
            .add_publora_key("Acme", "key-desktop-accounts")
            .await
            .unwrap();
        as_jane
            .add_publora_key("Agency", "key-desktop-agency-accounts")
            .await
            .unwrap();

        let linkedin_accounts = as_omar
            .publora_accounts(&AccountFilter {
                platform: Some(Platform::Linkedin),
                key: None,
            })
            .await
            .unwrap();
        let platform_ids: Vec<&str> = linkedin_accounts
            .iter()
            .map(|account| account.platform_id.as_str())
            .collect();
        assert_eq!(platform_ids, ["linkedin-jane", "linkedin-tom"]);
        assert_eq!(
            linkedin_accounts[0].key_ids.len(),
            2,
            "both keys reach Jane"
        );

        let omar_owner = Owner::Member {
            member_id: omar.me().await.unwrap().id,
        };
        let taken_account = as_omar
            .set_publora_account_owner(&linkedin_accounts[1].id, Some(&omar_owner))
            .await
            .unwrap();
        assert_eq!(taken_account.owner, Some(omar_owner));
    }
}
