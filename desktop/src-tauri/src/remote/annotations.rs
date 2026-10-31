//! Annotations on a pull request's lines, on the API (api/src/annotations.rs, docs/pulls.md §6.5):
//! lines of a changed file highlighted, with a comment or without, and the replies in each one's
//! thread. Any member makes, resolves and replies to any of them; only its maker edits one's
//! comment, and only its writer a reply. The answers are packages/core's (`annotations`); what the
//! app sends is [`NewAnnotation`], the shape the window's command and the MCP tool take too.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use xsocial_core::annotations::{Annotation, Annotations, Reply, Side};

use crate::cloud::segment;
use crate::remote::Remote;
use crate::state::Error;

/// Lines to annotate. In JSON: `{ "path": "api/src/lib.rs", "side": "head", "startLine": 40,
/// "endLine": 42, "commit": "9f3c1d2", "body": "Why twice?" }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewAnnotation {
    /// The changed file, by its path on the head (as list_pull_request_files lists it).
    pub path: String,
    /// "head" for lines after the change (kept or added, numbered as the head reads), "base" for
    /// lines taken out (numbered as the base reads).
    pub side: Side,
    /// The first and last lines, both counted, from 1, at most 1,000 apart.
    pub start_line: u32,
    pub end_line: u32,
    /// The commit that side is at now: the pull request's head SHA for "head", its base SHA for
    /// "base" (list_pull_request_files' `headSha` and `baseSha`).
    pub commit: String,
    /// A comment in markdown, up to 10,000 characters; none to only highlight the lines.
    #[serde(default)]
    pub body: Option<String>,
}

impl Remote {
    /// The annotations on PR `number` of the org's repository `repository` (its id), oldest first,
    /// each with its replies; `None` for no such repository.
    pub async fn annotations(
        &self,
        repository: &str,
        number: u32,
    ) -> Result<Option<Annotations>, Error> {
        self.maybe(&pull_path(repository, number)).await
    }

    /// Annotates lines of PR `number` of the org's repository `repository`, as the member.
    pub async fn annotate(
        &self,
        repository: &str,
        number: u32,
        new: &NewAnnotation,
    ) -> Result<Annotation, Error> {
        self.post(&pull_path(repository, number), json!(new)).await
    }

    /// Puts `body` in place of annotation `id`'s comment, or none to only highlight, the member's
    /// own; `None` when there is no such annotation.
    pub async fn edit_annotation(
        &self,
        id: &str,
        body: Option<&str>,
    ) -> Result<Option<Annotation>, Error> {
        self.put_or_missing(
            &format!("/annotations/{}", segment(id)),
            json!({ "body": body }),
        )
        .await
    }

    /// Resolves annotation `id` (`resolved`), or opens it again; `None` when there is no such
    /// annotation.
    pub async fn resolve_annotation(
        &self,
        id: &str,
        resolved: bool,
    ) -> Result<Option<Annotation>, Error> {
        self.put_or_missing(
            &format!("/annotations/{}/resolved", segment(id)),
            json!({ "resolved": resolved }),
        )
        .await
    }

    /// Removes annotation `id` and its replies, the member's own or, for an admin, anyone's;
    /// whether there was one.
    pub async fn remove_annotation(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/annotations/{}", segment(id))).await
    }

    /// Replies `body` (markdown) under annotation `id`, as the member.
    pub async fn reply_to_annotation(&self, id: &str, body: &str) -> Result<Reply, Error> {
        let path = format!("/annotations/{}/replies", segment(id));
        self.post(&path, json!({ "body": body })).await
    }

    /// Puts `body` in place of reply `id`'s, the member's own; `None` when there is no such reply.
    pub async fn edit_annotation_reply(
        &self,
        id: &str,
        body: &str,
    ) -> Result<Option<Reply>, Error> {
        self.put_or_missing(
            &format!("/annotation-replies/{}", segment(id)),
            json!({ "body": body }),
        )
        .await
    }

    /// Removes reply `id`, the member's own or, for an admin, anyone's; whether there was one.
    pub async fn remove_annotation_reply(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/annotation-replies/{}", segment(id)))
            .await
    }
}

/// The annotations of PR `number` of the org's repository `repository`:
/// "/repositories/<id>/pulls/118/annotations".
fn pull_path(repository: &str, number: u32) -> String {
    format!(
        "/repositories/{}/pulls/{number}/annotations",
        segment(repository)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::Role;
    use crate::remote::github::Said;
    use crate::remote::tests::Test;

    // Omar highlights lines and Jane comments on others; both read them, oldest first; Jane
    // replies, Omar resolves, Omar edits his own and not Jane's; Jane, an admin, removes his.
    #[tokio::test]
    async fn annotates_replies_resolves_and_removes() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let (as_jane, as_omar) = (jane.remote().unwrap(), omar.remote().unwrap());
        let said = Said {
            description: "x",
            context: None,
        };
        let app = as_jane.add_repository("acme/app", said).await.unwrap();
        let new = |body: Option<&str>| NewAnnotation {
            path: "api/src/lib.rs".to_string(),
            side: Side::Head,
            start_line: 40,
            end_line: 42,
            commit: "9f3c1d2".to_string(),
            body: body.map(str::to_string),
        };

        let highlighted = as_omar.annotate(&app.id, 118, &new(None)).await.unwrap();
        let commented = as_jane
            .annotate(&app.id, 118, &new(Some("Why twice?")))
            .await
            .unwrap();
        let read = as_omar.annotations(&app.id, 118).await.unwrap().unwrap();
        let ids: Vec<&str> = read.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, [highlighted.id.as_str(), commented.id.as_str()]);

        let reply = as_jane
            .reply_to_annotation(&highlighted.id, "Why these?")
            .await
            .unwrap();
        let edited = as_jane
            .edit_annotation_reply(&reply.id, "Why these lines?")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(edited.body, "Why these lines?");
        let resolved = as_omar
            .resolve_annotation(&highlighted.id, true)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(resolved.resolved_by, Some(highlighted.created_by.clone()));
        assert_eq!(resolved.replies, [edited]);

        let own = as_omar
            .edit_annotation(&highlighted.id, Some("These, twice"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(own.body.as_deref(), Some("These, twice"));
        assert!(as_omar.edit_annotation(&commented.id, None).await.is_err());
        assert!(as_jane.remove_annotation(&highlighted.id).await.unwrap());
        assert!(!as_jane.remove_annotation_reply(&reply.id).await.unwrap());
        assert_eq!(as_jane.annotations("nope", 118).await.unwrap(), None);
    }
}
