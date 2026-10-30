//! The MCP tools on a pull request's annotations (docs/pulls.md, §6.5): one tool per `AppState`
//! action (state/annotations.rs), as the window's commands are (commands/annotations.rs), so
//! Claude reads, makes, resolves and replies to them as the user does. A table of tools of its
//! own, `annotations_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use xsocial_core::annotations::{Annotation, Annotations, Reply};

use super::{Removed, Server, message};
use crate::remote::annotations::NewAnnotation;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PullArgs {
    /// The repository the PR is on, its id as search_pull_requests gives it.
    pub repository_id: String,
    /// The PR's number: 118 for acme/app#118.
    pub number: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnnotateArgs {
    /// The repository the PR is on, its id as search_pull_requests gives it.
    pub repository_id: String,
    /// The PR's number: 118 for acme/app#118.
    pub number: u32,
    /// The lines, and the comment on them, if any.
    pub annotation: NewAnnotation,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentArgs {
    /// The annotation's id, as list_pull_request_annotations gives it.
    pub annotation: String,
    /// Its new comment, in markdown, up to 10,000 characters; null to only highlight its lines.
    pub body: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResolveArgs {
    /// The annotation's id, as list_pull_request_annotations gives it.
    pub annotation: String,
    /// True to resolve it, false to open it again.
    pub resolved: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnnotationArgs {
    /// The annotation's id, as list_pull_request_annotations gives it.
    pub annotation: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReplyArgs {
    /// The annotation's id, as list_pull_request_annotations gives it.
    pub annotation: String,
    /// The reply, in markdown, 1 to 10,000 characters.
    pub body: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditReplyArgs {
    /// The reply's id, as list_pull_request_annotations gives it in an annotation's `replies`.
    pub reply: String,
    /// Its new text, in markdown, 1 to 10,000 characters.
    pub body: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReplyIdArgs {
    /// The reply's id, as list_pull_request_annotations gives it in an annotation's `replies`.
    pub reply: String,
}

#[tool_router(router = annotations_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "The annotations on a pull request's lines (by its `repositoryId` and `number`), oldest first: lines of a changed file the org's members highlighted, each with its `path`, `side` (\"head\": lines after the change, numbered as the head reads; \"base\": lines taken out, numbered as the base reads), `startLine` and `endLine`, the `commit` it was made at (outdated once the PR's head or base moved past it), its `body` (a comment, or null when only highlighted), who made it, whether and by whom it is resolved, and its thread's `replies`, oldest first. They stay in Xsocial, never on GitHub."
    )]
    async fn list_pull_request_annotations(
        &self,
        Parameters(args): Parameters<PullArgs>,
    ) -> Result<Json<Annotations>, String> {
        let annotations = self
            .state
            .annotations(&args.repository_id, args.number)
            .await
            .map_err(message)?;
        Ok(Json(annotations))
    }

    #[tool(
        description = "Highlights lines of a pull request's changed file (by its `repositoryId` and `number`), with a comment in markdown or none, as the user: its `path`, `side` (\"head\" for lines after the change, \"base\" for lines taken out), `startLine` to `endLine` (at most 1,000 lines) and the `commit` that side is at now (list_pull_request_files' `headSha` for \"head\", `baseSha` for \"base\"). The whole org sees it; it is never posted to GitHub. Only when the user asks. Returns the annotation."
    )]
    async fn annotate_pull_request(
        &self,
        Parameters(args): Parameters<AnnotateArgs>,
    ) -> Result<Json<Annotation>, String> {
        let annotation = self
            .state
            .annotate(&args.repository_id, args.number, &args.annotation)
            .await
            .map_err(message)?;
        Ok(Json(annotation))
    }

    #[tool(
        description = "Puts a new comment (markdown) in place of an annotation's, or none (`body` null) to only highlight its lines: the user's own annotations only. Returns the annotation, with its replies."
    )]
    async fn edit_annotation(
        &self,
        Parameters(args): Parameters<CommentArgs>,
    ) -> Result<Json<Annotation>, String> {
        let annotation = self
            .state
            .edit_annotation(&args.annotation, args.body.as_deref())
            .await
            .map_err(message)?;
        Ok(Json(annotation))
    }

    #[tool(
        description = "Resolves an annotation's thread (`resolved` true), or opens it again (false): any member's. Returns the annotation, with who resolved it and when."
    )]
    async fn resolve_annotation(
        &self,
        Parameters(args): Parameters<ResolveArgs>,
    ) -> Result<Json<Annotation>, String> {
        let annotation = self
            .state
            .resolve_annotation(&args.annotation, args.resolved)
            .await
            .map_err(message)?;
        Ok(Json(annotation))
    }

    #[tool(
        description = "Removes an annotation and every reply in its thread: the user's own, or as an admin anyone's. Only when the user asks."
    )]
    async fn remove_annotation(
        &self,
        Parameters(args): Parameters<AnnotationArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_annotation(&args.annotation)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "Replies under an annotation, in its thread, as the user: markdown, 1 to 10,000 characters. Only when the user asks. Returns the reply."
    )]
    async fn reply_to_annotation(
        &self,
        Parameters(args): Parameters<ReplyArgs>,
    ) -> Result<Json<Reply>, String> {
        let reply = self
            .state
            .reply_to_annotation(&args.annotation, &args.body)
            .await
            .map_err(message)?;
        Ok(Json(reply))
    }

    #[tool(
        description = "Puts a new text (markdown) in place of a reply under an annotation: the user's own replies only. Returns the reply."
    )]
    async fn edit_annotation_reply(
        &self,
        Parameters(args): Parameters<EditReplyArgs>,
    ) -> Result<Json<Reply>, String> {
        let reply = self
            .state
            .edit_annotation_reply(&args.reply, &args.body)
            .await
            .map_err(message)?;
        Ok(Json(reply))
    }

    #[tool(
        description = "Removes a reply under an annotation: the user's own, or as an admin anyone's. Only when the user asks."
    )]
    async fn remove_annotation_reply(
        &self,
        Parameters(args): Parameters<ReplyIdArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_annotation_reply(&args.reply)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use xsocial_core::annotations::Side;

    use super::*;

    #[test]
    fn reads_lines_to_annotate_with_a_comment_or_without() {
        let read = |annotation| {
            serde_json::from_value::<AnnotateArgs>(json!({
                "repositoryId": "r", "number": 118, "annotation": annotation
            }))
        };
        let lines = json!({ "path": "api/src/lib.rs", "side": "base", "startLine": 7,
                            "endLine": 7, "commit": "1d5fe91" });

        let highlighted = read(lines.clone()).unwrap();
        assert_eq!(highlighted.annotation.side, Side::Base);
        assert_eq!(highlighted.annotation.body, None);
        let mut commented = lines.clone();
        commented["body"] = json!("Why?");
        assert_eq!(
            read(commented).unwrap().annotation.body.as_deref(),
            Some("Why?")
        );
        let mut left = lines;
        left["side"] = json!("left");
        assert!(read(left).is_err(), "head or base");
    }
}
