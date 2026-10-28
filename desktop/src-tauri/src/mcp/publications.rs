//! The MCP tools on the org's publications (docs/content.md, §4.5 and §5): one tool per
//! `AppState` action (state/publications.rs), as the window's commands are
//! (commands/publications.rs), so Claude can draft, read, change, check, schedule, publish,
//! unschedule and delete the org's posts in Publora as the user can, and read how they did and
//! the channels' totals (state/metrics.rs, commands/metrics.rs). Unasked, it only drafts:
//! sending and deleting are only ever on the user's word, as each tool's description says. A
//! table of tools of its own, `publications_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use xsocial_core::edits::{Edit, Edited};
use xsocial_core::insights::answer::Insights;
use xsocial_core::metrics::{ChannelStats, PublicationMetrics};
use xsocial_core::publications::{
    NewPublication, Publication, PublicationChange, PublicationPage, Span, Status, ms_of,
};

use super::{Removed, Server, message};
use crate::db::now;
use crate::state::publications::{Checked, Part, ToCheck};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationsArgs {
    /// Only those in this status: `draft`, `scheduled`, `published`, `partially-published` or
    /// `failed`.
    #[serde(default)]
    pub status: Option<Status>,
    /// Only those going out (or gone out) on or after this moment, ISO 8601 with its offset:
    /// "2026-10-26T00:00:00+03:00". Given with `before`, 62 days apart at most.
    #[serde(default)]
    pub after: Option<String>,
    /// Only those going out (or gone out) on or before this moment, ISO 8601 with its offset.
    #[serde(default)]
    pub before: Option<String>,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
}

/// The span `after` and `before` give, read as moments; none when neither is given. Refused,
/// with the form a moment takes, for one that isn't one, or one without the other.
///
/// | after                       | before                      | span                     |
/// | --------------------------- | --------------------------- | ------------------------ |
/// | none                        | none                        | none                     |
/// | "2026-10-26T00:00:00+03:00" | "2026-11-02T00:00:00+03:00" | that week, as ms         |
/// | "2026-10-26T00:00:00+03:00" | none                        | refused: give both       |
/// | "next week"                 | "2026-11-02T00:00:00+03:00" | refused: not a time      |
fn span_of(after: Option<&str>, before: Option<&str>) -> Result<Option<Span>, String> {
    let moment = |written: &str| {
        ms_of(written).ok_or_else(|| {
            format!(
                "{written} isn't a time: write it in ISO 8601 with its offset, like 2026-10-26T00:00:00+03:00"
            )
        })
    };
    match (after, before) {
        (None, None) => Ok(None),
        (Some(after), Some(before)) => Ok(Some(Span {
            after: moment(after)?,
            before: moment(before)?,
        })),
        _ => Err("give `after` and `before` together".to_string()),
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationArgs {
    /// The publication's id, from list_publications.
    pub publication_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InsightsArgs {
    /// The period's start, ISO 8601 with its offset: "2026-09-01T00:00:00+03:00". Given with
    /// `before`; both left out for the last 30 days.
    #[serde(default)]
    pub after: Option<String>,
    /// The period's end, ISO 8601 with its offset, 92 days after `after` at most.
    #[serde(default)]
    pub before: Option<String>,
}

/// The 30 days up to `now`, in milliseconds: the period insights read when none is given.
///
/// now 1,792,886,400,000 (25 Oct 2026, 00:00 UTC) → 1,790,294,400,000 (25 Sep) to then.
fn last_month(now: i64) -> Span {
    const DAYS_30: i64 = 30 * 24 * 60 * 60 * 1000;
    Span {
        after: now - DAYS_30,
        before: now,
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChannelArgs {
    /// The channel, as list_channels names it: "linkedin-Tz9W5i6ZYG".
    pub channel: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditPublicationArgs {
    /// The publication's id, from list_publications.
    pub publication_id: String,
    /// Which of its texts: its own ("content") or its first comment ("first-comment").
    pub part: Part,
    /// The changes to it, made in turn.
    pub edits: Vec<Edit>,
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
        description = "A page of the org's publications (its posts in Publora: drafts, scheduled, published, failed), the latest made first (the scheduled, soonest first): each its `id`, `status`, `content`, `channels` (as list_channels names them), `scheduledAt`, how many files it carries (`media`), and the `ideaId` and content `tags` it was drafted with. Keep to a `status`, and to those timed between `after` and `before` (ISO 8601 with its offset, both given, 62 days apart at most: \"what goes out next week\"); page with `cursor` set to the previous page's `next`. get_publication reads one whole."
    )]
    async fn list_publications(
        &self,
        Parameters(args): Parameters<PublicationsArgs>,
    ) -> Result<Json<PublicationPage>, String> {
        let span = span_of(args.after.as_deref(), args.before.as_deref())?;
        let page = self
            .state
            .publications(args.status, span, args.cursor.as_deref())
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
        description = "Changes a publication still being written (a draft, or one scheduled): its `channels`, `refIds` or `tagIds`; each part left out stays. Its text and first comment are changed with edit_publication, never here. One that went out, or failed, can't be changed. Returns the publication, whole."
    )]
    async fn update_publication(
        &self,
        Parameters(args): Parameters<UpdatePublicationArgs>,
    ) -> Result<Json<Publication>, String> {
        if args.change.content.is_some() || args.change.first_comment.is_some() {
            return Err(
                "A post's text and first comment are changed with edit_publication: give only the pieces that change."
                    .to_string(),
            );
        }
        let changed = self
            .state
            .update_publication(&args.publication_id, &args.change)
            .await
            .map_err(message)?;
        Ok(Json(changed))
    }

    #[tool(
        description = "Edits a publication still being written (a draft, or one scheduled), as a file is edited: its text (`part`: \"content\") or its first comment (\"first-comment\"). Each of `edits` names a piece of it exactly as it stands now (`old`, read with get_publication; with enough around it to stand only once, or `all` for every place) and what goes in its place (`new`; empty to take it out), made in turn. Give only what changes, never the post again. To write a first comment where there is none, a single edit with an empty `old`; made blank, it is taken off. A piece not there, or there more than once, is refused and nothing changes. Check the new text with check_publication after. Returns the changes made."
    )]
    async fn edit_publication(
        &self,
        Parameters(args): Parameters<EditPublicationArgs>,
    ) -> Result<Json<Edited>, String> {
        let made = self
            .state
            .edit_publication(&args.publication_id, args.part, &args.edits)
            .await
            .map_err(message)?;
        Ok(Json(made))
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
        description = "How a publication did on each of its channels, read from Publora now (lifetime figures, never stored): per channel its `platform`, `link` to the post on the platform once out (none where the platform's id can't say, as on Mastodon), and `metrics`: `impressions`, `reach`, `reactions`, `comments`, `reposts`, `quotes`, `saves`, each null where the platform doesn't count it. Publora measures LinkedIn, Mastodon and Bluesky only; a post with no metrics says why in `unmeasured`: `not-out` (not published there yet), `unreported` (X and other platforms), `unavailable` (none just now: ask again later), `plan` (the org's Publora plan has no analytics; Pro does). Never invent a figure that isn't here."
    )]
    async fn get_publication_metrics(
        &self,
        Parameters(args): Parameters<PublicationArgs>,
    ) -> Result<Json<PublicationMetrics>, String> {
        let metrics = self
            .state
            .publication_metrics(&args.publication_id)
            .await
            .map_err(message)?;
        Ok(Json(metrics))
    }

    #[tool(
        description = "What the org's posts that went out in a period say, read from Publora now (lifetime figures) and computed, in the user's time zone; the last 30 days unless `after` and `before` are given (ISO 8601 with its offset, both, 92 days apart at most). `publications` and `posts` (one per channel Publora measured: LinkedIn, Mastodon, Bluesky) went out in it. `weeks`: by the Monday of the week posts went out, their `posts`, `impressions`, `interactions` (reactions, comments, reposts, quotes) and `rate` (interactions over impressions, of the posts whose impressions are counted: LinkedIn's; a fraction, 0.041 is 4.1%). `bestTimes`: per channel, how many posts `counted` (a week old or more, with a rate) and its `best` weekday and hour (0-23) with the highest median rate among times of 3 posts or more, with that `rate` and its `posts`; null under 10 counted posts: say it isn't known yet. `whatWorks`: the median rate by `formats` (text, image, video, document), content `tags`, `lengths` (short under 300 characters, medium, long from 1,300) and `sources` (ref: drafted from a ref; own), each group's `key`, `posts` and `rate`, the best first; few posts make a weak sign, so say how many. `top`: the 5 best publications `byInteractions` and `byRate` (each `id` for get_publication, `title`, `at`, `interactions`, `impressions`, `rate`). Use it to explain how the content does and to suggest what and when to post; never state a figure that isn't here."
    )]
    async fn get_content_insights(
        &self,
        Parameters(args): Parameters<InsightsArgs>,
    ) -> Result<Json<Insights>, String> {
        let span = span_of(args.after.as_deref(), args.before.as_deref())?
            .unwrap_or_else(|| last_month(now()));
        let insights = self.state.content_insights(span).await.map_err(message)?;
        Ok(Json(insights))
    }

    #[tool(
        description = "A channel's totals, read from Publora now: its `followers` (LinkedIn, Mastodon, Bluesky), and on LinkedIn `totals`, how all its posts did together over its life (`impressions`, `reach`, `reactions`, `comments`, `reposts`). On other platforms neither, and `unmeasured` says why (`unreported`, `unavailable`, `plan`). Refused for a channel the org's Publora hasn't (list_channels gives them)."
    )]
    async fn get_channel_stats(
        &self,
        Parameters(args): Parameters<ChannelArgs>,
    ) -> Result<Json<ChannelStats>, String> {
        let stats = self
            .state
            .channel_stats(&args.channel)
            .await
            .map_err(message)?;
        Ok(Json(stats))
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

#[cfg(test)]
mod tests {
    use super::*;

    // With no period given, insights read the 30 days up to now.
    #[test]
    fn reads_the_last_month_by_default() {
        let october_25 = 1_792_886_400_000;
        assert_eq!(
            last_month(october_25),
            Span {
                after: 1_790_294_400_000,
                before: october_25,
            }
        );
    }

    #[test]
    fn reads_a_span_of_moments_with_their_offsets() {
        assert_eq!(span_of(None, None), Ok(None));
        // 1 March 2026, 03:00 in UTC+3 is midnight UTC; a week on.
        assert_eq!(
            span_of(
                Some("2026-03-01T03:00:00+03:00"),
                Some("2026-03-08T00:00:00Z")
            ),
            Ok(Some(Span {
                after: 1_772_323_200_000,
                before: 1_772_928_000_000,
            }))
        );
        assert!(span_of(Some("2026-03-01T00:00:00Z"), None).is_err());
        assert!(
            span_of(Some("next week"), Some("2026-03-08T00:00:00Z"))
                .unwrap_err()
                .contains("ISO 8601")
        );
    }
}
