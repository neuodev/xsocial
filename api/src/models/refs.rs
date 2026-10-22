//! The posts the org's members saved as references for their own, one [`Ref`] per post per org,
//! as the Chrome extension's panel showed them beside a LinkedIn page that lists posts. See
//! migrations/0007_views.sql, and the desktop's models/refs.rs, whose rules these follow (the post's
//! shape and how it is saved: packages/core, `refs`).

use serde::{Deserialize, Serialize};
use worker::D1Type;
use xsocial_core::refs::{Author, Counts, Media, Post, Posted};

use super::{Db, changes, json, ms, optional};

pub struct Refs<'a> {
    pub(super) db: &'a Db,
}

/// A saved post, as the desktop's `Ref`: the post as a page last showed it, its note, who saved
/// it and when. In JSON, the post's fields beside these.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ref {
    pub id: String,
    #[serde(flatten)]
    pub post: Post,
    pub note: Option<String>,
    /// The member who saved it first.
    pub saved_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A ref as D1 answers it: flat, its media as JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    urn: String,
    url: String,
    author_name: Option<String>,
    author_url: Option<String>,
    author_picture_url: Option<String>,
    author_headline: Option<String>,
    context: Option<String>,
    text: Option<String>,
    media: String,
    reactions: Option<i64>,
    comments: Option<i64>,
    reposts: Option<i64>,
    posted_at: Option<i64>,
    precision: Option<i64>,
    page_url: String,
    note: Option<String>,
    saved_by: String,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    fn saved(self) -> worker::Result<Ref> {
        let media: Vec<Media> = serde_json::from_str(&self.media).map_err(|error| {
            worker::Error::RustError(format!("ref {}'s media: {error}", self.id))
        })?;
        Ok(Ref {
            id: self.id,
            post: Post {
                urn: self.urn,
                url: self.url,
                author: Author {
                    name: self.author_name,
                    url: self.author_url,
                    picture_url: self.author_picture_url,
                    headline: self.author_headline,
                },
                context: self.context,
                text: self.text,
                media,
                counts: Counts {
                    reactions: self.reactions,
                    comments: self.comments,
                    reposts: self.reposts,
                },
                // The table's CHECK keeps the two together.
                posted: self
                    .posted_at
                    .zip(self.precision)
                    .map(|(at, precision)| Posted { at, precision }),
                page_url: self.page_url,
            },
            note: self.note,
            saved_by: self.saved_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

const REF: &str = "id, urn, url, author_name AS authorName, author_url AS authorUrl,
    author_picture_url AS authorPictureUrl, author_headline AS authorHeadline, context, text,
    media, reactions, comments, reposts, posted_at AS postedAt, precision, page_url AS pageUrl,
    note, saved_by AS savedBy, created_at AS createdAt, updated_at AS updatedAt";

impl Refs<'_> {
    /// Saves `post` in `org` as a ref, by `member` at `now`, or, saved already (by its URN),
    /// brings it up to date with what the page shows now; the ref. What the page shows replaces
    /// what was kept, but what it does not show (a field it leaves null, media it shows none of)
    /// keeps what an earlier page showed, and the ref keeps who saved it first and when.
    ///
    /// | kept                          | page shows now                 | after                          |
    /// | ----------------------------- | ------------------------------ | ------------------------------ |
    /// | nothing                       | 6 reactions, an image          | 6 reactions, the image         |
    /// | 6 reactions, an image         | 9 reactions, an image          | 9 reactions, the image         |
    /// | 6 reactions, an image         | no count, no media (not drawn) | 6 reactions, the image         |
    pub async fn save(
        &self,
        org: &str,
        id: &str,
        member: &str,
        post: &Post,
        now: i64,
    ) -> worker::Result<Ref> {
        let media = json(&post.media)?;
        let posted_at = post.posted.map(|posted| posted.at);
        let precision = post.posted.map(|posted| posted.precision);
        let count = |count: Option<i64>| count.map_or(D1Type::Null, ms);
        let row: Option<Row> = self
            .db
            .statement(
                &format!(
                    "INSERT INTO refs
                         (id, org_id, saved_by, urn, url, author_name, author_url,
                          author_picture_url, author_headline, context, text, media, reactions,
                          comments, reposts, posted_at, precision, page_url, created_at,
                          updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                             ?16, ?17, ?18, ?19, ?19)
                     ON CONFLICT (org_id, urn) DO UPDATE SET
                         url = excluded.url,
                         author_name = coalesce(excluded.author_name, author_name),
                         author_url = coalesce(excluded.author_url, author_url),
                         author_picture_url = coalesce(excluded.author_picture_url,
                                                       author_picture_url),
                         author_headline = coalesce(excluded.author_headline, author_headline),
                         context = coalesce(excluded.context, context),
                         text = coalesce(excluded.text, text),
                         media = CASE WHEN json_array_length(excluded.media) > 0
                                      THEN excluded.media ELSE media END,
                         reactions = coalesce(excluded.reactions, reactions),
                         comments = coalesce(excluded.comments, comments),
                         reposts = coalesce(excluded.reposts, reposts),
                         posted_at = coalesce(excluded.posted_at, posted_at),
                         precision = CASE WHEN excluded.posted_at IS NULL
                                          THEN precision ELSE excluded.precision END,
                         page_url = excluded.page_url,
                         updated_at = excluded.updated_at
                     RETURNING {REF}"
                ),
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(&post.urn),
                    D1Type::Text(&post.url),
                    optional(post.author.name.as_deref()),
                    optional(post.author.url.as_deref()),
                    optional(post.author.picture_url.as_deref()),
                    optional(post.author.headline.as_deref()),
                    optional(post.context.as_deref()),
                    optional(post.text.as_deref()),
                    D1Type::Text(&media),
                    count(post.counts.reactions),
                    count(post.counts.comments),
                    count(post.counts.reposts),
                    count(posted_at),
                    count(precision),
                    D1Type::Text(&post.page_url),
                    ms(now),
                ],
            )?
            .first(None)
            .await?;
        row.ok_or_else(|| worker::Error::RustError("saving a ref returned no row".into()))?
            .saved()
    }

    /// `org`'s refs, the latest saved first.
    pub async fn list(&self, org: &str) -> worker::Result<Vec<Ref>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {REF} FROM refs WHERE org_id = ?1 ORDER BY created_at DESC, id DESC"
                ),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::saved).collect()
    }

    /// `org`'s refs among the posts `urns`, in no particular order.
    pub async fn among(&self, org: &str, urns: &[String]) -> worker::Result<Vec<Ref>> {
        let urns = json(urns)?;
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {REF} FROM refs
                     WHERE org_id = ?1 AND urn IN (SELECT value FROM json_each(?2))"
                ),
                &[D1Type::Text(org), D1Type::Text(&urns)],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::saved).collect()
    }

    /// Writes the note on `org`'s ref `id`, replacing any before it; `None` takes it off. The
    /// ref, or `None` for an unknown id. When a page last showed it is left as it was.
    pub async fn set_note(
        &self,
        org: &str,
        id: &str,
        note: Option<&str>,
    ) -> worker::Result<Option<Ref>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("UPDATE refs SET note = ?3 WHERE org_id = ?1 AND id = ?2 RETURNING {REF}"),
                &[D1Type::Text(org), D1Type::Text(id), optional(note)],
            )?
            .first(None)
            .await?;
        row.map(Row::saved).transpose()
    }

    /// Forgets `org`'s ref `id`; false when there was none.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM refs WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
