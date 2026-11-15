//! A publication's boost on the API (api/src/boosts.rs; docs/advocacy.md, §4): its advocates'
//! parts on each LinkedIn post, read, and one taken off its post or tried again, read into the
//! app's types (models/boosts.rs).

use serde::Deserialize;
use serde_json::json;

use crate::cloud::segment;
use crate::models::boosts::BoostPart;
use crate::remote::Remote;
use crate::state::Error;

/// What the boost routes answer: a publication's boost, every part of it.
#[derive(Deserialize)]
struct Boost {
    parts: Vec<BoostPart>,
}

impl Remote {
    /// Every part of the publication `publication`'s boost, on each channel, finished ones
    /// included; none for one never boosted.
    pub async fn publication_boost(&self, publication: &str) -> Result<Vec<BoostPart>, Error> {
        let path = format!("/publications/{}/boost", segment(publication));
        let boost: Boost = self.get(&path).await?;
        Ok(boost.parts)
    }

    /// Takes the waiting boost part `id` off its post; its publication's boost then. Refused
    /// (409) for one no longer waiting.
    pub async fn cancel_boost_part(&self, id: &str) -> Result<Vec<BoostPart>, Error> {
        let path = format!("/boost-parts/{}/cancel", segment(id));
        let boost: Boost = self.post(&path, json!({})).await?;
        Ok(boost.parts)
    }

    /// Tries the failed boost part `id` again, due now; its publication's boost then. Refused
    /// (409) for one that didn't fail, or one waiting on the post again already.
    pub async fn retry_boost_part(&self, id: &str) -> Result<Vec<BoostPart>, Error> {
        let path = format!("/boost-parts/{}/retry", segment(id));
        let boost: Boost = self.post(&path, json!({})).await?;
        Ok(boost.parts)
    }
}

#[cfg(test)]
mod tests {
    use crate::models::engagements::Content;
    use crate::models::schedules::Status;
    use crate::models::socials::AccountFilter;
    use crate::remote::tests::Test;
    use serde_json::json;
    use xsocial_core::channels::Platform;

    // The agency's key reaches Jane and Tom (the shared stand-in); both chosen as advocates, a
    // post scheduled on Tom's LinkedIn plans Jane's like and repost; her repost is taken off it.
    #[tokio::test]
    async fn reads_a_boost_and_takes_one_part_off_its_post() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let as_jane = jane.remote().unwrap();
        as_jane
            .add_publora_key("Agency", "key-desktop-agency-boosts")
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
        as_jane.add_advocates(&account_ids).await.unwrap();
        let drafted: serde_json::Value = as_jane
            .post(
                "/publications",
                json!({ "content": "We shipped it.", "channels": ["linkedin-tom"] }),
            )
            .await
            .unwrap();
        let publication = drafted["id"].as_str().unwrap().to_string();
        let tomorrow = chrono::Utc::now().timestamp_millis() + 24 * 60 * 60 * 1000;
        let _: serde_json::Value = as_jane
            .post(
                &format!("/publications/{publication}/schedule"),
                json!({ "at": tomorrow }),
            )
            .await
            .unwrap();

        let boost = as_jane.publication_boost(&publication).await.unwrap();
        assert_eq!(boost.len(), 2, "Jane's like and repost on Tom's post");
        let repost = boost
            .iter()
            .find(|part| part.content == Content::Repost)
            .unwrap();
        let after = as_jane.cancel_boost_part(&repost.id).await.unwrap();
        let cancelled = after.iter().find(|part| part.id == repost.id).unwrap();
        assert_eq!(cancelled.status, Status::Cancelled);
        assert!(as_jane.cancel_boost_part(&repost.id).await.is_err());
    }
}
