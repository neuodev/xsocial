//! The notes on the org's leads, on the API (api/src/notes.rs), read into the desktop's `Note`
//! (the API's author, `memberId`, left out). Any member reads a lead's notes; only a note's
//! author changes or removes it.

use serde::Deserialize;
use serde_json::json;

use crate::cloud::segment;
use crate::models::notes::Note;
use crate::remote::Remote;
use crate::state::Error;

#[derive(Deserialize)]
struct Notes {
    notes: Vec<Note>,
}

impl Remote<'_> {
    /// The notes on the lead `lead`, oldest first.
    pub async fn notes(&self, lead: &str) -> Result<Vec<Note>, Error> {
        let list: Notes = self.get(&format!("/leads/{}/notes", segment(lead))).await?;
        Ok(list.notes)
    }

    /// Writes `text` on the lead `lead`.
    pub async fn add_note(&self, lead: &str, text: &str) -> Result<Note, Error> {
        let path = format!("/leads/{}/notes", segment(lead));
        self.post(&path, json!({ "text": text })).await
    }

    /// Rewrites the note `id`, one's own.
    pub async fn update_note(&self, id: &str, text: &str) -> Result<Note, Error> {
        let path = format!("/notes/{}", segment(id));
        self.put(&path, json!({ "text": text })).await
    }

    /// Removes the note `id`, one's own; false when there was none.
    pub async fn remove_note(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/notes/{}", segment(id))).await
    }
}
