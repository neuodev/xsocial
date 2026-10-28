//! The actions on the org's publications (docs/content.md, §4.5): its posts in Publora, drafted,
//! read, changed, given the library's files and deleted through the API, and checked against
//! each platform's limits here (core's `publications::problems`), as they are written. Each lives
//! once, here, on `AppState`; the window's commands (commands/publications.rs) and the MCP tools
//! (mcp/publications.rs) are thin wrappers over them. Sending them out is stage 7's.

use futures_util::future::try_join_all;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::channels::Platform;
use xsocial_core::publications::{
    MediumKind, NewPublication, Problem, Publication, PublicationChange, PublicationPage, Room,
    Span, Status, problems, room, when_problem,
};

use xsocial_core::edits::{Edit, Edited, edited};

use super::{AppState, Error, Topic, written};
use crate::db::now;

/// What to check against the platforms' limits: a publication of the org's (`publicationId`),
/// and any of its parts as they are being written (`content`, `channels`, `assetIds`), which
/// stand for its own; or a draft not made yet, all its parts given. In JSON:
///
/// ```json
/// { "publicationId": "507f1f77bcf86cd799439011", "content": "Hiring is a team sport, and…" }
/// { "content": "Hiring…", "channels": ["twitter-123"], "assetIds": ["…"] }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToCheck {
    /// A publication of the org's, by its id (from list_publications), whose parts are checked
    /// where none is given here.
    #[serde(default)]
    pub publication_id: Option<String>,
    /// Its text, as written now.
    #[serde(default)]
    pub content: Option<String>,
    /// Its channels, as the org's channels name them: "linkedin-Tz9W5i6ZYG".
    #[serde(default)]
    pub channels: Option<Vec<String>>,
    /// The library's files it carries, by id (from list_assets).
    #[serde(default)]
    pub asset_ids: Option<Vec<String>>,
}

/// A publication's broken limits, platform by platform (none when it fits them all), and how much
/// more text each platform takes. In JSON:
///
/// ```json
/// { "problems": [{ "platform": "twitter", "says": "X takes 280 characters; this is 312" }],
///   "room": [{ "platform": "linkedin", "takes": 3000, "left": 2688 },
///            { "platform": "twitter", "takes": 280, "left": -32 }] }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Checked {
    pub problems: Vec<Problem>,
    pub room: Vec<Room>,
}

/// Which text of a publication an agent edits (`edit_publication`): its own, or its first
/// comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    Content,
    FirstComment,
}

impl AppState {
    /// Makes `edits` to `part` of the publication `id`, still being written, as it stands now
    /// (read first; no first comment is an empty one), and saves it: what an agent changes of a
    /// post, the changes only (core's `edits`). The changes made, for the agent's panel; refused
    /// in words, nothing saved, when an edit names what isn't there once. A first comment made
    /// blank is taken off.
    pub async fn edit_publication(
        &self,
        id: &str,
        part: Part,
        edits: &[Edit],
    ) -> Result<Edited, Error> {
        let publication = self.publication(id).await?;
        let before = match part {
            Part::Content => publication.content,
            Part::FirstComment => publication.first_comment.unwrap_or_default(),
        };
        let (after, made) = edited(&before, edits).map_err(Error)?;
        // "" takes the first comment off (`PublicationChange`).
        let change = match part {
            Part::Content => PublicationChange {
                content: Some(after),
                ..PublicationChange::default()
            },
            Part::FirstComment => PublicationChange {
                first_comment: Some(written(after).unwrap_or_default()),
                ..PublicationChange::default()
            },
        };
        self.update_publication(id, &change).await?;
        Ok(made)
    }

    /// A page of the org's publications, the latest made first (the scheduled, soonest first),
    /// of `status` when given, timed within `span` when given (a calendar's weeks, 62 days at
    /// most), from the page `from` names (the previous page's `next`).
    pub async fn publications(
        &self,
        status: Option<Status>,
        span: Option<Span>,
        from: Option<&str>,
    ) -> Result<PublicationPage, Error> {
        self.account
            .remote()?
            .publications(status, span, from)
            .await
    }

    /// The org's publication `id`, whole: its text, channels, media, posts and what we know of
    /// it. Refused for one Publora has none of.
    pub async fn publication(&self, id: &str) -> Result<Publication, Error> {
        self.account
            .remote()?
            .publication(id)
            .await?
            .ok_or_else(no_such_publication)
    }

    /// Drafts `draft` in the org's Publora (no time: a draft), with the library's files it names
    /// put in; the publication, whole. Refused, with why, for what can't be drafted (no text, no
    /// channel, a file Publora takes none of…).
    pub async fn draft_publication(&self, draft: &NewPublication) -> Result<Publication, Error> {
        let drafted = self.account.remote()?.draft_publication(draft).await?;
        (self.notify)(&[Topic::Publications]);
        Ok(drafted)
    }

    /// Changes what `change` gives of the publication `id`, still being written; the
    /// publication, whole. Refused for none of that id, or one that went out.
    pub async fn update_publication(
        &self,
        id: &str,
        change: &PublicationChange,
    ) -> Result<Publication, Error> {
        let changed = self
            .account
            .remote()?
            .update_publication(id, change)
            .await?
            .ok_or_else(no_such_publication)?;
        (self.notify)(&[Topic::Publications]);
        Ok(changed)
    }

    /// Deletes the publication `id` in Publora, and all we know of it; false when there was none.
    pub async fn delete_publication(&self, id: &str) -> Result<bool, Error> {
        let deleted = self.account.remote()?.delete_publication(id).await?;
        if deleted {
            (self.notify)(&[Topic::Publications]);
        }
        Ok(deleted)
    }

    /// Puts the library's file `asset_id` into the publication `id`; the publication, whole.
    pub async fn add_publication_medium(
        &self,
        id: &str,
        asset_id: &str,
    ) -> Result<Publication, Error> {
        let added = self
            .account
            .remote()?
            .add_publication_medium(id, asset_id)
            .await?;
        (self.notify)(&[Topic::Publications]);
        Ok(added)
    }

    /// Takes the medium `media_id` off the publication `id`; the publication, whole.
    pub async fn remove_publication_medium(
        &self,
        id: &str,
        media_id: &str,
    ) -> Result<Publication, Error> {
        let removed = self
            .account
            .remote()?
            .remove_publication_medium(id, media_id)
            .await?;
        (self.notify)(&[Topic::Publications]);
        Ok(removed)
    }

    /// Schedules the publication `id` at `at` (milliseconds since 1970), or reschedules one
    /// already scheduled; Publora sends it then. The publication, whole. Refused, with why, for a
    /// time past, under a minute ahead or over a year (core's `when_problem`, checked here first
    /// so nothing is asked of the API), for one that went out, or for a post breaking a limit on
    /// one of its platforms.
    pub async fn schedule_publication(&self, id: &str, at: i64) -> Result<Publication, Error> {
        if let Some(problem) = when_problem(at, now()) {
            return Err(Error(problem.to_string()));
        }
        let scheduled = self.account.remote()?.schedule_publication(id, at).await?;
        (self.notify)(&[Topic::Publications]);
        Ok(scheduled)
    }

    /// Sends the publication `id` now, at Publora's time; the publication, whole, as Publora has
    /// it then. Refused for one that went out, or a post breaking a limit.
    pub async fn publish_now(&self, id: &str) -> Result<Publication, Error> {
        let published = self.account.remote()?.publish_now(id).await?;
        (self.notify)(&[Topic::Publications]);
        Ok(published)
    }

    /// Takes the scheduled publication `id` back to a draft, waiting for no time; a draft stays
    /// one. The publication, whole. Refused for one that went out.
    pub async fn unschedule_publication(&self, id: &str) -> Result<Publication, Error> {
        let unscheduled = self.account.remote()?.unschedule_publication(id).await?;
        (self.notify)(&[Topic::Publications]);
        Ok(unscheduled)
    }

    /// The platforms' limits `asked` breaks (core's `problems`), platform by platform; none when
    /// it fits them all. Refused for a publication Publora has none of, a channel on a platform
    /// we don't publish to, or a file that isn't the library's or that Publora takes none of.
    ///
    /// A 312-character text for LinkedIn and X → X: "X takes 280 characters; this is 312".
    pub async fn check_publication(&self, asked: ToCheck) -> Result<Checked, Error> {
        // The publication it checks, if any, whose parts stand where none is given, and the
        // kinds of the files given, if any, asked at once.
        let (saved, given) = tokio::try_join!(
            async {
                match &asked.publication_id {
                    Some(id) => self.publication(id).await.map(Some),
                    None => Ok(None),
                }
            },
            async {
                match &asked.asset_ids {
                    Some(asset_ids) => self.media_kinds(asset_ids).await.map(Some),
                    None => Ok(None),
                }
            },
        )?;
        let content = asked
            .content
            .or_else(|| saved.as_ref().map(|saved| saved.content.clone()))
            .unwrap_or_default();
        let channels = asked
            .channels
            .or_else(|| saved.as_ref().map(|saved| saved.channels.clone()))
            .unwrap_or_default();

        // Each channel's platform, by its id.
        let platforms = channels
            .iter()
            .map(|channel| {
                Platform::of(channel)
                    .ok_or_else(|| Error(format!("{channel} isn't a channel Xsocial posts on")))
            })
            .collect::<Result<Vec<_>, _>>()?;

        // Its media's kinds: the files given, each read from the library; else the publication's.
        let media = match given {
            Some(kinds) => kinds,
            None => saved
                .map(|saved| {
                    saved
                        .media
                        .iter()
                        .filter_map(|medium| medium.kind)
                        .collect()
                })
                .unwrap_or_default(),
        };
        // What breaks, and what room is left for text, on each platform.
        Ok(Checked {
            problems: problems(&content, &platforms, &media),
            room: room(&content, &platforms),
        })
    }

    /// The kinds Publora takes the library's files `asset_ids` as, in order; refused for one
    /// that isn't the library's, or that Publora takes none of (a text file).
    async fn media_kinds(&self, asset_ids: &[String]) -> Result<Vec<MediumKind>, Error> {
        // Each file asked of the library at once (a post's few), kept in their order.
        let assets = try_join_all(asset_ids.iter().map(|asset_id| self.asset(asset_id))).await?;
        assets
            .into_iter()
            .map(|asset| {
                MediumKind::of(&asset.mime).ok_or_else(|| {
                    Error(format!(
                        "{} can't go in a post: Publora takes images, videos and PDFs",
                        asset.name
                    ))
                })
            })
            .collect()
    }
}

fn no_such_publication() -> Error {
    Error("there is no such publication: list_publications gives the org's".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::assets::Pasted;
    use crate::state::tests::cloud_app;
    use xsocial_core::assets::Purpose;

    // On the pretend Publora (the dev build's), the user drafts a post with a photo for LinkedIn
    // and X, checks it (fine), lengthens it past X's 280 characters (X says so), changes it,
    // takes the photo off and deletes it: the window is told of each change.
    #[tokio::test]
    async fn drafts_checks_changes_and_deletes_a_publication() {
        let (app, refreshed) = cloud_app().await;
        app.set_mock_publora(true).await.unwrap();
        let photo = app
            .add_asset_bytes(
                Pasted {
                    name: "team.png".to_string(),
                    mime: "image/png".to_string(),
                    bytes: vec![1, 2, 3],
                },
                Purpose::Content,
            )
            .await
            .unwrap();
        let before = *refreshed.lock().unwrap();
        let channels = vec![
            "linkedin-mock-jane".to_string(),
            "twitter-mock-jane".to_string(),
        ];

        let draft = app
            .draft_publication(&NewPublication {
                content: "Hiring is a team sport.".to_string(),
                channels: channels.clone(),
                first_comment: None,
                idea_id: None,
                ref_ids: Vec::new(),
                tag_ids: Vec::new(),
                asset_ids: vec![photo.id.clone()],
            })
            .await
            .unwrap();
        assert_eq!(draft.status, Status::Draft);
        assert_eq!(draft.media[0].asset_id.as_deref(), Some(photo.id.as_str()));

        let fine = app
            .check_publication(ToCheck {
                publication_id: Some(draft.id.clone()),
                ..ToCheck::default()
            })
            .await
            .unwrap();
        assert_eq!(fine.problems, []);
        let long = app
            .check_publication(ToCheck {
                publication_id: Some(draft.id.clone()),
                content: Some("x".repeat(312)),
                ..ToCheck::default()
            })
            .await
            .unwrap();
        assert_eq!(long.problems.len(), 1);
        assert_eq!(long.problems[0].platform, Platform::Twitter);
        // LinkedIn first, as the channels are: 3,000 − 312 left; X 280 − 312, past it.
        assert_eq!(long.room[0].left, 2_688);
        assert_eq!(long.room[1].left, -32);

        let changed = app
            .update_publication(
                &draft.id,
                &PublicationChange {
                    content: Some("Hiring is a team sport, and…".to_string()),
                    ..PublicationChange::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(changed.content, "Hiring is a team sport, and…");
        let without = app
            .remove_publication_medium(&draft.id, &changed.media[0].id)
            .await
            .unwrap();
        assert!(without.media.is_empty());
        let listed = app.publications(None, None, None).await.unwrap();
        assert_eq!(listed.publications[0].id, draft.id);

        assert!(app.delete_publication(&draft.id).await.unwrap());
        assert!(!app.delete_publication(&draft.id).await.unwrap());
        assert!(app.publication(&draft.id).await.is_err());
        assert_eq!(*refreshed.lock().unwrap(), before + 4);
        assert!(
            app.check_publication(ToCheck {
                content: Some("Hi".to_string()),
                channels: Some(vec!["myspace-1".to_string()]),
                ..ToCheck::default()
            })
            .await
            .is_err()
        );
    }

    // On the pretend Publora, a time past is refused before the API is asked; a draft is
    // scheduled a day ahead, taken back to a draft, then published now: the window is told of
    // each.
    #[tokio::test]
    async fn schedules_unschedules_and_publishes_a_publication() {
        let (app, refreshed) = cloud_app().await;
        app.set_mock_publora(true).await.unwrap();
        let draft = app
            .draft_publication(&NewPublication {
                content: "Hiring is a team sport.".to_string(),
                channels: vec!["linkedin-mock-jane".to_string()],
                first_comment: None,
                idea_id: None,
                ref_ids: Vec::new(),
                tag_ids: Vec::new(),
                asset_ids: Vec::new(),
            })
            .await
            .unwrap();
        let before = *refreshed.lock().unwrap();
        let day = 24 * 60 * 60 * 1000;

        let past = app.schedule_publication(&draft.id, now() - 60_000).await;
        assert_eq!(past.unwrap_err().0, "That time has passed: pick one ahead");
        let at = now() + day;
        let scheduled = app.schedule_publication(&draft.id, at).await.unwrap();
        assert_eq!(scheduled.status, Status::Scheduled);
        assert_eq!(scheduled.scheduled_at, Some(at));
        let back = app.unschedule_publication(&draft.id).await.unwrap();
        assert_eq!(back.status, Status::Draft);
        let published = app.publish_now(&draft.id).await.unwrap();
        assert_eq!(published.status, Status::Published);
        assert_eq!(*refreshed.lock().unwrap(), before + 3);
    }
}
