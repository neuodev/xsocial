//! A publication's boost on the API (api/src/boosts.rs; docs/advocacy.md, §4): read, chosen
//! (boosted or not, which advocates' parts it leaves out), and one part taken off its post or
//! tried again, each answering the boost, read into the app's type (models/boosts.rs).

use serde_json::json;

use crate::cloud::segment;
use crate::models::boosts::{Boost, BoostChoice};
use crate::remote::Remote;
use crate::state::Error;

impl Remote {
    /// The publication `publication`'s boost: boosted or not, the parts it leaves out, and every
    /// part planned on each channel, finished ones included; none before it is scheduled.
    pub async fn publication_boost(&self, publication: &str) -> Result<Boost, Error> {
        let path = format!("/publications/{}/boost", segment(publication));
        self.get(&path).await
    }

    /// Writes `choice` over the publication `publication`'s boost, whole; its boost then, the
    /// API having applied it to what is planned. Refused (400) for a skip naming no advocate.
    pub async fn set_publication_boost(
        &self,
        publication: &str,
        choice: &BoostChoice,
    ) -> Result<Boost, Error> {
        let path = format!("/publications/{}/boost", segment(publication));
        let choice_body = serde_json::to_value(choice)
            .map_err(|error| Error(format!("the boost's choice could not be sent: {error}")))?;
        self.put(&path, choice_body).await
    }

    /// Takes the waiting boost part `id` off its post, leaving it out from then on; its
    /// publication's boost then. Refused (409) for one no longer waiting.
    pub async fn cancel_boost_part(&self, id: &str) -> Result<Boost, Error> {
        let path = format!("/boost-parts/{}/cancel", segment(id));
        self.post(&path, json!({})).await
    }

    /// Tries the failed boost part `id` again, due now; its publication's boost then. Refused
    /// (409) for one that didn't fail, or one waiting on the post again already.
    pub async fn retry_boost_part(&self, id: &str) -> Result<Boost, Error> {
        let path = format!("/boost-parts/{}/retry", segment(id));
        self.post(&path, json!({})).await
    }
}

#[cfg(test)]
mod tests {
    use crate::models::advocates::AdvocateChange;
    use crate::models::boosts::{BoostChoice, Skip};
    use crate::models::engagements::{Content, Part};
    use crate::models::schedules::Status;
    use crate::models::socials::AccountFilter;
    use crate::remote::tests::Test;
    use serde_json::json;
    use xsocial_core::channels::Platform;

    // The agency's key reaches Jane and Tom (the shared stand-in); both chosen as advocates, a
    // post on Tom's LinkedIn, its boost turned off on the draft then on again, plans Jane's like
    // and repost once scheduled; her repost is taken off it, and left out from then on.
    #[tokio::test]
    async fn chooses_a_boost_reads_it_and_takes_one_part_off_its_post() {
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
        // Neither comments: a comment is written and approved before sending (its own tests).
        let advocates = as_jane.add_advocates(&account_ids).await.unwrap();
        let no_comments = AdvocateChange {
            comments: Some(false),
            ..AdvocateChange::default()
        };
        for advocate in &advocates {
            as_jane
                .update_advocate(&advocate.id, &no_comments)
                .await
                .unwrap();
        }
        let drafted: serde_json::Value = as_jane
            .post(
                "/publications",
                json!({ "content": "We shipped it.", "channels": ["linkedin-tom"] }),
            )
            .await
            .unwrap();
        let publication = drafted["id"].as_str().unwrap().to_string();
        let choice = |boosted: bool| BoostChoice {
            boosted,
            skips: Vec::new(),
        };
        let off = as_jane
            .set_publication_boost(&publication, &choice(false))
            .await
            .unwrap();
        assert!(!off.boosted);
        as_jane
            .set_publication_boost(&publication, &choice(true))
            .await
            .unwrap();
        let tomorrow = chrono::Utc::now().timestamp_millis() + 24 * 60 * 60 * 1000;
        let _: serde_json::Value = as_jane
            .post(
                &format!("/publications/{publication}/schedule"),
                json!({ "at": tomorrow }),
            )
            .await
            .unwrap();

        let boost = as_jane.publication_boost(&publication).await.unwrap();
        assert_eq!(boost.parts.len(), 2, "Jane's like and repost on Tom's post");
        let repost = boost
            .parts
            .iter()
            .find(|part| part.content == Content::Repost)
            .unwrap();
        let after = as_jane.cancel_boost_part(&repost.id).await.unwrap();
        let cancelled = after
            .parts
            .iter()
            .find(|part| part.id == repost.id)
            .unwrap();
        assert_eq!(cancelled.status, Status::Cancelled);
        assert_eq!(
            after.skips,
            [Skip {
                advocate_id: repost.advocate_id.clone(),
                part: Part::Repost,
            }]
        );
        assert!(as_jane.cancel_boost_part(&repost.id).await.is_err());
    }
}
