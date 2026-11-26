//! The route recording how leads stand to the signed-in member's LinkedIn account
//! (docs/warm.md, §5): the extension's readings of the profiles they open, the member's own
//! setting, or Claude's record when they say so. Every reading is the member's, as Chrome is
//! always signed in to their own account; the route enters the org first (orgs.rs, `enter`).
//!
//! ```json
//! POST /v1/orgs/<org>/leads/connections
//! { "readings": [{ "leadUrl": "https://www.linkedin.com/in/sara-ali", "state": "invited",
//!                  "source": "page", "seenAt": 1793354400000 }] }
//! 200 { "recorded": 1 }
//! ```
//!
//! A reading of a profile that is no lead of the org is left out, and counts for nothing. Each
//! lead read has its stage refreshed after.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use worker::{Request, Response};
use xsocial_core::ids::LeadId;
use xsocial_core::leads::canonical_url;
use xsocial_core::stages::connection::{ConnectionSource, ConnectionState};

use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::{build_membership, parse_org_id};
use crate::models::stages::connection::ConnectionReading;
use crate::models::stages::relationship::LeadSelection;
use crate::orgs;
use crate::stages::refresh::{LeadsToRefresh, refresh_stages};

/// The most readings one request records: the extension sends one per profile opened, and a
/// queue of them at most this long after the app was unreachable.
const MAX_READINGS: usize = 100;

/// `POST /v1/orgs/<org>/leads/connections`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SentReadings {
    readings: Vec<SentReading>,
}

/// A reading as the extension, the window or Claude sends it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SentReading {
    /// The lead's profile, in any form LinkedIn shows it (core's `canonical_url` reads it).
    lead_url: String,
    state: ConnectionState,
    source: ConnectionSource,
    /// When it was read, in milliseconds.
    seen_at: i64,
}

/// What the route answers: how many readings were of the org's leads, and recorded.
#[derive(Serialize)]
struct Recorded {
    recorded: usize,
}

/// A reading matched to the lead whose profile it is.
#[derive(Debug, PartialEq, Eq)]
struct LeadReading {
    lead_id: LeadId,
    reading: ConnectionReading,
}

/// `POST /v1/orgs/<org>/leads/connections`: records the signed-in member's readings, then
/// refreshes the stages of the leads read; a 400 for more than [`MAX_READINGS`].
pub async fn record_connections(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let sent_readings: SentReadings = http::body(request).await?;
    if sent_readings.readings.len() > MAX_READINGS {
        return Err(Refusal::bad_request(format!(
            "Send at most {MAX_READINGS} readings at once."
        )));
    }
    let membership = build_membership(org, &entered.user)?;
    let org_id = parse_org_id(org)?;

    let profile_urls: Vec<String> = sent_readings
        .readings
        .iter()
        .filter_map(|sent_reading| canonical_url(&sent_reading.lead_url))
        .collect();
    let lead_id_by_url: HashMap<String, LeadId> = call
        .db
        .leads()
        .find_lead_ids_by_url(&org_id, &profile_urls)
        .await?
        .into_iter()
        .map(|found_lead| (found_lead.linkedin_url, found_lead.lead_id))
        .collect();
    let lead_readings = match_readings_to_leads(&sent_readings.readings, &lead_id_by_url);
    if lead_readings.is_empty() {
        return Ok(http::json(200, &Recorded { recorded: 0 })?);
    }

    // Every reading in one batch, in the order sent: of two readings of a lead, the later one
    // wins (models/stages/connection.rs).
    let connections = call.db.connections();
    let record_statements = lead_readings
        .iter()
        .map(|lead_reading| {
            connections.prepare_record_reading(
                &membership,
                &lead_reading.lead_id,
                &lead_reading.reading,
                call.now,
            )
        })
        .collect::<worker::Result<Vec<_>>>()?;
    call.db.batch(record_statements).await?;

    let read_lead_ids: Vec<LeadId> = lead_readings
        .iter()
        .map(|lead_reading| lead_reading.lead_id.clone())
        .collect();
    let leads_to_refresh = LeadsToRefresh {
        org: &org_id,
        selection: LeadSelection::Picked(&read_lead_ids),
    };
    refresh_stages(call.db, &leads_to_refresh, call.now).await?;
    let recorded = lead_readings.len();
    Ok(http::json(200, &Recorded { recorded })?)
}

/// Matches each reading to the lead whose canonical profile it read, by `lead_id_by_url`,
/// leaving out a reading of no lead's profile, or of an address that is no profile.
///
/// For example, readings of `linkedin.com/in/Sara-Ali/` and `…/in/stranger`, with only Sara a
/// lead, → one reading, of Sara.
fn match_readings_to_leads(
    sent_readings: &[SentReading],
    lead_id_by_url: &HashMap<String, LeadId>,
) -> Vec<LeadReading> {
    sent_readings
        .iter()
        .filter_map(|sent_reading| {
            let profile_url = canonical_url(&sent_reading.lead_url)?;
            let lead_id = lead_id_by_url.get(&profile_url)?;
            Some(LeadReading {
                lead_id: lead_id.clone(),
                reading: ConnectionReading {
                    state: sent_reading.state,
                    source: sent_reading.source,
                    seen_at: sent_reading.seen_at,
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SARA: &str = "https://www.linkedin.com/in/sara-ali";

    fn make_sent_reading(lead_url: &str, state: ConnectionState) -> SentReading {
        SentReading {
            lead_url: lead_url.to_string(),
            state,
            source: ConnectionSource::Page,
            seen_at: 1_793_354_400_000,
        }
    }

    #[test]
    fn matches_each_reading_to_the_lead_whose_profile_it_read() {
        let sara_id = LeadId::parse("sara").unwrap();
        let lead_id_by_url = HashMap::from([(SARA.to_string(), sara_id.clone())]);
        let sent_readings = [
            make_sent_reading("linkedin.com/in/Sara-Ali/", ConnectionState::Invited),
            make_sent_reading(
                "https://www.linkedin.com/in/stranger",
                ConnectionState::Connected,
            ),
            make_sent_reading(
                "https://www.linkedin.com/company/acme",
                ConnectionState::Connected,
            ),
        ];

        let lead_readings = match_readings_to_leads(&sent_readings, &lead_id_by_url);

        assert_eq!(
            lead_readings,
            [LeadReading {
                lead_id: sara_id,
                reading: ConnectionReading {
                    state: ConnectionState::Invited,
                    source: ConnectionSource::Page,
                    seen_at: 1_793_354_400_000,
                },
            }]
        );
    }
}
