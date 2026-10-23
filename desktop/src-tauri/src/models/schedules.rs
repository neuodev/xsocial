//! What the app will send through Publora, and when: one [`Schedule`] per part of an approved
//! proposal (its reaction, repost or comment), each with what it sends ([`Content`]) and when it
//! is due. The schema, and how schedules relate to proposals and engagements, is
//! migrations/0036_schedules.sql.
//!
//! A schedule's life ([`Status`]):
//!
//! ```text
//!   scheduled ──> sending ──> done
//!       │            │
//!       └─> cancelled └─> failed
//! ```
//!
//! For a post approved at 10:00 with a like and a comment, two schedules:
//!
//! | part     | content                 | due   | status, once sent      |
//! | -------- | ----------------------- | ----- | ---------------------- |
//! | reaction | like                    | 10:14 | done, its engagement   |
//! | comment  | "Well said!"            | 10:31 | done, its engagement   |

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::engagements::Content;

// Where a schedule stands, in the life drawn above; shared with the API (packages/core).
pub use xsocial_core::schedules::Status;

/// One part of an approved proposal, to send through Publora. In JSON, its content's fields sit
/// beside the others:
///
/// ```json
/// { "id": "…", "proposalId": "…", "part": "comment", "text": "Well said!",
///   "dueAt": 1791000000000, "status": "scheduled", "engagementId": null, "error": null,
///   "createdAt": 1790999000000, "updatedAt": 1790999000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub proposal_id: String,
    #[serde(flatten)]
    pub content: Content,
    /// When it is to be sent, in milliseconds.
    pub due_at: i64,
    pub status: Status,
    /// What sending it did on LinkedIn, once done.
    pub engagement_id: Option<String>,
    /// Why sending it failed, e.g. "Publora refused the key".
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}
