//! The MCP tools on the org's publications (docs/content.md, §4.5 and §5): one tool per
//! `AppState` action (state/publications.rs), as the window's commands are
//! (commands/publications.rs), so Claude can draft, read, change, check, schedule, publish,
//! unschedule and delete the org's posts in Publora as the user can. Unasked, it only drafts:
//! sending and deleting are only ever on the user's word, as each tool's description says. A
//! table of tools of its own, `publications_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use xsocial_core::publications::{
    NewPublication, Publication, PublicationChange, PublicationPage, Status, ms_of,
};

use super::{Removed, Server, message};
use crate::state::publications::{Checked, ToCheck};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationsArgs {
    /// Only those in this status: `draft`, `scheduled`, `published`, `partially-published` or
    /// `failed`.
    #[serde(default)]
    pub status: Option<Status>,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationArgs {
    /// The publication's id, from list_publications.
    pub publication_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdatePublicationArgs {
    /// The publication's id, from list_publications.
    pub publication_id: String,
    /// What changes; each part left out stays.
    pub change: PublicationChange,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MediumArgs {
    /// The publication's id, from list_publications.
    pub publication_id: String,
    /// The library's file, by its id (from list_assets): an image, a video or a PDF.
    pub asset_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveMediumArgs {
    /// The publication's id, from list_publications.
    pub publication_id: String,
    /// The medium's id, from the publication's `media`.
    pub media_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScheduleArgs {
    /// The publication's id, from list_publications.
    pub publication_id: String,
    /// When it goes out, in ISO 8601 with its offset, in the user's time zone unless they say
    /// otherwise: "2026-10-27T09:00:00+03:00".
    pub at: String,
}

#[tool_router(router = publications_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "A page of the org's publications (its posts in Publora: drafts, scheduled, published, failed), the latest made first: each its `id`, `status`, `content`, `channels` (as list_channels names them), `scheduledAt`, how many files it carries (`media`), and the `ideaId` and content `tags` it was drafted with. Keep to a `status`; page with `cursor` set to the previous page's `next`. get_publication reads one whole."
    )]
    async fn list_publications(
        &self,
        Parameters(args): Parameters<PublicationsArgs>,
    ) -> Result<Json<PublicationPage>, String> {
        let page = self
            .state
            .publications(args.status, args.cursor.as_deref())
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(
        description = "One publication, whole: its text (`content`, one for every channel), `channels`, `firstComment`, `media` (each its id, the library's `assetId`, name, kind and whether Publora has it ready), its post on each channel once made (`posts`: status, the platform's id, why it failed), and what it was drafted from (`ideaId`, `refIds`, `tags`, `createdBy`)."
    )]
    async fn get_publication(
        &self,
        Parameters(args): Parameters<PublicationArgs>,
    ) -> Result<Json<Publication>, String> {
        let publication = self
            .state
            .publication(&args.publication_id)
            .await
            .map_err(message)?;
        Ok(Json(publication))
    }

    #[tool(
        description = "Drafts a post in the org's Publora (a draft: no time, nothing sent): its `content` (one text for every channel: to word X apart from LinkedIn, draft one publication per channel), its `channels` (ids from list_channels), a `firstComment` if any (LinkedIn's \"link in the first comment\"), the `ideaId` and `refIds` it comes from, content `tagIds`, and the library's files to attach (`assetIds`: images, videos or PDFs, from list_assets; never someone else's `reference`). Write in the user's voice, learn from refs but never copy them, and keep each platform's limits: run check_publication first. Returns the publication, whole. Drafting is the one thing to do unasked; scheduling, publishing and deleting only on the user's word."
    )]
    async fn draft_publication(
        &self,
        Parameters(draft): Parameters<NewPublication>,
    ) -> Result<Json<Publication>, String> {
        let drafted = self
            .state
            .draft_publication(&draft)
            .await
            .map_err(message)?;
        Ok(Json(drafted))
    }

    #[tool(
        description = "Changes a publication still being written (a draft, or one scheduled): its `content`, `channels`, `firstComment` (\"\" takes it off), `refIds` or `tagIds`; each part left out stays. One that went out, or failed, can't be changed. Returns the publication, whole. Check the new text with check_publication first."
    )]
    async fn update_publication(
        &self,
        Parameters(args): Parameters<UpdatePublicationArgs>,
    ) -> Result<Json<Publication>, String> {
        let changed = self
            .state
            .update_publication(&args.publication_id, &args.change)
            .await
            .map_err(message)?;
        Ok(Json(changed))
    }

    #[tool(
        description = "Puts a file of the org's library (an image, a video or a PDF, by its id from list_assets) into a publication still being written. A scheduled one goes back to draft (Publora's rule): say so to the user. Returns the publication, whole."
    )]
    async fn add_publication_medium(
        &self,
        Parameters(args): Parameters<MediumArgs>,
    ) -> Result<Json<Publication>, String> {
        let added = self
            .state
            .add_publication_medium(&args.publication_id, &args.asset_id)
            .await
            .map_err(message)?;
        Ok(Json(added))
    }

    #[tool(
        description = "Takes a file off a publication still being written, by the medium's id (from the publication's `media`). Returns the publication, whole."
    )]
    async fn remove_publication_medium(
        &self,
        Parameters(args): Parameters<RemoveMediumArgs>,
    ) -> Result<Json<Publication>, String> {
        let removed = self
            .state
            .remove_publication_medium(&args.publication_id, &args.media_id)
            .await
            .map_err(message)?;
        Ok(Json(removed))
    }

    #[tool(
        description = "Checks a post against each platform's limits (characters, how many images, videos or documents, one kind at a time, and whether it needs a file): a publication of the org's (`publicationId`), with any of its parts as you mean to change them (`content`, `channels`, `assetIds`), or a draft not made yet, all its parts given. Returns the `problems`, each its `platform` and what it `says` (\"X takes 280 characters; this is 312\"), none when it fits; and the `room` for text on each platform (`takes` characters, `left` of them, below zero past it). Run it before drafting or changing, and fix what it says."
    )]
    async fn check_publication(
        &self,
        Parameters(asked): Parameters<ToCheck>,
    ) -> Result<Json<Checked>, String> {
        let checked = self.state.check_publication(asked).await.map_err(message)?;
        Ok(Json(checked))
    }

    #[tool(
        description = "Schedules a publication still being written (a draft, or one already scheduled, to reschedule it) to go out at `at`, ISO 8601 with its offset (\"2026-10-27T09:00:00+03:00\"); Publora sends it then, on every channel it has. Refused, saying why, for a time past, under a minute ahead or over a year, for one that went out, or for a post breaking a limit on one of its platforms (fix it with update_publication; check_publication says what). Returns the publication, whole. Only when the user asks, in so many words, for that time: suggesting one is fine, scheduling unasked is not."
    )]
    async fn schedule_publication(
        &self,
        Parameters(args): Parameters<ScheduleArgs>,
    ) -> Result<Json<Publication>, String> {
        // The moment written, as milliseconds; one that isn't a moment is refused with its form.
        let at = ms_of(&args.at).ok_or_else(|| {
            format!(
                "{} isn't a time: write it in ISO 8601 with its offset, like 2026-10-27T09:00:00+03:00",
                args.at
            )
        })?;
        let scheduled = self
            .state
            .schedule_publication(&args.publication_id, at)
            .await
            .map_err(message)?;
        Ok(Json(scheduled))
    }

    #[tool(
        description = "Sends a publication still being written out now, on every channel it has, at Publora's time. Refused, saying why, for one that went out or a post breaking a limit on one of its platforms. Returns the publication, whole, as Publora has it then (going out, or out). Only when the user asks, in so many words, to publish it now."
    )]
    async fn publish_now(
        &self,
        Parameters(args): Parameters<PublicationArgs>,
    ) -> Result<Json<Publication>, String> {
        let published = self
            .state
            .publish_now(&args.publication_id)
            .await
            .map_err(message)?;
        Ok(Json(published))
    }

    #[tool(
        description = "Takes a scheduled publication back to a draft, so it waits for no time (a draft stays one). Refused for one that went out. Returns the publication, whole. Only when the user asks, in so many words."
    )]
    async fn unschedule_publication(
        &self,
        Parameters(args): Parameters<PublicationArgs>,
    ) -> Result<Json<Publication>, String> {
        let unscheduled = self
            .state
            .unschedule_publication(&args.publication_id)
            .await
            .map_err(message)?;
        Ok(Json(unscheduled))
    }

    #[tool(
        description = "Deletes a publication in the org's Publora (and what Xsocial knew of it), by its id from list_publications; removed is false when there was none. Only when the user asks, in so many words."
    )]
    async fn delete_publication(
        &self,
        Parameters(args): Parameters<PublicationArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .delete_publication(&args.publication_id)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }
}
