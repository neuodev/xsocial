//! The engagements the members scheduled, on the API (api/src/schedules.rs), each sent through
//! the org's Publora account as the member's LinkedIn account, paced in their time zone, by the
//! org's Durable Object (api/src/publisher.rs): nothing here sends anything.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::cloud::segment;
use crate::models::activities::Activity;
use crate::models::schedules::{Schedule, Status};
use crate::remote::{Remote, query};
use crate::state::{Engage, Error};
use xsocial_core::publora::Connection;

/// A page of the member's schedules in some statuses, with the activities they engage with.
#[derive(Debug, Deserialize)]
pub struct SchedulePage {
    pub schedules: Vec<Schedule>,
    pub activities: Vec<Activity>,
    pub next: Option<String>,
}

#[derive(Deserialize)]
struct Count {
    count: i64,
}

#[derive(Deserialize)]
struct Connections {
    connections: Vec<Connection>,
}

impl Remote {
    /// Schedules the engagement `engage` the member chose for the activity `id`, each part in
    /// the next slot of their paced queue; sent at once with `now` ("Post now").
    pub async fn schedule(&self, id: &str, engage: &Engage, now: bool) -> Result<(), Error> {
        let path = query(
            &format!("/activities/{}/schedules", segment(id)),
            &[("now", now.then(|| "true".to_string()))],
        );
        let body = serde_json::to_value(engage)
            .map_err(|error| Error(format!("the engagement can't be sent ({error})")))?;
        let _: Value = self.post(&path, body).await?;
        Ok(())
    }

    /// A page of the member's schedules in `statuses`, those still to go out soonest first,
    /// the others latest changed first.
    pub async fn schedules(
        &self,
        statuses: &[Status],
        from: Option<&str>,
        limit: u32,
    ) -> Result<SchedulePage, Error> {
        let path = query(
            "/schedules",
            &[
                ("status", Some(joined(statuses))),
                ("from", from.map(str::to_string)),
                ("limit", Some(limit.clamp(1, 100).to_string())),
            ],
        );
        self.get(&path).await
    }

    /// How many of the member's schedules are in `statuses`.
    pub async fn count_schedules(&self, statuses: &[Status]) -> Result<i64, Error> {
        let path = query("/schedules/count", &[("status", Some(joined(statuses)))]);
        let count: Count = self.get(&path).await?;
        Ok(count.count)
    }

    /// Sends the member's failed schedule `id` again, in the next slot.
    pub async fn retry_schedule(&self, id: &str) -> Result<(), Error> {
        let path = format!("/schedules/{}/retry", segment(id));
        let _: Value = self.post(&path, json!({})).await?;
        Ok(())
    }

    /// Cancels the member's schedule `id`, still waiting to go out.
    pub async fn cancel_schedule(&self, id: &str) -> Result<(), Error> {
        let path = format!("/schedules/{}/cancel", segment(id));
        let _: Value = self.post(&path, json!({})).await?;
        Ok(())
    }

    /// The LinkedIn accounts connected to the org's Publora account, to send as.
    pub async fn publora_connections(&self) -> Result<Vec<Connection>, Error> {
        let list: Connections = self.get("/publora/connections").await?;
        Ok(list.connections)
    }
}

/// Statuses as the API takes them, comma-separated: "scheduled,sending".
fn joined(statuses: &[Status]) -> String {
    statuses
        .iter()
        .map(|status| status.as_str())
        .collect::<Vec<_>>()
        .join(",")
}
