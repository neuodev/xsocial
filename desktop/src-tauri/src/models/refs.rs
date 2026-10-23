//! The posts the user saved as references for their own, one [`Ref`] per post, as the Chrome
//! extension's panel showed them beside a LinkedIn page that lists posts. The schema is
//! migrations/0051_refs.sql.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// A post as a page shows it, and the rules it is saved by, shared with the API (packages/core).
pub use xsocial_core::refs::Post;

/// A saved post, as stored: the post as the page last showed it, the user's note on it, and when
/// they saved it. In JSON, the post's fields beside these:
///
/// ```json
/// { "id": "…", "urn": "urn:li:activity:…", …, "note": "Open with a question, like this.",
///   "createdAt": 1792200000000, "updatedAt": 1792200000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Ref {
    pub id: String,
    #[serde(flatten)]
    pub post: Post,
    /// The user's own note on it: why they saved it, what to take from it. `None` until they
    /// write one.
    pub note: Option<String>,
    /// When the user first saved it.
    pub created_at: i64,
    /// When a page last showed it to them, saved again.
    pub updated_at: i64,
}
