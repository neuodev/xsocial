//! The links the user gave the AI engine to know them by: their website, an interview, a talk's
//! page. Each is fetched once and saved as a file in the links folder (src/knowledge.rs), which
//! the AI engine searches like the files they uploaded; the row says where the page came from
//! and when it was saved.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub url: String,
    /// The page's own title, "About | Jane Doe"; `None` when it has none.
    pub title: Option<String>,
    /// The saved page's file name in the links folder: "<id>.md", or "<id>.pdf" for a PDF.
    pub file: String,
    pub fetched_at: i64,
    pub created_at: i64,
}
