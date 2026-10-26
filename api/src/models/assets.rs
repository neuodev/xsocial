//! The org's library (`assets`, with their `asset_tags`): images, videos and files, each's bytes
//! in R2 (src/assets.rs), each saying what it is for (its purpose: the org's content, its design
//! system, or someone else's reference) and when it first shipped. See
//! migrations/0019_assets.sql; the shapes are packages/core's (`assets`), as on the desktop.

use serde::Deserialize;
use worker::D1Type;
pub use xsocial_core::assets::{Asset, AssetPage as Page, Kind, Purpose, Source, Use};
use xsocial_core::ideas::ContentTag;

use super::{Db, changes, json, ms, optional};

pub struct Assets<'a> {
    pub(super) db: &'a Db,
}

/// An asset to add, its bytes in R2 already.
pub struct NewAsset<'a> {
    pub id: &'a str,
    /// The member adding it.
    pub member: &'a str,
    /// Trimmed already.
    pub name: &'a str,
    pub mime: &'a str,
    pub bytes: i64,
    pub purpose: Purpose,
    pub source: Source,
    pub source_url: Option<&'a str>,
}

/// Which assets a page keeps: all that hold, each when given.
pub struct Filter<'a> {
    pub kind: Option<Kind>,
    pub purpose: Option<Purpose>,
    /// Shipped (gone out in a published post), or not.
    pub shipped: Option<bool>,
    /// With this content tag.
    pub tag: Option<&'a str>,
    /// Holding every one of these words (lower-cased) in its name, note or alt text.
    pub words: &'a [String],
}

/// What changes of an asset, checked: each part given, in place of what it had.
pub struct Change<'a> {
    pub name: Option<&'a str>,
    pub purpose: Option<Purpose>,
    /// `Some(true)` marks it shipped now, unless it shipped already; `Some(false)` takes it off.
    pub shipped: Option<bool>,
    /// `Some(None)` takes the note off.
    pub note: Option<Option<&'a str>>,
    /// `Some(None)` takes the alt text off.
    pub alt: Option<Option<&'a str>>,
    pub tags: Option<&'a [String]>,
}

/// An asset as D1 answers it, its tags as JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    kind: Kind,
    name: String,
    mime: String,
    bytes: i64,
    purpose: Purpose,
    shipped_at: Option<i64>,
    note: Option<String>,
    alt: Option<String>,
    source: Source,
    source_url: Option<String>,
    tags: String,
    in_use: Option<Use>,
    created_by: String,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    fn asset(self) -> worker::Result<Asset> {
        let tags: Vec<ContentTag> = serde_json::from_str(&self.tags).map_err(|error| {
            worker::Error::RustError(format!("asset {}'s tags: {error}", self.id))
        })?;
        Ok(Asset {
            id: self.id,
            kind: self.kind,
            name: self.name,
            mime: self.mime,
            bytes: self.bytes,
            purpose: self.purpose,
            shipped_at: self.shipped_at,
            note: self.note,
            alt: self.alt,
            source: self.source,
            source_url: self.source_url,
            tags,
            in_use: self.in_use,
            created_by: self.created_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

/// An asset's columns, as `a`, with what holds it in the library (core's `Use`: shipped, in a
/// post on Publora, a ref's file; the first that holds, null for none) and its tags by name as a
/// JSON array.
const ASSET: &str = "a.id, a.kind, a.name, a.mime, a.bytes, a.purpose, a.shipped_at AS shippedAt,
    a.note, a.alt, a.source, a.source_url AS sourceUrl, a.created_by AS createdBy,
    a.created_at AS createdAt, a.updated_at AS updatedAt,
    CASE
        WHEN a.shipped_at IS NOT NULL THEN 'shipped'
        WHEN EXISTS (SELECT 1 FROM publication_assets AS p
                     WHERE p.org_id = a.org_id AND p.asset_id = a.id) THEN 'post'
        WHEN EXISTS (SELECT 1 FROM refs AS r
                     WHERE r.org_id = a.org_id AND r.kind = 'file' AND r.asset_id = a.id)
            THEN 'ref'
    END AS inUse,
    (SELECT json_group_array(json_object('id', t.id, 'name', t.name, 'createdAt', t.created_at))
     FROM (SELECT t.id, t.name, t.created_at FROM asset_tags AS at
           JOIN content_tags AS t ON t.id = at.tag_id
           WHERE at.asset_id = a.id ORDER BY t.name COLLATE NOCASE, t.id) AS t) AS tags";

/// A yes or no that may be missing, as D1 takes it: 1, 0, or null.
fn flag(value: Option<bool>) -> D1Type<'static> {
    value.map_or(D1Type::Null, |value| D1Type::Integer(i32::from(value)))
}

impl Assets<'_> {
    /// Adds `asset` to `org`'s library at `now`; the asset.
    pub async fn add(&self, org: &str, asset: &NewAsset<'_>, now: i64) -> worker::Result<Asset> {
        self.db
            .statement(
                "INSERT INTO assets (id, org_id, created_by, kind, name, mime, bytes, purpose,
                                     source, source_url, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
                &[
                    D1Type::Text(asset.id),
                    D1Type::Text(org),
                    D1Type::Text(asset.member),
                    D1Type::Text(Kind::of(asset.mime).as_str()),
                    D1Type::Text(asset.name),
                    D1Type::Text(asset.mime),
                    ms(asset.bytes),
                    D1Type::Text(asset.purpose.as_str()),
                    D1Type::Text(asset.source.as_str()),
                    optional(asset.source_url),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        self.find(org, asset.id).await?.ok_or_else(|| {
            worker::Error::RustError(format!("asset {} was added but is not there", asset.id))
        })
    }

    /// Up to `limit` of `org`'s assets that `filter` keeps, the latest added first, from the
    /// asset `from` on (the previous page's `next`; the first page when `None`). A `from` that
    /// isn't one of the org's assets gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        filter: &Filter<'_>,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // ?1 the org, ?2 the cursor, ?3 how many to read, ?4 the kind, ?5 the tag, ?6 the
        // purpose, ?7 shipped or not, ?8… the words.
        let mut matching = String::from(
            "a.org_id = ?1 AND (?4 IS NULL OR a.kind = ?4)
             AND (?5 IS NULL OR EXISTS (SELECT 1 FROM asset_tags
                                        WHERE asset_id = a.id AND tag_id = ?5))
             AND (?6 IS NULL OR a.purpose = ?6)
             AND (?7 IS NULL OR (a.shipped_at IS NOT NULL) = ?7)",
        );
        for index in 0..filter.words.len() {
            matching.push_str(&format!(
                " AND instr(lower(a.name || ' ' || coalesce(a.note, '') || ' ' ||
                                  coalesce(a.alt, '')), ?{}) > 0",
                index + 8
            ));
        }
        let mut values = vec![
            D1Type::Text(org),
            optional(from),
            // One more than asked, to know whether a next page starts after it.
            D1Type::Integer((limit + 1) as i32),
            optional(filter.kind.map(Kind::as_str)),
            optional(filter.tag),
            optional(filter.purpose.map(Purpose::as_str)),
            flag(filter.shipped),
        ];
        values.extend(filter.words.iter().map(|word| D1Type::Text(word)));
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {ASSET} FROM assets AS a
                     WHERE {matching}
                       AND (?2 IS NULL OR (a.created_at, a.id) <= (
                             SELECT created_at, id FROM assets WHERE org_id = ?1 AND id = ?2))
                     ORDER BY a.created_at DESC, a.id DESC LIMIT ?3"
                ),
                &values,
            )?
            .all()
            .await?
            .results()?;
        let mut assets = rows
            .into_iter()
            .map(Row::asset)
            .collect::<worker::Result<Vec<_>>>()?;
        let next = (assets.len() > limit)
            .then(|| assets.pop().map(|asset| asset.id))
            .flatten();
        Ok(Page { assets, next })
    }

    /// `org`'s asset `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Asset>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {ASSET} FROM assets AS a WHERE a.org_id = ?1 AND a.id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::asset).transpose()
    }

    /// Changes what `change` gives of `org`'s asset `id` at `now` (checked by the caller: a
    /// reference never ships), in one batch; the asset, or `None` when there is no such asset.
    pub async fn update(
        &self,
        org: &str,
        id: &str,
        change: &Change<'_>,
        now: i64,
    ) -> worker::Result<Option<Asset>> {
        if self.find(org, id).await?.is_none() {
            return Ok(None);
        }
        let mut statements = vec![self.db.statement(
            // ?5 and ?8 say whether the alt text and the note change, as each may change to null.
            "UPDATE assets SET name = coalesce(?3, name),
                               purpose = coalesce(?4, purpose),
                               alt = CASE WHEN ?5 THEN ?6 ELSE alt END,
                               note = CASE WHEN ?7 THEN ?8 ELSE note END,
                               shipped_at = CASE ?9 WHEN 1 THEN coalesce(shipped_at, ?10)
                                                    WHEN 0 THEN NULL
                                                    ELSE shipped_at END,
                               updated_at = ?10
             WHERE org_id = ?1 AND id = ?2",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                optional(change.name),
                optional(change.purpose.map(Purpose::as_str)),
                D1Type::Boolean(change.alt.is_some()),
                optional(change.alt.flatten()),
                D1Type::Boolean(change.note.is_some()),
                optional(change.note.flatten()),
                flag(change.shipped),
                ms(now),
            ],
        )?];
        if let Some(tags) = change.tags {
            statements.push(self.db.statement(
                "DELETE FROM asset_tags WHERE org_id = ?1 AND asset_id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?);
            statements.push(self.db.statement(
                "INSERT INTO asset_tags (org_id, asset_id, tag_id)
                 SELECT ?1, ?2, value FROM json_each(?3)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(&json(tags)?),
                ],
            )?);
        }
        self.db.batch(statements).await?;
        self.find(org, id).await
    }

    /// Forgets `org`'s asset `id`, unless something holds it (core's `Use`: shipped, in a post on
    /// Publora, a ref's file), which deleting it would take it out of: checked in the delete
    /// itself, so nothing taking it up meanwhile is lost. False when nothing was deleted: there
    /// was none, or it is held ([`Self::find`] says which).
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM assets AS a WHERE a.org_id = ?1 AND a.id = ?2
                   AND a.shipped_at IS NULL
                   AND NOT EXISTS (SELECT 1 FROM publication_assets AS p
                                   WHERE p.org_id = a.org_id AND p.asset_id = a.id)
                   AND NOT EXISTS (SELECT 1 FROM refs AS r
                                   WHERE r.org_id = a.org_id AND r.kind = 'file'
                                     AND r.asset_id = a.id)",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
