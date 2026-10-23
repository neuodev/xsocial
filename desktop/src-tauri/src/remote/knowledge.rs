//! What the member keeps for the agent to know them by, on the API (api/src/knowledge.rs): the
//! files they uploaded and the pages they linked to, each saved as a file. This desktop mirrors
//! them into its knowledge folder (knowledge.rs), which Claude Code reads.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::json;

use crate::cloud::segment;
use crate::models::links::Link;
use crate::remote::{Remote, query};
use crate::state::Error;

/// The member's knowledge on the API: their files, by name, and links, the latest first.
#[derive(Debug, Deserialize)]
pub struct Kept {
    pub files: Vec<KeptFile>,
    pub links: Vec<Link>,
}

/// An uploaded file, without its bytes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptFile {
    pub name: String,
    pub bytes: u64,
    pub updated_at: i64,
}

#[derive(Deserialize)]
struct Data {
    data: String,
}

/// A page fetched, to save as a link: its address and title, and what it was saved as.
pub struct Fetched<'a> {
    pub url: &'a str,
    pub title: Option<&'a str>,
    /// "md" or "pdf".
    pub extension: &'a str,
    pub fetched_at: i64,
    pub body: &'a [u8],
}

impl Remote {
    /// The member's files and links.
    pub async fn knowledge(&self) -> Result<Kept, Error> {
        self.get("/knowledge").await
    }

    /// Uploads `bytes` as the member's file `name`, in the place of one of that name.
    pub async fn put_file(&self, name: &str, bytes: &[u8]) -> Result<(), Error> {
        let body = json!({ "name": name, "data": STANDARD.encode(bytes) });
        let _: KeptFile = self.put("/files", body).await?;
        Ok(())
    }

    /// The bytes of the member's file `name`; `None` when they have none of that name.
    pub async fn file(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        let path = query("/files", &[("name", Some(name.to_string()))]);
        let data: Option<Data> = self.maybe(&path).await?;
        data.map(|data| decoded(&data.data)).transpose()
    }

    /// Forgets the member's file `name`; false when they had none of that name.
    pub async fn remove_file(&self, name: &str) -> Result<bool, Error> {
        let path = query("/files", &[("name", Some(name.to_string()))]);
        self.removed(&path).await
    }

    /// Saves the page `fetched` as one of the member's links: a new one, or the one of the same
    /// address, fetched again.
    pub async fn save_link(&self, fetched: &Fetched<'_>) -> Result<Link, Error> {
        let body = json!({
            "url": fetched.url,
            "title": fetched.title,
            "extension": fetched.extension,
            "fetchedAt": fetched.fetched_at,
            "data": STANDARD.encode(fetched.body),
        });
        self.post("/links", body).await
    }

    /// The saved page of the member's link `id`; `None` for none.
    pub async fn link_body(&self, id: &str) -> Result<Option<Vec<u8>>, Error> {
        let data: Option<Data> = self.maybe(&format!("/links/{}/body", segment(id))).await?;
        data.map(|data| decoded(&data.data)).transpose()
    }

    /// Forgets the member's link `id`, and its saved page; false for none.
    pub async fn remove_link(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/links/{}", segment(id))).await
    }
}

/// Base64 the API sent, as bytes.
fn decoded(data: &str) -> Result<Vec<u8>, Error> {
    STANDARD
        .decode(data)
        .map_err(|_| Error("the server sent a file that is not base64".to_string()))
}
