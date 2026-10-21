//! The tags the user defines in Settings, each a name and what it means, e.g. "Job post": "A
//! lead's company hiring, or a job they share". Claude reads every one with each proposal and
//! attaches those whose meaning fits the activity (src/engagement.rs), so the user can tell at a
//! glance what an activity is about, and filter by it.

use rusqlite::{OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::Serialize;

use crate::db::{Database, new_id, now};

/// The longest tag name, in characters: it shows as a small label on each activity, so a
/// sentence belongs in its description instead.
pub const MAX_NAME_CHARS: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: String,
    /// "Job post"; unique whatever its case.
    pub name: String,
    /// What it means, which Claude follows to decide whether an activity gets it.
    pub description: String,
    /// Its place among the tags the user ranked by interest, 0 the highest; `None` when not
    /// ranked. Runs check first the leads whose posts carry the highest-ranked tag
    /// (src/priority.rs).
    pub priority: Option<u32>,
    pub created_at: i64,
}

impl Tag {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            name: row.get("name")?,
            description: row.get("description")?,
            priority: row.get("priority")?,
            created_at: row.get("created_at")?,
        })
    }
}

/// Why a tag cannot have this name and description, or `None` when it can. Both are trimmed
/// first, as they are stored.
///
/// | name                 | description               | result                                 |
/// | -------------------- | ------------------------- | -------------------------------------- |
/// | `"Job post"`         | `"A job they share."`     | `None`                                 |
/// | `"  "`               | any                       | `"a tag needs a name"`                 |
/// | `"Job post"`         | `""`                      | `"a tag needs a description …"`        |
/// | 41 characters        | any                       | `"a tag's name is at most 40 characters"` |
pub fn check(name: &str, description: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some("a tag needs a name".to_string());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Some(format!(
            "a tag's name is at most {MAX_NAME_CHARS} characters; say more in its description"
        ));
    }
    if description.trim().is_empty() {
        return Some(
            "a tag needs a description: what an activity must be about to get it".to_string(),
        );
    }
    None
}

/// The ids of the tags these names name, in the order given, each name matched whatever its
/// case and the spaces around it, as a name is unique; or why not, naming every tag there is, so
/// whoever gave the names can pick again. A name given twice is harmless: [`Tags::attach`]
/// attaches a tag once.
///
/// | tags              | names                       | result                                          |
/// | ----------------- | --------------------------- | ----------------------------------------------- |
/// | Job post, Funding | `["funding", " Job post "]` | `Ok([funding's id, job post's id])`             |
/// | Job post, Funding | `[]`                        | `Ok([])`: no tags                               |
/// | Job post, Funding | `["Hiring", "Event"]`       | `Err("no tag named \"Hiring\", \"Event\"; the tags are \"Job post\", \"Funding\"")` |
/// | none              | `["Hiring"]`                | `Err("no tag named \"Hiring\"; the user has defined no tags")` |
pub fn resolve(tags: &[Tag], names: &[String]) -> Result<Vec<String>, String> {
    let find = |name: &String| {
        let wanted = name.trim().to_lowercase();
        tags.iter().find(|tag| tag.name.to_lowercase() == wanted)
    };
    let unknown: Vec<String> = names
        .iter()
        .filter(|name| find(name).is_none())
        .map(|name| format!("\"{}\"", name.trim()))
        .collect();
    if unknown.is_empty() {
        return Ok(names
            .iter()
            .filter_map(find)
            .map(|tag| tag.id.clone())
            .collect());
    }
    let known = if tags.is_empty() {
        "the user has defined no tags".to_string()
    } else {
        let names: Vec<String> = tags.iter().map(|tag| format!("\"{}\"", tag.name)).collect();
        format!("the tags are {}", names.join(", "))
    };
    Err(format!("no tag named {}; {known}", unknown.join(", ")))
}

pub struct Tags<'a> {
    db: &'a Database,
}

impl<'a> Tags<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Every tag, in the order the user added them: the order Claude reads them in and each
    /// activity shows them in.
    pub fn list(&self) -> rusqlite::Result<Vec<Tag>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare("SELECT * FROM tags ORDER BY created_at, rowid")?;
        let rows = statement.query_map([], Tag::from_row)?;
        rows.collect()
    }

    /// Adds a tag, its name and description trimmed; check them first with [`check`]. `None`
    /// when another tag has this name, whatever its case ("job post" beside "Job post").
    pub fn add(&self, name: &str, description: &str) -> rusqlite::Result<Option<Tag>> {
        let time = now();
        self.db
            .connection()
            .query_row(
                "INSERT INTO tags (id, name, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT (name) DO NOTHING
                 RETURNING *",
                params![new_id(), name.trim(), description.trim(), time],
                Tag::from_row,
            )
            .optional()
    }

    /// Renames a tag or rewrites its description, both trimmed; check them first with
    /// [`check`]. It stays on the activities that have it. `None` for an unknown id, or when
    /// another tag has this name.
    pub fn update(&self, id: &str, name: &str, description: &str) -> rusqlite::Result<Option<Tag>> {
        self.db
            .connection()
            .query_row(
                "UPDATE OR IGNORE tags SET name = ?2, description = ?3, updated_at = ?4
                 WHERE id = ?1
                 RETURNING *",
                params![id, name.trim(), description.trim(), now()],
                Tag::from_row,
            )
            .optional()
    }

    /// Ranks the tags by the user's interest: the first of `ids` highest (priority 0), the next
    /// 1, and so on; every tag not in it is unranked. All or nothing: false, changing nothing,
    /// when an id is unknown or given twice. An empty list unranks every tag.
    ///
    /// For tags Funding, Hiring and Event, `["hiring", "funding"]` gives Hiring 0, Funding 1 and
    /// Event none.
    pub fn prioritize(&self, ids: &[String]) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        // Every place freed first, so moving a tag into a place another held breaks no
        // uniqueness on the way.
        transaction.execute("UPDATE tags SET priority = NULL", [])?;
        {
            let mut rank = transaction
                .prepare("UPDATE tags SET priority = ?2 WHERE id = ?1 AND priority IS NULL")?;
            // Places counted as u32, which SQLite stores, rather than `enumerate`'s usize.
            for (place, id) in (0_u32..).zip(ids) {
                // A second mention finds its tag already ranked, and changes no row.
                if rank.execute(params![id, place])? == 0 {
                    return Ok(false);
                }
            }
        }
        transaction.commit()?;
        Ok(true)
    }

    /// The ids of the tags the user ranked ([`Tags::prioritize`]), the highest first: what
    /// orders the leads with ranked tags on their posts (src/priority.rs). Unranked tags are left
    /// out.
    ///
    /// For Funding ranked 1, Hiring 0 and Event unranked: `["hiring", "funding"]`.
    pub fn ranked(&self) -> rusqlite::Result<Vec<String>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT id FROM tags WHERE priority IS NOT NULL ORDER BY priority")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect()
    }

    /// Removes a tag, and takes it off every activity that has it. False for an unknown id.
    pub fn remove(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self
            .db
            .connection()
            .execute("DELETE FROM tags WHERE id = ?1", [id])?;
        Ok(changed == 1)
    }

    /// Sets the tags an activity has to exactly these, as Claude attached them with its
    /// proposal (src/ranking.rs), replacing any it had. An id no tag has any more (removed while
    /// Claude was writing) is skipped rather than failing the rest.
    pub fn attach(&self, activity_id: &str, tag_ids: &[String]) -> rusqlite::Result<()> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM activity_tags WHERE activity_id = ?1",
            [activity_id],
        )?;
        {
            let mut insert = transaction.prepare(
                "INSERT OR IGNORE INTO activity_tags (activity_id, tag_id)
                 SELECT ?1, id FROM tags WHERE id = ?2",
            )?;
            for tag_id in tag_ids {
                insert.execute(params![activity_id, tag_id])?;
            }
        }
        transaction.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::proposals::fixtures::with_post;

    fn names(tags: &[Tag]) -> Vec<&str> {
        tags.iter().map(|tag| tag.name.as_str()).collect()
    }

    fn tags_of(db: &Database, activity_id: &str) -> Vec<String> {
        db.activities().get(activity_id).unwrap().unwrap().tags
    }

    #[test]
    fn attaches_tags_to_an_activity_replacing_what_it_had() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let job = db.tags().add("Job post", "A job.").unwrap().unwrap();
        let funding = db.tags().add("Funding", "A round.").unwrap().unwrap();
        assert!(tags_of(&db, &post).is_empty());

        // Listed in the order the tags were added, not attached.
        db.tags()
            .attach(&post, &[funding.id.clone(), job.id.clone()])
            .unwrap();
        assert_eq!(tags_of(&db, &post), ["Job post", "Funding"]);

        db.tags()
            .attach(&post, std::slice::from_ref(&funding.id))
            .unwrap();
        assert_eq!(tags_of(&db, &post), ["Funding"]);

        db.tags().attach(&post, &[]).unwrap();
        assert!(tags_of(&db, &post).is_empty());
    }

    #[test]
    fn skips_a_tag_removed_while_claude_was_writing() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let job = db.tags().add("Job post", "A job.").unwrap().unwrap();

        db.tags()
            .attach(&post, &["gone".to_string(), job.id.clone(), job.id.clone()])
            .unwrap();

        assert_eq!(tags_of(&db, &post), ["Job post"]);
    }

    #[test]
    fn renaming_or_removing_a_tag_shows_on_its_activities() {
        let db = Database::open_in_memory().unwrap();
        let post = with_post(&db);
        let job = db.tags().add("Job post", "A job.").unwrap().unwrap();
        db.tags()
            .attach(&post, std::slice::from_ref(&job.id))
            .unwrap();

        db.tags().update(&job.id, "Hiring", "A job.").unwrap();
        assert_eq!(tags_of(&db, &post), ["Hiring"]);

        db.tags().remove(&job.id).unwrap();
        assert!(tags_of(&db, &post).is_empty());
    }

    #[test]
    fn checks_a_name_and_a_description() {
        assert_eq!(check("Job post", "A job they share."), None);
        assert_eq!(
            check("  ", "A job they share."),
            Some("a tag needs a name".to_string())
        );
        assert!(check("Job post", "  ").is_some());
        assert!(check(&"x".repeat(MAX_NAME_CHARS), "Fine.").is_none());
        assert!(check(&"x".repeat(MAX_NAME_CHARS + 1), "Fine.").is_some());
        // Characters, not bytes: 40 Arabic letters are 80 bytes, and fit.
        assert!(check(&"ع".repeat(MAX_NAME_CHARS), "Fine.").is_none());
    }

    #[test]
    fn resolves_names_to_ids_whatever_their_case() {
        let db = Database::open_in_memory().unwrap();
        let job = db.tags().add("Job post", "A job.").unwrap().unwrap();
        let funding = db.tags().add("Funding", "A round.").unwrap().unwrap();
        let tags = db.tags().list().unwrap();
        let given = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };

        assert_eq!(
            resolve(&tags, &given(&["funding", " Job post "])),
            Ok(vec![funding.id, job.id])
        );
        assert_eq!(resolve(&tags, &[]), Ok(vec![]));
        assert_eq!(
            resolve(&tags, &given(&["Hiring", "Event", "funding"])),
            Err(
                r#"no tag named "Hiring", "Event"; the tags are "Job post", "Funding""#.to_string()
            )
        );
        assert_eq!(
            resolve(&[], &given(&["Hiring"])),
            Err(r#"no tag named "Hiring"; the user has defined no tags"#.to_string())
        );
    }

    #[test]
    fn lists_tags_in_the_order_they_were_added_trimmed() {
        let db = Database::open_in_memory().unwrap();
        db.tags().add("  Job post ", " A job they share. ").unwrap();
        db.tags().add("Funding", "A round raised.").unwrap();

        let tags = db.tags().list().unwrap();

        assert_eq!(names(&tags), ["Job post", "Funding"]);
        assert_eq!(tags[0].description, "A job they share.");
    }

    #[test]
    fn refuses_a_name_taken_whatever_its_case() {
        let db = Database::open_in_memory().unwrap();
        let job = db.tags().add("Job post", "A job.").unwrap().unwrap();
        let funding = db.tags().add("Funding", "A round.").unwrap().unwrap();

        assert_eq!(db.tags().add("job POST", "Another.").unwrap(), None);
        assert_eq!(
            db.tags()
                .update(&funding.id, "JOB post", "A round.")
                .unwrap(),
            None
        );
        // Its own name, in another case, is not taken by another tag.
        let renamed = db.tags().update(&job.id, "Job Post", "A job.").unwrap();
        assert_eq!(renamed.map(|tag| tag.name).as_deref(), Some("Job Post"));
        assert_eq!(names(&db.tags().list().unwrap()), ["Job Post", "Funding"]);
    }

    #[test]
    fn removes_a_tag() {
        let db = Database::open_in_memory().unwrap();
        let job = db.tags().add("Job post", "A job.").unwrap().unwrap();

        assert!(db.tags().remove(&job.id).unwrap());
        assert!(!db.tags().remove(&job.id).unwrap());
        assert!(db.tags().list().unwrap().is_empty());
    }

    #[test]
    fn ranks_the_tags_all_at_once() {
        let db = Database::open_in_memory().unwrap();
        let funding = db.tags().add("Funding", "A round.").unwrap().unwrap();
        let hiring = db.tags().add("Hiring", "A job.").unwrap().unwrap();
        db.tags().add("Event", "A meetup.").unwrap().unwrap();
        // Each tag with its place, in the order they were added.
        let ranked = || -> Vec<(String, Option<u32>)> {
            db.tags()
                .list()
                .unwrap()
                .into_iter()
                .map(|tag| (tag.name, tag.priority))
                .collect()
        };
        let places = |funding, hiring, event| {
            vec![
                ("Funding".to_string(), funding),
                ("Hiring".to_string(), hiring),
                ("Event".to_string(), event),
            ]
        };
        assert_eq!(ranked(), places(None, None, None));

        assert!(
            db.tags()
                .prioritize(&[hiring.id.clone(), funding.id.clone()])
                .unwrap()
        );
        assert_eq!(ranked(), places(Some(1), Some(0), None));
        // Their ids, the highest first, Event left out.
        assert_eq!(
            db.tags().ranked().unwrap(),
            [hiring.id.clone(), funding.id.clone()]
        );

        // Swapping two places frees them first, so the unique index holds on the way.
        assert!(
            db.tags()
                .prioritize(&[funding.id.clone(), hiring.id.clone()])
                .unwrap()
        );
        assert_eq!(ranked(), places(Some(0), Some(1), None));

        // An unknown id, or one given twice, changes nothing.
        assert!(
            !db.tags()
                .prioritize(&[hiring.id.clone(), "nope".to_string()])
                .unwrap()
        );
        assert!(
            !db.tags()
                .prioritize(&[hiring.id.clone(), hiring.id.clone()])
                .unwrap()
        );
        assert_eq!(ranked(), places(Some(0), Some(1), None));

        assert!(db.tags().prioritize(&[]).unwrap());
        assert_eq!(ranked(), places(None, None, None));
    }
}
