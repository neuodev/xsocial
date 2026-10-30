//! The actions on a pull request's annotations (docs/pulls.md, §6.5): lines highlighted, with a
//! comment or without, resolved, and replied to in their threads. Each lives once, here, on
//! `AppState`; the window's commands (commands/annotations.rs) and the MCP tools
//! (mcp/annotations.rs) are thin wrappers over them, as remote/annotations.rs holds their routes.
//!
//! Each change tells the window at once (`notify`), as the API also tells every desktop of the
//! org once it lands.

use xsocial_core::annotations::{Annotation, Annotations, Reply};

use super::{AppState, Error, Topic};
use crate::remote::annotations::NewAnnotation;

impl AppState {
    /// The annotations on PR `number` of the org's repository `repository` (its id), oldest
    /// first, each with its replies.
    pub async fn annotations(&self, repository: &str, number: u32) -> Result<Annotations, Error> {
        self.account
            .remote()?
            .annotations(repository, number)
            .await?
            .ok_or_else(|| Error("no such repository".to_string()))
    }

    /// Annotates lines of PR `number` of the org's repository `repository`, as the member.
    pub async fn annotate(
        &self,
        repository: &str,
        number: u32,
        new: &NewAnnotation,
    ) -> Result<Annotation, Error> {
        let annotation = self
            .account
            .remote()?
            .annotate(repository, number, new)
            .await?;
        (self.notify)(&[Topic::Annotations]);
        Ok(annotation)
    }

    /// Puts `body` in place of annotation `id`'s comment, or none to only highlight its lines,
    /// the member's own.
    pub async fn edit_annotation(&self, id: &str, body: Option<&str>) -> Result<Annotation, Error> {
        let edited = self
            .account
            .remote()?
            .edit_annotation(id, body)
            .await?
            .ok_or_else(no_such_annotation)?;
        (self.notify)(&[Topic::Annotations]);
        Ok(edited)
    }

    /// Resolves annotation `id` (`resolved`), or opens it again.
    pub async fn resolve_annotation(&self, id: &str, resolved: bool) -> Result<Annotation, Error> {
        let annotation = self
            .account
            .remote()?
            .resolve_annotation(id, resolved)
            .await?
            .ok_or_else(no_such_annotation)?;
        (self.notify)(&[Topic::Annotations]);
        Ok(annotation)
    }

    /// Removes annotation `id` and its replies, the member's own or, for an admin, anyone's;
    /// whether there was one.
    pub async fn remove_annotation(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_annotation(id).await?;
        if removed {
            (self.notify)(&[Topic::Annotations]);
        }
        Ok(removed)
    }

    /// Replies `body` (markdown) under annotation `id`, as the member.
    pub async fn reply_to_annotation(&self, id: &str, body: &str) -> Result<Reply, Error> {
        let reply = self.account.remote()?.reply_to_annotation(id, body).await?;
        (self.notify)(&[Topic::Annotations]);
        Ok(reply)
    }

    /// Puts `body` in place of reply `id`'s, the member's own.
    pub async fn edit_annotation_reply(&self, id: &str, body: &str) -> Result<Reply, Error> {
        let edited = self
            .account
            .remote()?
            .edit_annotation_reply(id, body)
            .await?
            .ok_or_else(|| Error("no such reply".to_string()))?;
        (self.notify)(&[Topic::Annotations]);
        Ok(edited)
    }

    /// Removes reply `id`, the member's own or, for an admin, anyone's; whether there was one.
    pub async fn remove_annotation_reply(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_annotation_reply(id).await?;
        if removed {
            (self.notify)(&[Topic::Annotations]);
        }
        Ok(removed)
    }
}

/// What is said of an annotation id naming none.
fn no_such_annotation() -> Error {
    Error("no such annotation".to_string())
}
