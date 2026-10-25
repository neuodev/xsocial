//! The MCP tools on the org's refs (docs/content.md, §4.2 and §5): one tool per `AppState`
//! action (state/refs.rs), as the window's commands are (commands/refs.rs), so Claude can do with
//! the refs whatever the user can, read a link's page, and save the library's files and the
//! images the user sends it, and capture the LinkedIn posts a page the user sent shows, their
//! pictures copied into the library (add_refs' `posts`). A table of tools of its own,
//! `refs_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::refs::RefChange;

use super::{Removed, Server, message};
use crate::models::refs::{Kind, Ref, RefPage};
use crate::remote::refs::RefFilter;
use crate::state::refs::{PagePart, RefsToAdd};

/// How many refs a page holds when Claude asks for none.
const REFS_PAGE: u32 = 50;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefsArgs {
    /// Only LinkedIn posts (`linkedin-post`), links (`link`), texts (`text`) or files (`file`).
    #[serde(default)]
    pub kind: Option<Kind>,
    /// Only those with this content tag (an id from list_content_tags).
    #[serde(default)]
    pub tag: Option<String>,
    /// Only the LinkedIn post of this URN: whether it is saved already.
    #[serde(default)]
    pub urn: Option<String>,
    /// Only those holding every one of these words in their text, title, site, author, note,
    /// address or source.
    #[serde(default)]
    pub search: Option<String>,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many refs, 1 to 100; 50 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefArgs {
    /// The ref's id, from list_refs.
    pub ref_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadRefArgs {
    /// The link ref's id, from list_refs.
    pub ref_id: String,
    /// The character to read from: 0 (when left out) for the start, a part's `next` for the
    /// part after it.
    #[serde(default)]
    pub from: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefNoteArgs {
    /// The ref's id, from list_refs.
    pub ref_id: String,
    /// The note, replacing any before it; null or blank takes it off.
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateRefArgs {
    /// The file ref's id, from list_refs or add_refs.
    pub ref_id: String,
    /// What it is, replacing what it said: "Stripe's pricing page"; "" takes it off, left out
    /// keeps it.
    #[serde(default)]
    pub title: Option<String>,
    /// An address it goes with (the post, the blog page): "https://…"; "" takes it off, left out
    /// keeps it.
    #[serde(default)]
    pub url: Option<String>,
    /// Where it comes from: "Stripe's blog"; "" takes it off, left out keeps it.
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagRefArgs {
    /// The ref's id, from list_refs.
    pub ref_id: String,
    /// All its content tags from now on, by id (from list_content_tags); [] takes them all off.
    pub tag_ids: Vec<String>,
}

/// Refs, as add_refs returns them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Refs {
    pub refs: Vec<Ref>,
}

#[tool_router(router = refs_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "A page of the org's refs, what its members saved to learn from for their own posts, the latest saved first. Each has a `kind`: `linkedin-post` (anyone's post, captured from a page the user sent or saved from a lead's activity: author, text, media (each picture's copy in the library as its `assetId`, null for none), counts, when posted, and `activityId` when it came from one), `link` (a web page: its `title`, `site`, `imageUrl`, `text` its description, and `pageLength`, how much of its page was kept to read with read_ref), `text` (a quote or a thought, `url` where it comes from if said) or `file` (a file of the library, `assetId`, of any kind: `file` says its `name`, `kind` (image, video or file), type and size, and an image is looked at with view_asset; its `title`, what it is; `url`, an address it goes with; and `source`, where it comes from, each as the user said it). Each has one `note` (why it was saved, what to take from it) and its content `tags`. Keep to a kind, a tag, a post's `urn`, or words; page with `cursor` set to the previous page's `next`. Refs are not activities: they are references, never answered."
    )]
    async fn list_refs(
        &self,
        Parameters(args): Parameters<RefsArgs>,
    ) -> Result<Json<RefPage>, String> {
        let filter = RefFilter {
            kind: args.kind,
            tag: args.tag,
            urn: args.urn,
            search: args.search,
        };
        let limit = args.limit.unwrap_or(REFS_PAGE);
        let page = self
            .state
            .refs(&filter, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(
        description = "One ref of the org's, by its id (from list_refs, or an idea's refIds), as list_refs shows it."
    )]
    async fn get_ref(&self, Parameters(args): Parameters<RefArgs>) -> Result<Json<Ref>, String> {
        let found = self.state.found_ref(&args.ref_id).await.map_err(message)?;
        Ok(Json(found))
    }

    #[tool(
        description = "Reads the page a link ref was saved with, as text (Markdown), 40,000 characters at a time: `text` from character `from` on, of `total`, and `next`, where the next part starts (null after the last); call again with `from` set to it to read on. Only a link with `pageLength` has a page kept; a post's or a text's words are in list_refs, and a file's image is looked at with view_asset."
    )]
    async fn read_ref(
        &self,
        Parameters(args): Parameters<ReadRefArgs>,
    ) -> Result<Json<PagePart>, String> {
        let part = self
            .state
            .read_ref(&args.ref_id, args.from.unwrap_or(0))
            .await
            .map_err(message)?;
        Ok(Json(part))
    }

    #[tool(
        description = "Saves refs for the org, up to 50 at once, of any kind: LinkedIn posts of any author (a lead, a company, anyone), captured whole from a page the user sent from Chrome (`posts`, each `{ post, note }`: read the page with the page tools, grep_page and read_page_html finding each part in its HTML, and give the post's `urn` (its article's data-urn, \"urn:li:activity:…\"), `url` (its own page: https://www.linkedin.com/feed/update/<urn>/), `author` (`name`, `url` of their profile or company page, `pictureUrl`, `headline`: the line under their name), `context` (the line above it, \"Recruitera reposted this\"; null for none), `text` (its words whole, lines kept: LinkedIn draws all of it and only clamps it on screen), `media` in its order (each photo `{kind: image, url, alt}` by its full media.licdn.com address, a video `{kind: video, coverUrl}` by its cover, a document `{kind: document, title}`), `counts` (reactions, comments, reposts as shown; null for none shown), `posted` (about when: `at` in milliseconds and the `precision` it was rounded to, \"2d\" a day; null when unknown) and `pageUrl` (the page you read it on); the app copies each of its pictures into the org's library, as a reference, so the ref keeps them once LinkedIn's links expire (the returned media carry their `assetId`s; a video is kept by its cover, as LinkedIn streams it; the author's picture is never copied)), leads' activities by id (from get_activity: a post saved as itself, a comment or reaction as the post it was on, a comment its note when none is given), web pages by address (the app fetches and reads each: its title, site, picture, description and text, kept to read again; one that can't be reached refuses them all, with why), texts (a quote or a thought, with where it comes from if said), and files: an image the user sent you in this chat by its `imageId` (each message lists the ids of the images sent with it; the app adds it to the library as someone else's, a `reference`), or a file of the library of any kind (an image, a video, a PDF) by its `assetId`, each with what the user says of it: `title` (what it is), `url` (an address it goes with) and `source` (where it comes from). Each may have a `note`: why it is saved, what to take from it. `tagIds` puts content tags on all of them. One saved already (a post by its URN, a link by its address, a file by its asset) is brought up to date and keeps its tags and its pictures' copies. Returns the refs saved, the posts first, then the rest in the order given. Only what the user asks to keep."
    )]
    async fn add_refs(
        &self,
        Parameters(refs): Parameters<RefsToAdd>,
    ) -> Result<Json<Refs>, String> {
        let refs = self.state.add_refs(refs).await.map_err(message)?;
        Ok(Json(Refs { refs }))
    }

    #[tool(
        description = "Changes what a file ref (by its id from list_refs or add_refs) says: its `title` (what it is), `url` (an address it goes with) and `source` (where it comes from). Each given replaces what it had, \"\" takes it off, and one left out keeps it. A post, a link and a text are as they were saved: only a file's change. Returns the ref. Only what the user asks you to write."
    )]
    async fn update_ref(
        &self,
        Parameters(args): Parameters<UpdateRefArgs>,
    ) -> Result<Json<Ref>, String> {
        let change = RefChange {
            title: args.title,
            url: args.url,
            source: args.source,
        };
        let changed = self
            .state
            .update_ref(&args.ref_id, &change)
            .await
            .map_err(message)?;
        Ok(Json(changed))
    }

    #[tool(
        description = "Writes the note on a ref (by its id from list_refs): why it was saved, what to take from it for the org's own posts. Replaces any note before it; null or blank takes it off. Returns the ref. Only what the user asks you to write."
    )]
    async fn set_ref_note(
        &self,
        Parameters(args): Parameters<RefNoteArgs>,
    ) -> Result<Json<Ref>, String> {
        let noted = self
            .state
            .set_ref_note(&args.ref_id, args.note)
            .await
            .map_err(message)?;
        Ok(Json(noted))
    }

    #[tool(
        description = "Gives a ref (by its id from list_refs) these content tags (ids from list_content_tags), in place of those it had; [] takes them all off. Returns the ref."
    )]
    async fn tag_ref(&self, Parameters(args): Parameters<TagRefArgs>) -> Result<Json<Ref>, String> {
        let tagged = self
            .state
            .tag_ref(&args.ref_id, &args.tag_ids)
            .await
            .map_err(message)?;
        Ok(Json(tagged))
    }

    #[tool(
        description = "Removes a ref (by its id from list_refs) for every member, a link's page with it (a file's file stays in the library); removed is false when there was none. Only when the user asks."
    )]
    async fn remove_ref(
        &self,
        Parameters(args): Parameters<RefArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self.state.remove_ref(&args.ref_id).await.map_err(message)?;
        Ok(Json(Removed { removed }))
    }
}
