//! The org's Publora keys on the API (api/src/keys.rs; docs/publora.md, §2): every one the
//! org's, brought, renamed, replaced, published through and removed by its admins, listed by
//! every member, read into the app's types (models/keys.rs).

use serde::Deserialize;
use serde_json::json;

use crate::cloud::segment;
use crate::models::keys::{AddedKey, KeyChange, PubloraKey};
use crate::remote::Remote;
use crate::state::Error;

/// `GET …/publora/keys`'s answer.
#[derive(Deserialize)]
struct KeyList {
    keys: Vec<PubloraKey>,
}

impl Remote {
    /// The org's Publora keys, in the order they were brought.
    pub async fn publora_keys(&self) -> Result<Vec<PubloraKey>, Error> {
        let key_list: KeyList = self.get("/publora/keys").await?;
        Ok(key_list.keys)
    }

    /// Brings the key `value` into the org as `name`, for its admins (403 for a member); it, and
    /// the org's keys of the same value. The org's first key publishes; its accounts are read at
    /// once. Refused (409) for a name the org has already.
    pub async fn add_publora_key(&self, name: &str, value: &str) -> Result<AddedKey, Error> {
        self.post("/publora/keys", json!({ "name": name, "key": value }))
            .await
    }

    /// Renames the key `id`, replaces its value, or makes it the one the org publishes through,
    /// as `change` says, for the org's admins; the key as it is then.
    pub async fn update_publora_key(
        &self,
        id: &str,
        change: &KeyChange,
    ) -> Result<PubloraKey, Error> {
        let path = format!("/publora/keys/{}", segment(id));
        let change_body = serde_json::to_value(change)
            .map_err(|error| Error(format!("the key's change could not be sent: {error}")))?;
        self.put(&path, change_body).await
    }

    /// Removes the key `id`, for the org's admins; false when the org has none such.
    pub async fn delete_publora_key(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/publora/keys/{}", segment(id)))
            .await
    }

    /// Reads the key `id`'s accounts from its Publora now, for any member; the key as its sync
    /// left it (`refused` when Publora refused it).
    pub async fn sync_publora_key(&self, id: &str) -> Result<PubloraKey, Error> {
        let path = format!("/publora/keys/{}/sync", segment(id));
        self.post(&path, json!({})).await
    }
}

#[cfg(test)]
mod tests {
    use crate::cloud::Role;
    use crate::models::keys::{KeyChange, KeyStatus};
    use crate::remote::tests::Test;

    // An admin brings two keys, the first publishing; the same value again is told which it is
    // the same as; a member lists them, brings none, and syncs one.
    #[tokio::test]
    async fn brings_lists_and_syncs_the_orgs_keys() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_jane = jane.remote().unwrap();
        let as_omar = omar.remote().unwrap();

        let acme_key = as_jane
            .add_publora_key("Acme", "key-desktop-keys")
            .await
            .unwrap();
        assert!(acme_key.key.publishes, "the org's first");
        assert_eq!(acme_key.key.status, KeyStatus::Working);
        let acme_again = as_jane
            .add_publora_key("Acme 2", "key-desktop-keys")
            .await
            .unwrap();
        assert_eq!(acme_again.same_as, std::slice::from_ref(&acme_key.key));
        assert!(
            as_omar
                .add_publora_key("Mine", "key-desktop-omar")
                .await
                .is_err(),
            "admins only"
        );

        let listed_keys = as_omar.publora_keys().await.unwrap();
        assert_eq!(listed_keys.len(), 2);
        let renamed_key = as_jane
            .update_publora_key(
                &acme_again.key.id,
                &KeyChange {
                    name: Some("Agency".to_string()),
                    ..KeyChange::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(renamed_key.name, "Agency");
        let synced_key = as_omar.sync_publora_key(&acme_key.key.id).await.unwrap();
        assert_eq!(synced_key.status, KeyStatus::Working);

        assert!(as_jane.delete_publora_key(&renamed_key.id).await.unwrap());
        assert!(!as_jane.delete_publora_key(&renamed_key.id).await.unwrap());
        assert_eq!(as_omar.publora_keys().await.unwrap().len(), 1);
    }
}
