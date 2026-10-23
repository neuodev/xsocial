//! The images the user sent the agent with chat messages (`models::messages`), kept so the chat
//! shows them again. A message lists its images by id and type ([`Attached`]); their bytes are
//! read one at a time, as the chat shows each, rather than with every read of
//! the chat.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// An image as its message lists it: which one, and its type, without its bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Attached {
    pub id: String,
    /// "image/jpeg", "image/png", "image/gif" or "image/webp".
    pub media_type: String,
}
