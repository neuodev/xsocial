//! The copy of the database the backup sends (backup.rs), opened read-only: each table's rows in
//! its own order, a page at a time, as the API takes them (`xsocial_core::imports`: the
//! desktop's columns, in camelCase), each with its key, the id it is told by:
//!
//! | table          | told by                        | e.g.                       |
//! | -------------- | ------------------------------ | -------------------------- |
//! | most           | its id                         | `0d6b…`                    |
//! | activity-tags  | its activity's and tag's ids   | `0d6b…:9f1c…`              |
//! | transcripts    | its proposal's id              | `0d6b…`                    |
//!
//! Each table is read in the order of its key, from the one after a given key on, so sending
//! can resume after the last chunk the API recorded.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OpenFlags, Row, params};
use serde::Serialize;
use serde_json::Value;
use xsocial_core::imports::{
    Activity, ActivityTag, Blocked, Choice, Engagement, Lead, Note, ProfileView, Proposal, Ref,
    Research, Response, Run, Schedule, Scrape, Table, Tag, Transcript, Usage,
};

/// The backup copy, read-only. Behind a lock, so the async upload may hold it across awaits.
pub struct Copy {
    connection: Mutex<Connection>,
}

impl Copy {
    /// Opens the copy at `path`, read-only: nothing is ever written to it.
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    /// How many rows `table` has.
    pub fn count(&self, table: Table) -> rusqlite::Result<u64> {
        let (from, _) = source(table);
        let count: i64 =
            self.connection()
                .query_row(&format!("SELECT count(*) FROM {from}"), [], |row| {
                    row.get(0)
                })?;
        Ok(u64::try_from(count).unwrap_or(0))
    }

    /// Up to `limit` of `table`'s rows after the key `after` ("" for the first), in the order of
    /// their keys, each with its key.
    pub fn page(
        &self,
        table: Table,
        after: &str,
        limit: usize,
    ) -> rusqlite::Result<Vec<(String, Value)>> {
        let (from, key) = source(table);
        let connection = self.connection();
        let mut statement = connection.prepare(&format!(
            "SELECT {key} AS key, * FROM {from} WHERE {key} > ?1 ORDER BY {key} LIMIT ?2"
        ))?;
        let rows = statement.query_map(params![after, limit as i64], |row| {
            Ok((row.get("key")?, read(table, row)?))
        })?;
        rows.collect()
    }

    /// `table`'s rows of the keys `keys`, each with its key, in the order of their keys.
    pub fn rows(&self, table: Table, keys: &[String]) -> rusqlite::Result<Vec<(String, Value)>> {
        let (from, key) = source(table);
        let keys = serde_json::to_string(keys)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        let connection = self.connection();
        let mut statement = connection.prepare(&format!(
            "SELECT {key} AS key, * FROM {from}
             WHERE {key} IN (SELECT value FROM json_each(?1)) ORDER BY {key}"
        ))?;
        let rows = statement.query_map([keys], |row| Ok((row.get("key")?, read(table, row)?)))?;
        rows.collect()
    }

    /// Up to `limit` of `table`'s keys after `after` ("" for the first), in order.
    pub fn keys(&self, table: Table, after: &str, limit: usize) -> rusqlite::Result<Vec<String>> {
        let (from, key) = source(table);
        let connection = self.connection();
        let mut statement = connection.prepare(&format!(
            "SELECT {key} FROM {from} WHERE {key} > ?1 ORDER BY {key} LIMIT ?2"
        ))?;
        let keys = statement.query_map(params![after, limit as i64], |row| row.get(0))?;
        keys.collect()
    }

    fn connection(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Where `table`'s rows are in the database, and the key each is told by.
fn source(table: Table) -> (&'static str, &'static str) {
    match table {
        Table::Leads => ("leads", "id"),
        Table::Blocklist => ("blocklist", "id"),
        Table::Tags => ("tags", "id"),
        Table::Notes => ("notes", "id"),
        Table::Runs => ("runs", "id"),
        Table::Scrapes => ("scrapes", "id"),
        Table::Usage => ("usage", "id"),
        Table::Researches => ("researches", "id"),
        Table::Activities => ("activities", "id"),
        Table::ActivityTags => ("activity_tags", "activity_id || ':' || tag_id"),
        Table::Proposals => ("proposals", "id"),
        Table::Choices => ("choices", "id"),
        Table::Transcripts => ("transcripts", "proposal_id"),
        Table::Engagements => ("engagements", "id"),
        Table::Schedules => ("schedules", "id"),
        Table::Responses => ("responses", "id"),
        Table::ProfileViews => ("profile_views", "id"),
        Table::Refs => ("refs", "id"),
    }
}

/// One row of `table` as the API takes it.
fn read(table: Table, row: &Row) -> rusqlite::Result<Value> {
    match table {
        Table::Leads => value(Lead {
            id: row.get("id")?,
            linkedin_url: row.get("linkedin_url")?,
            name: row.get("name")?,
            picture_url: row.get("picture_url")?,
            headline: row.get("headline")?,
            location: row.get("location")?,
            looked_up_at: row.get("looked_up_at")?,
            created_at: row.get("created_at")?,
            removed_at: row.get("removed_at")?,
        }),
        Table::Blocklist => value(Blocked {
            id: row.get("id")?,
            linkedin_url: row.get("linkedin_url")?,
            created_at: row.get("created_at")?,
        }),
        Table::Tags => value(Tag {
            id: row.get("id")?,
            name: row.get("name")?,
            description: row.get("description")?,
            priority: row.get("priority")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        }),
        Table::Notes => value(Note {
            id: row.get("id")?,
            lead_id: row.get("lead_id")?,
            text: row.get("text")?,
            created_at: row.get("created_at")?,
        }),
        Table::Runs => value(Run {
            id: row.get("id")?,
            trigger: row.get("trigger")?,
            slot: row.get("slot")?,
            status: row.get("status")?,
            planned: row.get("planned")?,
            planned_tiers: json(row, "planned_tiers")?,
            started_at: row.get("started_at")?,
            finished_at: row.get("finished_at")?,
        }),
        Table::Scrapes => value(Scrape {
            id: row.get("id")?,
            run_id: row.get("run_id")?,
            lead_id: row.get("lead_id")?,
            source: row.get("source")?,
            status: row.get("status")?,
            apify_run_id: row.get("apify_run_id")?,
            found: row.get("found")?,
            added: row.get("added")?,
            error: row.get("error")?,
            cost_usd: row.get("cost_usd")?,
            tier: row.get("tier")?,
            started_at: row.get("started_at")?,
            finished_at: row.get("finished_at")?,
        }),
        Table::Usage => value(Usage {
            id: row.get("id")?,
            run_id: row.get("run_id")?,
            source: row.get("source")?,
            leads: row.get("leads")?,
            active: row.get("active")?,
            budget: row.get("budget")?,
            returned: row.get("returned")?,
            cost_usd: row.get("cost_usd")?,
            created_at: row.get("created_at")?,
        }),
        Table::Researches => value(Research {
            id: row.get("id")?,
            profile_url: row.get("profile_url")?,
            details: row.get::<_, i64>("details")? == 1,
            posts: row.get("posts")?,
            comments: row.get("comments")?,
            returned: row.get("returned")?,
            cost_usd: row.get("cost_usd")?,
            created_at: row.get("created_at")?,
        }),
        Table::Activities => value(Activity {
            id: row.get("id")?,
            lead_id: row.get("lead_id")?,
            scrape_id: row.get("scrape_id")?,
            kind: row.get("kind")?,
            external_id: row.get("external_id")?,
            url: row.get("url")?,
            text: row.get("text")?,
            occurred_at: row.get("occurred_at")?,
            target_url: row.get("target_url")?,
            target_text: row.get("target_text")?,
            target_author: row.get("target_author")?,
            target_author_picture: row.get("target_author_picture")?,
            target_author_url: row.get("target_author_url")?,
            raw: json(row, "raw")?.unwrap_or(Value::Null),
            share_id: row.get("share_id")?,
            thread_id: row.get("thread_id")?,
            counted_at: row.get("counted_at")?,
            reaction_count: row.get("reaction_count")?,
            comment_count: row.get("comment_count")?,
            share_count: row.get("share_count")?,
            like_count: row.get("like_count")?,
            celebrate_count: row.get("celebrate_count")?,
            support_count: row.get("support_count")?,
            love_count: row.get("love_count")?,
            insightful_count: row.get("insightful_count")?,
            funny_count: row.get("funny_count")?,
            summary: row.get("summary")?,
            importance: row.get("importance")?,
            settled_at: row.get("settled_at")?,
            snoozed_until: row.get("snoozed_until")?,
            created_at: row.get("created_at")?,
        }),
        Table::ActivityTags => value(ActivityTag {
            activity_id: row.get("activity_id")?,
            tag_id: row.get("tag_id")?,
        }),
        Table::Proposals => value(Proposal {
            id: row.get("id")?,
            activity_id: row.get("activity_id")?,
            kind: row.get("kind")?,
            status: row.get("status")?,
            error: row.get("error")?,
            suggested_reaction: row.get("suggested_reaction")?,
            suggested_action: row.get("suggested_action")?,
            suggestion_reason: row.get("suggestion_reason")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        }),
        Table::Choices => value(Choice {
            id: row.get("id")?,
            proposal_id: row.get("proposal_id")?,
            position: row.get("position")?,
            text: row.get("text")?,
            reason: row.get("reason")?,
            pick: row.get::<_, i64>("pick")? == 1,
        }),
        Table::Transcripts => value(Transcript {
            proposal_id: row.get("proposal_id")?,
            body: json(row, "body")?.unwrap_or(Value::Null),
            created_at: row.get("created_at")?,
        }),
        Table::Engagements => value(Engagement {
            id: row.get("id")?,
            activity_id: row.get("activity_id")?,
            part: row.get("part")?,
            reaction: row.get("reaction")?,
            text: row.get("text")?,
            linkedin_urn: row.get("linkedin_urn")?,
            source: row.get("source")?,
            made_at: row.get("made_at")?,
            undone_at: row.get("undone_at")?,
            created_at: row.get("created_at")?,
        }),
        Table::Schedules => value(Schedule {
            id: row.get("id")?,
            proposal_id: row.get("proposal_id")?,
            part: row.get("part")?,
            reaction: row.get("reaction")?,
            text: row.get("text")?,
            due_at: row.get("due_at")?,
            status: row.get("status")?,
            engagement_id: row.get("engagement_id")?,
            error: row.get("error")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        }),
        Table::Responses => value(Response {
            id: row.get("id")?,
            engagement_id: row.get("engagement_id")?,
            part: row.get("part")?,
            reaction: row.get("reaction")?,
            text: row.get("text")?,
            linkedin_urn: row.get("linkedin_urn")?,
            by_name: row.get("by_name")?,
            by_url: row.get("by_url")?,
            made_at: row.get("made_at")?,
            created_at: row.get("created_at")?,
        }),
        Table::ProfileViews => value(ProfileView {
            id: row.get("id")?,
            lead_id: row.get("lead_id")?,
            viewed_at: row.get("viewed_at")?,
            precision: row.get("precision")?,
            headline: row.get("headline")?,
            created_at: row.get("created_at")?,
        }),
        Table::Refs => value(Ref {
            id: row.get("id")?,
            urn: row.get("urn")?,
            url: row.get("url")?,
            author_name: row.get("author_name")?,
            author_url: row.get("author_url")?,
            author_picture_url: row.get("author_picture_url")?,
            author_headline: row.get("author_headline")?,
            context: row.get("context")?,
            text: row.get("text")?,
            media: json(row, "media")?.unwrap_or(Value::Array(Vec::new())),
            reactions: row.get("reactions")?,
            comments: row.get("comments")?,
            reposts: row.get("reposts")?,
            posted_at: row.get("posted_at")?,
            precision: row.get("precision")?,
            page_url: row.get("page_url")?,
            note: row.get("note")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        }),
    }
}

/// `row` as JSON.
fn value(row: impl Serialize) -> rusqlite::Result<Value> {
    serde_json::to_value(row)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

/// The JSON text in `column`, read; `None` when it is null, and `Value::Null` for text that is no
/// JSON (the table's CHECK keeps that from happening).
fn json(row: &Row, column: &str) -> rusqlite::Result<Option<Value>> {
    let text: Option<String> = row.get(column)?;
    Ok(text.map(|text| serde_json::from_str(&text).unwrap_or(Value::Null)))
}
