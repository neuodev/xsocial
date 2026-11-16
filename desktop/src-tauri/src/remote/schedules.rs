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

/// The most schedules or proposals one bulk cancel names by id (api/src/schedules.rs,
/// `MAX_CANCELLED_IDS`).
pub const MAX_CANCELLED_IDS: usize = 1000;

/// What a bulk cancel answers: the ids it cancelled, in no particular order.
#[derive(Deserialize)]
struct CancelledIds {
    ids: Vec<String>,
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

    /// Cancels at once the member's schedules still waiting ([`Self::cancel_in_bulk`]); those
    /// being sent, finished or unknown left out.
    pub async fn cancel_many(&self, ids: Option<&[String]>) -> Result<Vec<String>, Error> {
        self.cancel_in_bulk("/schedules/cancel", ids).await
    }

    /// Cancels at once, through the bulk cancel `route` ("/schedules/cancel"), the member's
    /// still waiting: all of them with `None`, in one request however many, else those `ids`
    /// names, [`MAX_CANCELLED_IDS`] a request. The ids it cancelled.
    pub(super) async fn cancel_in_bulk(
        &self,
        route: &str,
        ids: Option<&[String]>,
    ) -> Result<Vec<String>, Error> {
        let picks: Vec<Value> = match ids {
            None => vec![json!({ "from": "all" })],
            Some(ids) => ids
                .chunks(MAX_CANCELLED_IDS)
                .map(|chunk| json!({ "from": "ids", "ids": chunk }))
                .collect(),
        };
        let mut cancelled = Vec::new();
        for body in picks {
            let answer: CancelledIds = self.post(route, body).await?;
            cancelled.extend(answer.ids);
        }
        Ok(cancelled)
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
