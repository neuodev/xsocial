//! The org's ideas (`ideas`, with their `idea_tags` and `idea_refs`): what its members mean to
//! write about, each in a group of the Ideas board (groups.rs), top to bottom by position.
//!
//! An idea added goes on top of its group, at one less than the top's position (positions may
//! be negative). Moving one renumbers its group 0, 1, 2… in the new order ([`placed`]).

use serde::{Deserialize, Serialize};
use worker::D1Type;

use super::tags::ContentTag;
use crate::models::{Db, changes, json, ms, optional};

pub struct Ideas<'a> {
    pub(in crate::models) db: &'a Db,
}

/// An idea, with its tags (by name) and the refs that go with it (by id). In JSON:
///
/// ```json
/// { "id": "…", "groupId": "…", "position": 0, "body": "Why we hire slowly\n\n- …",
///   "createdBy": "<user>", "tags": [{ "id": "…", "name": "Hiring", "createdAt": 1792000000000 }],
///   "refIds": ["…"], "createdAt": 1792000000000, "updatedAt": 1792000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Idea {
    pub id: String,
    pub group_id: String,
    pub position: i64,
    /// Markdown, trimmed, 1 to 20,000 characters.
    pub body: String,
    /// The member who wrote it.
    pub created_by: String,
    pub tags: Vec<ContentTag>,
    pub ref_ids: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A page of ideas, and the id of the next page's first; `None` after the last.
#[derive(Debug, Serialize)]
pub struct Page {
    pub ideas: Vec<Idea>,
    pub next: Option<String>,
}

/// Which ideas a page keeps: all that hold, each when given.
pub struct Filter<'a> {
    /// In this group.
    pub group: Option<&'a str>,
    /// With this tag.
    pub tag: Option<&'a str>,
    /// Holding every one of these words (lower-cased) in its body.
    pub words: &'a [String],
}

/// An idea to add.
pub struct NewIdea<'a> {
    pub id: &'a str,
    /// The member writing it.
    pub member: &'a str,
    pub group: &'a str,
    /// Trimmed already.
    pub body: &'a str,
    /// The org's tags and refs, each once (the caller checks).
    pub tags: &'a [String],
    pub refs: &'a [String],
}

/// What changes of an idea: each part given, in place of what it had.
pub struct Change<'a> {
    pub body: Option<&'a str>,
    pub tags: Option<&'a [String]>,
    pub refs: Option<&'a [String]>,
}

/// An idea as D1 answers it, its tags and refs as JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    group_id: String,
    position: i64,
    body: String,
    created_by: String,
    tags: String,
    ref_ids: String,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    fn idea(self) -> worker::Result<Idea> {
        let read = |what: &str, error: serde_json::Error| {
            worker::Error::RustError(format!("idea {}'s {what}: {error}", self.id))
        };
        let tags = serde_json::from_str(&self.tags).map_err(|error| read("tags", error))?;
        let ref_ids = serde_json::from_str(&self.ref_ids).map_err(|error| read("refs", error))?;
        Ok(Idea {
            tags,
            ref_ids,
            id: self.id,
            group_id: self.group_id,
            position: self.position,
            body: self.body,
            created_by: self.created_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

#[derive(Deserialize)]
struct Id {
    id: String,
}

/// An idea's columns, as `i`, with its tags by name and its refs by id, each as a JSON array.
const IDEA: &str = "i.id, i.group_id AS groupId, i.position, i.body, i.created_by AS createdBy,
    i.created_at AS createdAt, i.updated_at AS updatedAt,
    (SELECT json_group_array(json_object('id', t.id, 'name', t.name, 'createdAt', t.created_at))
     FROM (SELECT t.id, t.name, t.created_at FROM idea_tags AS it
           JOIN content_tags AS t ON t.id = it.tag_id
           WHERE it.idea_id = i.id ORDER BY t.name COLLATE NOCASE, t.id) AS t) AS tags,
    (SELECT json_group_array(ref_id)
     FROM (SELECT ref_id FROM idea_refs WHERE idea_id = i.id ORDER BY ref_id)) AS refIds";

/// The ideas with their group, as `i` and `g`, in the board's order: by group left to right,
/// then top to bottom.
const BOARD: &str = "ideas AS i JOIN idea_groups AS g ON g.org_id = i.org_id AND g.id = i.group_id";

impl Ideas<'_> {
    /// Up to `limit` of `org`'s ideas that `filter` keeps, in the board's order (by group left to
    /// right, then top to bottom), from the idea `from` on (the previous page's `next`; the
    /// first page when `None`). A `from` that isn't one of the org's ideas gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        filter: &Filter<'_>,
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // ?1 the org, ?2 the cursor, ?3 how many to read, ?4 the group, ?5 the tag, ?6… the words.
        let mut matching = String::from(
            "i.org_id = ?1 AND (?4 IS NULL OR i.group_id = ?4)
             AND (?5 IS NULL OR EXISTS (SELECT 1 FROM idea_tags
                                        WHERE idea_id = i.id AND tag_id = ?5))",
        );
        for index in 0..filter.words.len() {
            matching.push_str(&format!(" AND instr(lower(i.body), ?{}) > 0", index + 6));
        }
        let mut values = vec![
            D1Type::Text(org),
            optional(from),
            // One more than asked, to know whether a next page starts after it.
            D1Type::Integer((limit + 1) as i32),
            optional(filter.group),
            optional(filter.tag),
        ];
        values.extend(filter.words.iter().map(|word| D1Type::Text(word)));
        let after = "?2 IS NULL OR (g.position, i.position, i.id) >= (
                         SELECT fg.position, f.position, f.id FROM ideas AS f
                         JOIN idea_groups AS fg ON fg.org_id = f.org_id AND fg.id = f.group_id
                         WHERE f.org_id = ?1 AND f.id = ?2)";
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {IDEA} FROM {BOARD} WHERE {matching} AND ({after})
                     ORDER BY g.position, i.position, i.id LIMIT ?3"
                ),
                &values,
            )?
            .all()
            .await?
            .results()?;
        let mut ideas = rows
            .into_iter()
            .map(Row::idea)
            .collect::<worker::Result<Vec<_>>>()?;
        let next = (ideas.len() > limit)
            .then(|| ideas.pop().map(|idea| idea.id))
            .flatten();
        Ok(Page { ideas, next })
    }

    /// `org`'s idea `id`, if it has one.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Idea>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {IDEA} FROM ideas AS i WHERE i.org_id = ?1 AND i.id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::idea).transpose()
    }

    /// Adds `idea` to `org` at `now`, on top of its group, with its tags and refs, in one batch;
    /// the idea.
    pub async fn add(&self, org: &str, idea: &NewIdea<'_>, now: i64) -> worker::Result<Idea> {
        let added = self.db.statement(
            "INSERT INTO ideas (id, org_id, group_id, position, created_by, body, created_at,
                                updated_at)
             VALUES (?1, ?2, ?3,
                     (SELECT coalesce(min(position), 1) - 1 FROM ideas
                      WHERE org_id = ?2 AND group_id = ?3),
                     ?4, ?5, ?6, ?6)",
            &[
                D1Type::Text(idea.id),
                D1Type::Text(org),
                D1Type::Text(idea.group),
                D1Type::Text(idea.member),
                D1Type::Text(idea.body),
                ms(now),
            ],
        )?;
        let mut statements = vec![added];
        statements.push(self.tag(org, idea.id, idea.tags)?);
        statements.push(self.link(org, idea.id, idea.refs)?);
        self.db.batch(statements).await?;
        self.find(org, idea.id).await?.ok_or_else(|| {
            worker::Error::RustError(format!("idea {} was added but is not there", idea.id))
        })
    }

    /// Changes what `change` gives of `org`'s idea `id` at `now`, in one batch; the idea, or
    /// `None` when there is no such idea.
    pub async fn update(
        &self,
        org: &str,
        id: &str,
        change: &Change<'_>,
        now: i64,
    ) -> worker::Result<Option<Idea>> {
        if self.find(org, id).await?.is_none() {
            return Ok(None);
        }
        let mut statements = vec![self.db.statement(
            "UPDATE ideas SET body = coalesce(?3, body), updated_at = ?4
             WHERE org_id = ?1 AND id = ?2",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                optional(change.body),
                ms(now),
            ],
        )?];
        if let Some(tags) = change.tags {
            statements.push(self.db.statement(
                "DELETE FROM idea_tags WHERE org_id = ?1 AND idea_id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?);
            statements.push(self.tag(org, id, tags)?);
        }
        if let Some(refs) = change.refs {
            statements.push(self.db.statement(
                "DELETE FROM idea_refs WHERE org_id = ?1 AND idea_id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?);
            statements.push(self.link(org, id, refs)?);
        }
        self.db.batch(statements).await?;
        self.find(org, id).await
    }

    /// Moves `org`'s idea `id` into `group` (the org's: the caller checks) at `index` from its
    /// top, at `now`, renumbering the group in its new order ([`placed`]); the idea, or `None`
    /// when there is no such idea.
    pub async fn place(
        &self,
        org: &str,
        id: &str,
        group: &str,
        index: usize,
        now: i64,
    ) -> worker::Result<Option<Idea>> {
        if self.find(org, id).await?.is_none() {
            return Ok(None);
        }
        let ids: Vec<String> = self
            .db
            .statement(
                "SELECT id FROM ideas WHERE org_id = ?1 AND group_id = ?2 ORDER BY position, id",
                &[D1Type::Text(org), D1Type::Text(group)],
            )?
            .all()
            .await?
            .results::<Id>()?
            .into_iter()
            .map(|idea| idea.id)
            .collect();
        let order = placed(&ids, id, index);
        self.db
            .statement(
                "UPDATE ideas
                 SET group_id = ?3,
                     position = (SELECT key FROM json_each(?4) WHERE value = ideas.id),
                     updated_at = CASE WHEN id = ?2 THEN ?5 ELSE updated_at END
                 WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?4))",
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(group),
                    D1Type::Text(&json(&order)?),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        self.find(org, id).await
    }

    /// Removes `org`'s idea `id`, with its tags and links; whether there was one.
    pub async fn remove(&self, org: &str, id: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM ideas WHERE org_id = ?1 AND id = ?2",
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }

    /// Those of `ids` that are none of `org`'s refs, in the order given; none when all are.
    pub async fn missing_refs(&self, org: &str, ids: &[String]) -> worker::Result<Vec<String>> {
        let known: Vec<Id> = self
            .db
            .statement(
                "SELECT id FROM refs WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?2))",
                &[D1Type::Text(org), D1Type::Text(&json(ids)?)],
            )?
            .all()
            .await?
            .results()?;
        Ok(ids
            .iter()
            .filter(|id| !known.iter().any(|known| known.id == **id))
            .cloned()
            .collect())
    }

    /// Gives `org`'s idea `idea` the tags `tags`; for the caller's batch.
    fn tag(
        &self,
        org: &str,
        idea: &str,
        tags: &[String],
    ) -> worker::Result<worker::D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO idea_tags (org_id, idea_id, tag_id)
             SELECT ?1, ?2, value FROM json_each(?3)",
            &[
                D1Type::Text(org),
                D1Type::Text(idea),
                D1Type::Text(&json(tags)?),
            ],
        )
    }

    /// Links `org`'s idea `idea` to the refs `refs`; for the caller's batch.
    fn link(
        &self,
        org: &str,
        idea: &str,
        refs: &[String],
    ) -> worker::Result<worker::D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO idea_refs (org_id, idea_id, ref_id)
             SELECT ?1, ?2, value FROM json_each(?3)",
            &[
                D1Type::Text(org),
                D1Type::Text(idea),
                D1Type::Text(&json(refs)?),
            ],
        )
    }
}

/// A group's ideas `ids`, top to bottom, with `id` placed at `index` from the top: taken out of
/// where it was, if it was in the group, then put back at `index`, or at the bottom past the
/// end.
///
/// | ids     | id | index | placed    |
/// | ------- | -- | ----- | --------- |
/// | a b c   | d  | 0     | d a b c   |
/// | a b c   | d  | 1     | a d b c   |
/// | a b c   | d  | 9     | a b c d   |
/// | a b c   | a  | 2     | b c a     |
/// | a b c   | c  | 0     | c a b     |
/// | (none)  | d  | 3     | d         |
pub fn placed(ids: &[String], id: &str, index: usize) -> Vec<String> {
    let mut order: Vec<String> = ids.iter().filter(|other| *other != id).cloned().collect();
    order.insert(index.min(order.len()), id.to_string());
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &str) -> Vec<String> {
        names.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn places_an_idea_from_another_group_or_its_own() {
        assert_eq!(placed(&ids("a b c"), "d", 0), ids("d a b c"));
        assert_eq!(placed(&ids("a b c"), "d", 1), ids("a d b c"));
        assert_eq!(placed(&ids("a b c"), "d", 9), ids("a b c d"));
        assert_eq!(placed(&ids("a b c"), "a", 2), ids("b c a"));
        assert_eq!(placed(&ids("a b c"), "c", 0), ids("c a b"));
        assert_eq!(placed(&[], "d", 3), ids("d"));
    }
}
