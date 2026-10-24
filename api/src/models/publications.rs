//! What we know of the org's publications that Publora has no place for (migrations/
//! 0022_publications.sql): who drafted each and its idea (`publication_sources`), its refs
//! (`publication_refs`), its tags (`publication_tags`), and which file of the library each of its
//! media is (`publication_assets`), all keyed by Publora's post group id. And the pretend
//! Publora's posts (`mock_publications`), for an org developing with it ([`MockPublications`]).

use serde::Deserialize;
use worker::D1Type;
use xsocial_core::ideas::ContentTag;
use xsocial_core::publications::{
    ListedPlatform, ListedPost, Ours, Pagination, PlatformPost, PostComment, PostGroup, PostMedium,
    iso_of,
};

use super::{Db, changes, json, ms, optional};
use crate::publora::{Sending, Span};

pub struct Publications<'a> {
    pub(super) db: &'a Db,
}

/// The tags of a publication, by name, as a JSON array, for `publication`.
const TAGS: &str = "(SELECT json_group_array(json_object('id', t.id, 'name', t.name,
                                                    'createdAt', t.created_at))
     FROM (SELECT t.id, t.name, t.created_at FROM publication_tags AS pt
           JOIN content_tags AS t ON t.id = pt.tag_id
           WHERE pt.org_id = s.org_id AND pt.publication_id = s.publication_id
           ORDER BY t.name COLLATE NOCASE, t.id) AS t)";

/// What D1 knows of one publication, flat, its lists as JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    publication_id: String,
    idea_id: Option<String>,
    created_by: String,
    ref_ids: String,
    tags: String,
    assets: String,
}

/// A media id and the asset it is, as the `assets` JSON holds each.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link {
    media_id: String,
    asset_id: String,
}

impl Row {
    fn ours(self) -> worker::Result<(String, Ours)> {
        let read = |what: &str, error: serde_json::Error| {
            worker::Error::RustError(format!(
                "publication {}'s {what}: {error}",
                self.publication_id
            ))
        };
        let ref_ids: Vec<String> =
            serde_json::from_str(&self.ref_ids).map_err(|error| read("refs", error))?;
        let tags: Vec<ContentTag> =
            serde_json::from_str(&self.tags).map_err(|error| read("tags", error))?;
        let links: Vec<Link> =
            serde_json::from_str(&self.assets).map_err(|error| read("assets", error))?;
        let ours = Ours {
            idea_id: self.idea_id,
            ref_ids,
            tags,
            created_by: Some(self.created_by),
            assets: links
                .into_iter()
                .map(|link| (link.media_id, link.asset_id))
                .collect(),
        };
        Ok((self.publication_id, ours))
    }
}

impl Publications<'_> {
    /// Records that `member` drafted `org`'s publication `id` at `now`, from the idea `idea_id`
    /// if any (the org's, checked by the caller).
    pub async fn save(
        &self,
        org: &str,
        id: &str,
        member: &str,
        idea_id: Option<&str>,
        now: i64,
    ) -> worker::Result<()> {
        self.db
            .statement(
                "INSERT INTO publication_sources (org_id, publication_id, created_by, idea_id,
                                                  created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(member),
                    optional(idea_id),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// What D1 knows of `org`'s publications `ids`, by id; those it knows nothing of (made in
    /// Publora's app) left out.
    pub async fn ours(&self, org: &str, ids: &[String]) -> worker::Result<Vec<(String, Ours)>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT s.publication_id AS publicationId, s.idea_id AS ideaId,
                            s.created_by AS createdBy,
                            (SELECT json_group_array(ref_id) FROM publication_refs
                             WHERE org_id = s.org_id AND publication_id = s.publication_id)
                                AS refIds,
                            {TAGS} AS tags,
                            (SELECT json_group_array(json_object('mediaId', media_id,
                                                                 'assetId', asset_id))
                             FROM publication_assets
                             WHERE org_id = s.org_id AND publication_id = s.publication_id)
                                AS assets
                     FROM publication_sources AS s
                     WHERE s.org_id = ?1
                       AND s.publication_id IN (SELECT value FROM json_each(?2))"
                ),
                &[D1Type::Text(org), D1Type::Text(&json(ids)?)],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::ours).collect()
    }

    /// What D1 knows of `org`'s publication `id`; all empty for one made in Publora's app.
    pub async fn ours_of(&self, org: &str, id: &str) -> worker::Result<Ours> {
        let found = self.ours(org, &[id.to_string()]).await?;
        Ok(found
            .into_iter()
            .next()
            .map(|(_, ours)| ours)
            .unwrap_or_default())
    }

    /// Gives `org`'s publication `id` these refs and content tags (each the org's, checked by
    /// the caller), in place of those it had; `None` keeps what it had. Nothing for one made in
    /// Publora's app, which has no row to link to (it is drafted again from Xsocial to get one).
    pub async fn link(
        &self,
        org: &str,
        id: &str,
        ref_ids: Option<&[String]>,
        tag_ids: Option<&[String]>,
    ) -> worker::Result<()> {
        // Each list given is cleared, then written whole, together, so a reader never sees half.
        let mut statements = Vec::new();
        if let Some(ref_ids) = ref_ids {
            statements.push(self.db.statement(
                "DELETE FROM publication_refs WHERE org_id = ?1 AND publication_id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?);
            statements.push(self.db.statement(
                "INSERT INTO publication_refs (org_id, publication_id, ref_id)
                 SELECT ?1, ?2, value FROM json_each(?3)
                 WHERE EXISTS (SELECT 1 FROM publication_sources
                               WHERE org_id = ?1 AND publication_id = ?2)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(&json(ref_ids)?),
                ],
            )?);
        }
        if let Some(tag_ids) = tag_ids {
            statements.push(self.db.statement(
                "DELETE FROM publication_tags WHERE org_id = ?1 AND publication_id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?);
            statements.push(self.db.statement(
                "INSERT INTO publication_tags (org_id, publication_id, tag_id)
                 SELECT ?1, ?2, value FROM json_each(?3)
                 WHERE EXISTS (SELECT 1 FROM publication_sources
                               WHERE org_id = ?1 AND publication_id = ?2)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(&json(tag_ids)?),
                ],
            )?);
        }
        if statements.is_empty() {
            return Ok(());
        }
        self.db.batch(statements).await
    }

    /// Records that the medium `media_id` of `org`'s publication `id` is the library's file
    /// `asset_id`; nothing for one made in Publora's app.
    pub async fn attach(
        &self,
        org: &str,
        id: &str,
        media_id: &str,
        asset_id: &str,
    ) -> worker::Result<()> {
        self.db
            .statement(
                "INSERT INTO publication_assets (org_id, publication_id, media_id, asset_id)
                 SELECT ?1, ?2, ?3, ?4
                 WHERE EXISTS (SELECT 1 FROM publication_sources
                               WHERE org_id = ?1 AND publication_id = ?2)
                 ON CONFLICT DO NOTHING",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(media_id),
                    D1Type::Text(asset_id),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Forgets that the medium `media_id` of `org`'s publication `id` was a file of the library.
    pub async fn detach(&self, org: &str, id: &str, media_id: &str) -> worker::Result<()> {
        self.db
            .statement(
                "DELETE FROM publication_assets
                 WHERE org_id = ?1 AND publication_id = ?2 AND media_id = ?3",
                &[D1Type::Text(org), D1Type::Text(id), D1Type::Text(media_id)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Forgets all we know of `org`'s publication `id`, its links with it; false when we knew
    /// nothing of it.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM publication_sources WHERE org_id = ?1 AND publication_id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}

// --- the pretend Publora's posts -----------------------------------------------------------

impl Publications<'_> {
    /// Marks the library's files that went out in `org`'s publication `id` as shipped at `now`,
    /// each the first time only (a file posted twice keeps its first day); how many were marked.
    /// Someone else's file (a `reference`) never ships, and is left as it is.
    pub async fn ship(&self, org: &str, id: &str, now: i64) -> worker::Result<usize> {
        let result = self
            .db
            .statement(
                "UPDATE assets SET shipped_at = ?3
                 WHERE org_id = ?1 AND shipped_at IS NULL AND purpose <> 'reference'
                   AND id IN (SELECT asset_id FROM publication_assets
                              WHERE org_id = ?1 AND publication_id = ?2)",
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?
            .run()
            .await?;
        changes(&result)
    }
}

pub struct MockPublications<'a> {
    pub(super) db: &'a Db,
}

/// A pretend post group as D1 keeps it, its lists as JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MockRow {
    id: String,
    content: String,
    platforms: String,
    status: String,
    scheduled_time: Option<String>,
    first_comment: Option<String>,
    media: String,
    created_at: i64,
    updated_at: i64,
}

/// A pretend medium as `mock_publications.media` keeps each.
#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MockMedium {
    media_id: String,
    source_file_name: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    mime_type: Option<String>,
    status: String,
}

impl MockRow {
    fn platforms(&self) -> worker::Result<Vec<String>> {
        serde_json::from_str(&self.platforms)
            .map_err(|error| worker::Error::RustError(format!("mock post {}: {error}", self.id)))
    }

    fn media(&self) -> worker::Result<Vec<MockMedium>> {
        serde_json::from_str(&self.media)
            .map_err(|error| worker::Error::RustError(format!("mock post {}: {error}", self.id)))
    }

    /// The row in Publora's words, as get-post answers: one post per channel, each as its group
    /// stands, with an id on the platform once out, the group's own: "mock-<group>", which links
    /// nowhere (core's `metrics::link`) and the pretend metrics are read from.
    fn group(self) -> worker::Result<PostGroup> {
        let platforms = self.platforms()?;
        let media = self.media()?;
        let posted_id = (self.status == "published").then(|| format!("mock-{}", self.id));
        let posts = platforms
            .iter()
            .filter_map(|platform_id| platform_id.split_once('-'))
            .map(|(platform, id)| PlatformPost {
                platform: platform.to_string(),
                platform_id: id.to_string(),
                content: Some(self.content.clone()),
                status: self.status.clone(),
                posted_id: posted_id.clone(),
                error: None,
            })
            .collect();
        Ok(PostGroup {
            post_group_id: self.id,
            status: self.status,
            content: Some(self.content),
            scheduled_time: self.scheduled_time,
            platforms,
            first_comments: self
                .first_comment
                .map(|text| vec![PostComment { text }])
                .unwrap_or_default(),
            posts,
            media: media
                .into_iter()
                .map(|medium| PostMedium {
                    media_id: medium.media_id,
                    source_file_name: medium.source_file_name,
                    kind: medium.kind,
                    mime_type: medium.mime_type,
                    status: medium.status,
                })
                .collect(),
        })
    }

    /// The row as list-posts lists it.
    fn listed(self) -> worker::Result<ListedPost> {
        let platforms = self.platforms()?;
        let media = self.media()?;
        let time = |at: i64| {
            iso_of(at).ok_or_else(|| worker::Error::RustError(format!("mock post {}", self.id)))
        };
        Ok(ListedPost {
            created_at: time(self.created_at)?,
            updated_at: time(self.updated_at)?,
            post_group_id: self.id,
            content: self.content,
            status: self.status,
            scheduled_time: self.scheduled_time,
            platforms: platforms
                .into_iter()
                .map(|platform_id| ListedPlatform { platform_id })
                .collect(),
            media_urls: media.into_iter().map(|medium| medium.media_id).collect(),
        })
    }
}

/// A pretend file to attach: its name and type, as Publora would record them.
pub struct MockFile<'a> {
    pub name: &'a str,
    pub mime: &'a str,
    pub kind: Option<&'a str>,
}

/// The columns of a pretend post group.
const MOCK: &str = "id, content, platforms, status, scheduled_time AS scheduledTime,
    first_comment AS firstComment, media, created_at AS createdAt, updated_at AS updatedAt";

impl MockPublications<'_> {
    /// Makes `org`'s pretend draft `id` of `content` on `platforms`, with `first_comment`, at
    /// `now`.
    pub async fn create(
        &self,
        org: &str,
        id: &str,
        content: &str,
        platforms: &[String],
        first_comment: Option<&str>,
        now: i64,
    ) -> worker::Result<()> {
        self.db
            .statement(
                "INSERT INTO mock_publications (org_id, id, content, platforms, status,
                                                first_comment, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'draft', ?5, ?6, ?6)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(content),
                    D1Type::Text(&json(platforms)?),
                    optional(first_comment),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// `org`'s pretend post group `id`, in Publora's words; `None` for none.
    pub async fn get(&self, org: &str, id: &str) -> worker::Result<Option<PostGroup>> {
        let row: Option<MockRow> = self
            .db
            .statement(
                &format!("SELECT {MOCK} FROM mock_publications WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(MockRow::group).transpose()
    }

    /// A page of `org`'s pretend post groups, `limit` of them from the `page`th (1 the first),
    /// of `status` when given (Publora's word), timed within `span` when given (both ends in;
    /// one with no time left out, as Publora leaves it), as list-posts answers.
    pub async fn list(
        &self,
        org: &str,
        status: Option<&str>,
        (page, limit): (u32, u32),
        span: Option<&Span>,
    ) -> worker::Result<(Vec<ListedPost>, Pagination)> {
        // One more than asked, to know whether another page follows; the scheduled soonest first
        // (their times, one fixed form, sort as text), as Publora lists them, what went out the
        // latest out first, any other the latest made first.
        let order = match status {
            Some("scheduled") => "scheduled_time ASC, id ASC",
            Some("published" | "partially_published") => "scheduled_time DESC, id DESC",
            _ => "created_at DESC, id DESC",
        };
        let rows: Vec<MockRow> = self
            .db
            .statement(
                &format!(
                    "SELECT {MOCK} FROM mock_publications
                     WHERE org_id = ?1 AND (?2 IS NULL OR status = ?2)
                       AND (?5 IS NULL OR scheduled_time BETWEEN ?5 AND ?6)
                     ORDER BY {order} LIMIT ?3 OFFSET ?4"
                ),
                &[
                    D1Type::Text(org),
                    optional(status),
                    D1Type::Integer((limit + 1) as i32),
                    D1Type::Integer(((page.max(1) - 1) * limit) as i32),
                    optional(span.map(|span| span.from.as_str())),
                    optional(span.map(|span| span.to.as_str())),
                ],
            )?
            .all()
            .await?
            .results()?;
        let has_next_page = rows.len() > limit as usize;
        let posts = rows
            .into_iter()
            .take(limit as usize)
            .map(MockRow::listed)
            .collect::<worker::Result<Vec<_>>>()?;
        Ok((
            posts,
            Pagination {
                page: page.max(1),
                has_next_page,
            },
        ))
    }

    /// Changes `org`'s pretend post group `id`: each part given replaces what it had (an empty
    /// first comment takes it off), at `now`; false for none.
    pub async fn update(
        &self,
        org: &str,
        id: &str,
        content: Option<&str>,
        platforms: Option<&[String]>,
        first_comment: Option<Option<&str>>,
        now: i64,
    ) -> worker::Result<bool> {
        let platforms = platforms.map(json).transpose()?;
        let result = self
            .db
            .statement(
                "UPDATE mock_publications SET
                     content = coalesce(?3, content),
                     platforms = coalesce(?4, platforms),
                     first_comment = CASE WHEN ?5 THEN ?6 ELSE first_comment END,
                     updated_at = ?7
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    optional(content),
                    optional(platforms.as_deref()),
                    D1Type::Boolean(first_comment.is_some()),
                    optional(first_comment.flatten()),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Sends `org`'s pretend post group `id` as `sending` says, at `now`; false for none.
    ///
    /// | sending                        | status    | scheduled_time               |
    /// | ------------------------------ | --------- | ---------------------------- |
    /// | `At("2026-03-01T14:00:00.000Z")` | scheduled | 2026-03-01T14:00:00.000Z   |
    /// | `Now`                          | published | now                          |
    /// | `Draft`                        | draft     | kept, as Publora keeps it    |
    pub async fn send(
        &self,
        org: &str,
        id: &str,
        sending: &Sending,
        now: i64,
    ) -> worker::Result<bool> {
        let at_now = iso_of(now).ok_or_else(|| worker::Error::RustError(format!("time {now}")))?;
        let (status, time) = match sending {
            Sending::At(time) => ("scheduled", Some(time.as_str())),
            Sending::Now => ("published", Some(at_now.as_str())),
            Sending::Draft => ("draft", None),
        };
        let result = self
            .db
            .statement(
                "UPDATE mock_publications SET status = ?3,
                                              scheduled_time = coalesce(?4, scheduled_time),
                                              updated_at = ?5
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(status),
                    optional(time),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Publishes `org`'s pretend post groups whose time has come by `now`, as Publora's
    /// scheduler would: one scheduled at 14:00 reads as published from 14:00 on. Times are
    /// compared as written, each in one fixed form ("2026-03-01T14:00:00.000Z"), whose order is
    /// time's.
    pub async fn publish_due(&self, org: &str, now: i64) -> worker::Result<()> {
        let at_now = iso_of(now).ok_or_else(|| worker::Error::RustError(format!("time {now}")))?;
        self.db
            .statement(
                "UPDATE mock_publications SET status = 'published', updated_at = ?3
                 WHERE org_id = ?1 AND status = 'scheduled' AND scheduled_time <= ?2",
                &[D1Type::Text(org), D1Type::Text(&at_now), ms(now)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Attaches the pretend `file` to `org`'s pretend post group `id` as the medium `media_id`,
    /// ready at once, at `now`; false for none. One scheduled goes back to draft, as Publora
    /// demotes it.
    pub async fn attach(
        &self,
        org: &str,
        id: &str,
        media_id: &str,
        file: &MockFile<'_>,
        now: i64,
    ) -> worker::Result<bool> {
        let medium = MockMedium {
            media_id: media_id.to_string(),
            source_file_name: Some(file.name.to_string()),
            kind: file.kind.map(str::to_string),
            mime_type: Some(file.mime.to_string()),
            status: "ready".to_string(),
        };
        let result = self
            .db
            .statement(
                "UPDATE mock_publications SET media = json_insert(media, '$[#]', json(?3)),
                                              status = CASE status WHEN 'scheduled' THEN 'draft'
                                                                   ELSE status END,
                                              updated_at = ?4
                 WHERE org_id = ?1 AND id = ?2",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(&json(&medium)?),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Takes the medium `media_id` off `org`'s pretend post groups, at `now`; false when none
    /// had it.
    pub async fn detach(&self, org: &str, media_id: &str, now: i64) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE mock_publications SET
                     media = (SELECT json_group_array(json(value)) FROM json_each(media)
                              WHERE json_extract(value, '$.mediaId') <> ?2),
                     updated_at = ?3
                 WHERE org_id = ?1 AND EXISTS (SELECT 1 FROM json_each(media)
                                              WHERE json_extract(value, '$.mediaId') = ?2)",
                &[D1Type::Text(org), D1Type::Text(media_id), ms(now)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Deletes `org`'s pretend post group `id`; false for none.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM mock_publications WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
