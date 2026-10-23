//! What the members did on LinkedIn on the org's activities, and the responses to it, on the API
//! (api/src/engagements.rs): each member's own. The Chrome extension sees most of it made by
//! hand, and the notifications answering it, and tells the app (mcp.rs), which tells the API;
//! the API finds the activities and comments they are on, and answers which ones changed.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::cloud::segment;
use crate::models::activities::Kind;
use crate::models::engagements::{ByHand, Engagement, Source};
use crate::models::responses::Response;
use crate::remote::Remote;
use crate::state::{ActivityCard, Error, Notified, ShownReply};

#[derive(Deserialize)]
struct Engagements {
    engagements: Vec<Engagement>,
}

#[derive(Deserialize)]
struct Responses {
    responses: Vec<Response>,
}

impl Remote {
    /// Records what the member made by hand on the activity `id`, told by `source`; the API's
    /// word for why not when it was recorded already.
    pub async fn record_engagement(
        &self,
        id: &str,
        made: &ByHand,
        source: Source,
    ) -> Result<Result<(), String>, Error> {
        let path = format!("/activities/{}/engagements", segment(id));
        let body = json!({ "made": made, "source": source });
        Ok(self.attempt::<Value>(&path, body).await?.map(|_| ()))
    }

    /// Records what the member made by hand on the lead activities with the LinkedIn id
    /// `linkedin_id`, as the extension saw it; the activities it changed, as cards.
    pub async fn record_engaged(
        &self,
        kind: Kind,
        linkedin_id: &str,
        made: &ByHand,
    ) -> Result<Vec<ActivityCard>, Error> {
        let body = json!({ "kind": kind, "linkedinId": linkedin_id, "made": made });
        let answer: Value = self.post("/engaged", body).await?;
        self.cards_answered(answer).await
    }

    /// What the member did on the activity `id`, the earliest first.
    pub async fn engagements(&self, id: &str) -> Result<Vec<Engagement>, Error> {
        let list: Engagements = self
            .get(&format!("/activities/{}/engagements", segment(id)))
            .await?;
        Ok(list.engagements)
    }

    /// Deletes the member's engagement `id`, recorded by mistake; false when they have none of
    /// that id.
    pub async fn delete_engagement(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/engagements/{}", segment(id))).await
    }

    /// The responses to what the member did on the activity `id`, the earliest first.
    pub async fn responses(&self, id: &str) -> Result<Vec<Response>, Error> {
        let list: Responses = self
            .get(&format!("/activities/{}/responses", segment(id)))
            .await?;
        Ok(list.responses)
    }

    /// Records a response a notification tells of; the activities it changed, as cards.
    pub async fn record_response(&self, notified: &Notified) -> Result<Vec<ActivityCard>, Error> {
        let body = serde_json::to_value(notified)
            .map_err(|error| Error(format!("the response can't be sent ({error})")))?;
        let answer: Value = self.post("/responses", body).await?;
        self.cards_answered(answer).await
    }

    /// The lead activities the member's comments `urns` are on, as cards.
    pub async fn commented(&self, urns: &[String]) -> Result<Vec<ActivityCard>, Error> {
        let answer: Value = self
            .post("/engaged/comments", json!({ "commentUrns": urns }))
            .await?;
        self.cards_answered(answer).await
    }

    /// Completes the replies a post's page shows; the activities it changed, as cards.
    pub async fn complete_replies(&self, shown: &[ShownReply]) -> Result<Vec<ActivityCard>, Error> {
        let answer: Value = self
            .post("/responses/shown", json!({ "replies": shown }))
            .await?;
        self.cards_answered(answer).await
    }
}
