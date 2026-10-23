//! The leads who viewed the user's LinkedIn profile, one [`ProfileView`] per view, as LinkedIn's
//! "Who's viewed your profile" page shows them to the Chrome extension. The schema, and how a
//! view LinkedIn tells only about ("Viewed 3d ago") is kept, is
//! migrations/0047_profile_views.sql. (A view here is a person's look at a profile, not a SQL
//! view: those end in `_view`.)

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One view of the user's profile by a lead, as stored. In JSON:
///
/// ```json
/// { "id": "…", "leadId": "…", "viewedAt": 1791000000000, "precision": 86400000,
///   "headline": "EBU Solutions Architect & Business Analyst @ e&", "createdAt": 1791000000500 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    pub id: String,
    pub lead_id: String,
    /// About when, in milliseconds, as LinkedIn said it ("Viewed 3d ago").
    pub viewed_at: i64,
    /// How precise `viewed_at` is: the unit LinkedIn rounded to, in milliseconds (86400000 for
    /// "3d", 60000 for "48m").
    pub precision: i64,
    /// What the lead does, as the page showed it then; `None` when it showed none.
    pub headline: Option<String>,
    pub created_at: i64,
}
