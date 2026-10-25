//! What the org saves to learn from (`refs`, with their `ref_tags`), one [`Ref`] each, of four
//! kinds (docs/content.md, §4.2; migrations/0018_refs.sql, 0021_file_refs.sql):
//!
//! - a LinkedIn post, once per org by its URN: as the Chrome extension's panel showed it beside
//!   a page that lists posts, or as a lead's activity holds it; saved again, brought up to date;
//! - a link, once per org by its address, its page's text kept in R2 (src/refs.rs); saved again,
//!   brought up to date;
//! - a text, as often as it is saved;
//! - a file of the org's library (an image, a video, a PDF), once per file, with its title, an
//!   address and its source as the user says them; saved again, brought up to date.
//!
//! The shapes are packages/core's (`refs`), as on the desktop.

use serde::Deserialize;
use worker::D1Type;
use xsocial_core::ideas::ContentTag;
use xsocial_core::refs::{Author, Counts, Media, NewFile, NewLink, NewText, Post, Posted, RefFile};
pub use xsocial_core::refs::{Kind, Ref, RefPage as Page};

use super::{Db, changes, json, ms, optional};

pub struct Refs<'a> {
    pub(super) db: &'a Db,
}

/// A post to save as a ref: as a page showed it (the extension's), or as a lead's activity holds
/// it (src/refs.rs, `post_of`).
pub struct NewPost {
    pub urn: String,
    pub url: String,
    pub author: Author,
    pub context: Option<String>,
    pub text: Option<String>,
    pub media: Vec<Media>,
    pub counts: Counts,
    pub posted: Option<Posted>,
    /// The page the extension saved it from; `None` for an activity.
    pub page_url: Option<String>,
    /// The activity it was saved from; `None` for a page.
    pub activity_id: Option<String>,
    pub note: Option<String>,
}

impl From<Post> for NewPost {
    fn from(post: Post) -> Self {
        NewPost {
            urn: post.urn,
            url: post.url,
            author: post.author,
            context: post.context,
            text: post.text,
            media: post.media,
            counts: post.counts,
            posted: post.posted,
            page_url: Some(post.page_url),
            activity_id: None,
            note: None,
        }
    }
}

/// What to change of a file ref, each part checked by the caller: `None` keeps it, `Some(None)`
/// takes it off, `Some(Some(…))` writes it.
pub struct Change<'a> {
    pub title: Option<Option<&'a str>>,
    pub url: Option<Option<&'a str>>,
    pub source: Option<Option<&'a str>>,
}

/// Which refs a page keeps: all that hold, each when given.
pub struct Filter<'a> {
    pub kind: Option<Kind>,
    /// With this content tag.
    pub tag: Option<&'a str>,
    /// The LinkedIn post of this URN: the one ref it is saved as, if it is.
    pub urn: Option<&'a str>,
    /// Holding every one of these words (lower-cased) in its text, title, site, author, note,
    /// address or source.
    pub words: &'a [String],
}

/// A ref as D1 answers it: flat, its media, tags and file as JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    kind: Kind,
    urn: Option<String>,
    url: Option<String>,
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
    title: Option<String>,
    site: Option<String>,
    image_url: Option<String>,
    page_length: Option<i64>,
    page_url: Option<String>,
    activity_id: Option<String>,
    asset_id: Option<String>,
    file: Option<String>,
    source: Option<String>,
    note: Option<String>,
    tags: String,
    saved_by: String,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    fn saved(self) -> worker::Result<Ref> {
        let read = |what: &str, error: serde_json::Error| {
            worker::Error::RustError(format!("ref {}'s {what}: {error}", self.id))
        };
        let media: Vec<Media> =
            serde_json::from_str(&self.media).map_err(|error| read("media", error))?;
        let tags: Vec<ContentTag> =
            serde_json::from_str(&self.tags).map_err(|error| read("tags", error))?;
        // A file ref's file, as the library holds it; none for any other kind.
        let file: Option<RefFile> = self
            .file
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|error| read("file", error))?;
        Ok(Ref {
            id: self.id,
            kind: self.kind,
            urn: self.urn,
            url: self.url,
            asset_id: self.asset_id,
            file,
            source: self.source,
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
            title: self.title,
            site: self.site,
            image_url: self.image_url,
            page_length: self.page_length,
            page_url: self.page_url,
            activity_id: self.activity_id,
            note: self.note,
            tags,
            saved_by: self.saved_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

#[derive(Deserialize)]
struct Id {
    id: String,
}

/// A ref's columns, as `r`, with a file's file (its name, kind, type and size, from the library)
/// as a JSON object and its tags by name as a JSON array.
const REF: &str = "r.id, r.kind, r.urn, r.url, r.author_name AS authorName,
    r.author_url AS authorUrl, r.author_picture_url AS authorPictureUrl,
    r.author_headline AS authorHeadline, r.context, r.text, r.media, r.reactions, r.comments,
    r.reposts, r.posted_at AS postedAt, r.precision, r.title, r.site, r.image_url AS imageUrl,
    r.page_length AS pageLength, r.page_url AS pageUrl, r.activity_id AS activityId,
    r.asset_id AS assetId, r.source, r.note, r.saved_by AS savedBy, r.created_at AS createdAt,
    r.updated_at AS updatedAt,
    (SELECT json_object('name', a.name, 'kind', a.kind, 'mime', a.mime, 'bytes', a.bytes)
     FROM assets AS a WHERE a.org_id = r.org_id AND a.id = r.asset_id) AS file,
    (SELECT json_group_array(json_object('id', t.id, 'name', t.name, 'createdAt', t.created_at))
     FROM (SELECT t.id, t.name, t.created_at FROM ref_tags AS rt
           JOIN content_tags AS t ON t.id = rt.tag_id
           WHERE rt.ref_id = r.id ORDER BY t.name COLLATE NOCASE, t.id) AS t) AS tags";

/// What the words of a search are looked for in, lower-cased, as one text.
const SEARCHED: &str = "lower(coalesce(r.text, '') || ' ' || coalesce(r.title, '') || ' ' ||
    coalesce(r.site, '') || ' ' || coalesce(r.author_name, '') || ' ' || coalesce(r.note, '') ||
    ' ' || coalesce(r.url, '') || ' ' || coalesce(r.source, ''))";

impl Refs<'_> {
    /// Saves `post` in `org` as a ref, by `member` at `now`, or, saved already (by its URN),
    /// brings it up to date; the ref's id. What `post` shows replaces what was kept, but what it
    /// does not show (a field it leaves null, media it shows none of) keeps what was saved
    /// before, and the ref keeps who saved it first and when.
    ///
    /// | kept                          | saved now                      | after                          |
    /// | ----------------------------- | ------------------------------ | ------------------------------ |
    /// | nothing                       | 6 reactions, an image          | 6 reactions, the image         |
    /// | 6 reactions, an image         | 9 reactions, an image          | 9 reactions, the image         |
    /// | 6 reactions, an image         | no count, no media (not drawn) | 6 reactions, the image         |
    /// | from a page, a note           | from an activity, no note      | both, the note                 |
    pub async fn save_post(
        &self,
        org: &str,
        id: &str,
        member: &str,
        post: &NewPost,
        now: i64,
    ) -> worker::Result<String> {
        let media = json(&post.media)?;
        let posted_at = post.posted.map(|posted| posted.at);
        let precision = post.posted.map(|posted| posted.precision);
        let count = |count: Option<i64>| count.map_or(D1Type::Null, ms);
        let row: Option<Id> = self
            .db
            .statement(
                "INSERT INTO refs
                     (id, org_id, saved_by, kind, urn, url, author_name, author_url,
                      author_picture_url, author_headline, context, text, media, reactions,
                      comments, reposts, posted_at, precision, page_url, activity_id, note,
                      created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'linkedin-post', ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                         ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?21)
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
                     page_url = coalesce(excluded.page_url, page_url),
                     activity_id = coalesce(excluded.activity_id, activity_id),
                     note = coalesce(excluded.note, note),
                     updated_at = excluded.updated_at
                 RETURNING id",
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
                    optional(post.page_url.as_deref()),
                    optional(post.activity_id.as_deref()),
                    optional(post.note.as_deref()),
                    ms(now),
                ],
            )?
            .first(None)
            .await?;
        saved_id(row)
    }

    /// Saves `link` in `org` as a ref, by `member` at `now`, with `page_length` characters of its
    /// page kept (by the caller, in R2), or, saved already (by its address), brings it up to
    /// date as for a post; the ref's id.
    pub async fn save_link(
        &self,
        org: &str,
        id: &str,
        member: &str,
        link: &NewLink,
        page_length: Option<i64>,
        now: i64,
    ) -> worker::Result<String> {
        let row: Option<Id> = self
            .db
            .statement(
                "INSERT INTO refs
                     (id, org_id, saved_by, kind, url, title, site, image_url, text, page_length,
                      note, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'link', ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)
                 ON CONFLICT (org_id, url) WHERE kind = 'link' DO UPDATE SET
                     title = coalesce(excluded.title, title),
                     site = coalesce(excluded.site, site),
                     image_url = coalesce(excluded.image_url, image_url),
                     text = coalesce(excluded.text, text),
                     page_length = coalesce(excluded.page_length, page_length),
                     note = coalesce(excluded.note, note),
                     updated_at = excluded.updated_at
                 RETURNING id",
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(&link.url),
                    optional(link.title.as_deref()),
                    optional(link.site.as_deref()),
                    optional(link.image_url.as_deref()),
                    optional(link.description.as_deref()),
                    page_length.map_or(D1Type::Null, ms),
                    optional(link.note.as_deref()),
                    ms(now),
                ],
            )?
            .first(None)
            .await?;
        saved_id(row)
    }

    /// Saves `text` in `org` as a ref, by `member` at `now`; its id.
    pub async fn save_text(
        &self,
        org: &str,
        id: &str,
        member: &str,
        text: &NewText,
        now: i64,
    ) -> worker::Result<String> {
        self.db
            .statement(
                "INSERT INTO refs (id, org_id, saved_by, kind, text, url, note, created_at,
                                   updated_at)
                 VALUES (?1, ?2, ?3, 'text', ?4, ?5, ?6, ?7, ?7)",
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(&text.text),
                    optional(text.url.as_deref()),
                    optional(text.note.as_deref()),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(id.to_string())
    }

    /// Saves `file` (a file of the org's library, checked by the caller) in `org` as a ref, by
    /// `member` at `now`, or, saved already (by its asset), brings it up to date as for a link:
    /// what `file` says replaces what was kept, what it leaves out keeps it; the ref's id.
    pub async fn save_file(
        &self,
        org: &str,
        id: &str,
        member: &str,
        file: &NewFile,
        now: i64,
    ) -> worker::Result<String> {
        let row: Option<Id> = self
            .db
            .statement(
                "INSERT INTO refs
                     (id, org_id, saved_by, kind, asset_id, title, url, source, note, created_at,
                      updated_at)
                 VALUES (?1, ?2, ?3, 'file', ?4, ?5, ?6, ?7, ?8, ?9, ?9)
                 ON CONFLICT (org_id, asset_id) WHERE kind = 'file' DO UPDATE SET
                     title = coalesce(excluded.title, title),
                     url = coalesce(excluded.url, url),
                     source = coalesce(excluded.source, source),
                     note = coalesce(excluded.note, note),
                     updated_at = excluded.updated_at
                 RETURNING id",
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(&file.asset_id),
                    optional(file.title.as_deref()),
                    optional(file.url.as_deref()),
                    optional(file.source.as_deref()),
                    optional(file.note.as_deref()),
                    ms(now),
                ],
            )?
            .first(None)
            .await?;
        saved_id(row)
    }

    /// Changes what `change` gives of `org`'s file ref `id`, at `now`; the ref, or `None` for
    /// no such file ref (none of that id, or one of another kind).
    pub async fn change(
        &self,
        org: &str,
        id: &str,
        change: &Change<'_>,
        now: i64,
    ) -> worker::Result<Option<Ref>> {
        let (title_changed, title) = part(change.title);
        let (url_changed, url) = part(change.url);
        let (source_changed, source) = part(change.source);
        let result = self
            .db
            .statement(
                "UPDATE refs SET
                     title = CASE WHEN ?3 THEN ?4 ELSE title END,
                     url = CASE WHEN ?5 THEN ?6 ELSE url END,
                     source = CASE WHEN ?7 THEN ?8 ELSE source END,
                     updated_at = ?9
                 WHERE org_id = ?1 AND id = ?2 AND kind = 'file'",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    title_changed,
                    title,
                    url_changed,
                    url,
                    source_changed,
                    source,
                    ms(now),
                ],
            )?
            .run()
            .await?;
        if changes(&result)? == 0 {
            return Ok(None);
        }
        self.find(org, id).await
    }

    /// Puts the content tags `tags` (the org's, checked by the caller) on `org`'s refs `refs`,
    /// besides those they have.
    pub async fn add_tags(
        &self,
        org: &str,
        refs: &[String],
        tags: &[String],
    ) -> worker::Result<()> {
        if refs.is_empty() || tags.is_empty() {
            return Ok(());
        }
        self.db
            .statement(
                "INSERT INTO ref_tags (org_id, ref_id, tag_id)
                 SELECT ?1, saved.value, tag.value FROM json_each(?2) AS saved, json_each(?3) AS tag
                 WHERE true ON CONFLICT DO NOTHING",
                &[
                    D1Type::Text(org),
                    D1Type::Text(&json(refs)?),
                    D1Type::Text(&json(tags)?),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Gives `org`'s ref `id` the content tags `tags` (the org's, checked by the caller) in
    /// place of those it had, at `now`, in one batch; the ref, or `None` for an unknown id.
    pub async fn set_tags(
        &self,
        org: &str,
        id: &str,
        tags: &[String],
        now: i64,
    ) -> worker::Result<Option<Ref>> {
        if self.find(org, id).await?.is_none() {
            return Ok(None);
        }
        let statements = vec![
            self.db.statement(
                "DELETE FROM ref_tags WHERE org_id = ?1 AND ref_id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?,
            self.db.statement(
                "INSERT INTO ref_tags (org_id, ref_id, tag_id)
                 SELECT ?1, ?2, value FROM json_each(?3)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(&json(tags)?),
                ],
            )?,
            self.db.statement(
                "UPDATE refs SET updated_at = ?3 WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id), ms(now)],
            )?,
        ];
        self.db.batch(statements).await?;
        self.find(org, id).await
    }

    /// Up to `limit` of `org`'s refs that `filter` keeps, the latest saved first, from the ref
    /// `from` on (the previous page's `next`; the first page when `None`). A `from` that isn't
    /// one of the org's refs gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        filter: &Filter<'_>,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // ?1 the org, ?2 the cursor, ?3 how many to read, ?4 the kind, ?5 the tag, ?6 the URN, ?7…
        // the words.
        let mut matching = String::from(
            "r.org_id = ?1 AND (?4 IS NULL OR r.kind = ?4)
             AND (?5 IS NULL OR EXISTS (SELECT 1 FROM ref_tags
                                        WHERE ref_id = r.id AND tag_id = ?5))
             AND (?6 IS NULL OR r.urn = ?6)",
        );
        for index in 0..filter.words.len() {
            matching.push_str(&format!(" AND instr({SEARCHED}, ?{}) > 0", index + 7));
        }
        let mut values = vec![
            D1Type::Text(org),
            optional(from),
            // One more than asked, to know whether a next page starts after it.
            D1Type::Integer((limit + 1) as i32),
            optional(filter.kind.map(Kind::as_str)),
            optional(filter.tag),
            optional(filter.urn),
        ];
        values.extend(filter.words.iter().map(|word| D1Type::Text(word)));
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {REF} FROM refs AS r
                     WHERE {matching}
                       AND (?2 IS NULL OR (r.created_at, r.id) <= (
                             SELECT created_at, id FROM refs WHERE org_id = ?1 AND id = ?2))
                     ORDER BY r.created_at DESC, r.id DESC LIMIT ?3"
                ),
                &values,
            )?
            .all()
            .await?
            .results()?;
        let mut refs = rows
            .into_iter()
            .map(Row::saved)
            .collect::<worker::Result<Vec<_>>>()?;
        let next = (refs.len() > limit)
            .then(|| refs.pop().map(|saved| saved.id))
            .flatten();
        Ok(Page { refs, next })
    }

    /// `org`'s ref `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Ref>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {REF} FROM refs AS r WHERE r.org_id = ?1 AND r.id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::saved).transpose()
    }

    /// `org`'s refs `ids`, in no particular order; those it has none of left out.
    pub async fn found(&self, org: &str, ids: &[String]) -> worker::Result<Vec<Ref>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {REF} FROM refs AS r
                     WHERE r.org_id = ?1 AND r.id IN (SELECT value FROM json_each(?2))"
                ),
                &[D1Type::Text(org), D1Type::Text(&json(ids)?)],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::saved).collect()
    }

    /// `org`'s refs among the posts `urns`, in no particular order.
    pub async fn among(&self, org: &str, urns: &[String]) -> worker::Result<Vec<Ref>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {REF} FROM refs AS r
                     WHERE r.org_id = ?1 AND r.urn IN (SELECT value FROM json_each(?2))"
                ),
                &[D1Type::Text(org), D1Type::Text(&json(urns)?)],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::saved).collect()
    }

    /// Writes the note on `org`'s ref `id`, replacing any before it; `None` takes it off. The
    /// ref, or `None` for an unknown id. When it was last brought up to date is left as it was.
    pub async fn set_note(
        &self,
        org: &str,
        id: &str,
        note: Option<&str>,
    ) -> worker::Result<Option<Ref>> {
        let result = self
            .db
            .statement(
                "UPDATE refs SET note = ?3 WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id), optional(note)],
            )?
            .run()
            .await?;
        if changes(&result)? == 0 {
            return Ok(None);
        }
        self.find(org, id).await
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

/// A part of a [`Change`] as two values: whether it is changed, and what to (null to take it
/// off): `None` → (false, null); `Some(None)` → (true, null); `Some(Some("x"))` → (true, "x").
fn part(part: Option<Option<&str>>) -> (D1Type<'_>, D1Type<'_>) {
    (D1Type::Boolean(part.is_some()), optional(part.flatten()))
}

/// The id an upsert's `RETURNING id` answered: the new ref's, or the one saved before's.
fn saved_id(row: Option<Id>) -> worker::Result<String> {
    row.map(|row| row.id)
        .ok_or_else(|| worker::Error::RustError("saving a ref returned no row".into()))
}
