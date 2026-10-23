//! The org's activities as its members review them, on the API (api/src/review.rs): one
//! activity, each member's review of their own leads' activities, and the org's feed.

use crate::cloud::segment;
use crate::models::activities::Activity;
use crate::remote::Remote;
use crate::state::Error;

impl Remote {
    /// One of the org's activities; `None` for an id it has none of.
    pub async fn activity(&self, id: &str) -> Result<Option<Activity>, Error> {
        self.maybe(&format!("/activities/{}", segment(id))).await
    }
}
