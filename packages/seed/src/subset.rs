//! Which rows of which tables the seed keeps of an org: enough of everything for the app to look
//! used (a review to go through, a feed, a queue, runs, chats, ideas, tasks, a strategy), small
//! enough to commit, and whole: every row a kept row refers to is kept too, so the local API takes
//! them all.
//!
//! It starts from the latest activities, and keeps what they need and what goes with them:
//!
//! | kept                                   | which                                                  |
//! | -------------------------------------- | ------------------------------------------------------ |
//! | activities                             | the latest [`ACTIVITIES`], the latest [`ENGAGED`] engaged with, the latest [`SCHEDULED`] scheduled |
//! | their proposals, choices, tags, engagements, responses, schedules | all of theirs              |
//! | scrapes                                | the activities', and the kept runs' of the kept leads  |
//! | runs                                   | the activities' scrapes', and the latest [`RUNS`]      |
//! | leads                                  | the activities', those with a note or a view, and the latest [`LEADS`] |
//! | chats, and their messages              | the latest [`CHATS`]                                   |
//! | the org, its members and their users, settings, tags, blocklist, notes, views, researches, usage, strategies, ideas, refs, channel owners | all |
//! | issues, their labels, comments and ideas, projects | all                                  |
//! | GitHub repositories, and their layers  | all                                                    |
//!
//! What it never keeps: the org's secrets, sessions, invitations, throttles, imports, webhooks,
//! and what is kept in R2 rather than rows (skills, assets, knowledge files, message files).
//!
//! [`tables`] lists them in the order they are loaded: each after those it refers to.

use crate::error::Error;
use crate::sql::is_id;

/// How many of the org's latest activities are kept: about a run's worth.
pub const ACTIVITIES: u32 = 150;

/// How many of the latest activities engaged with are kept beside them, for what was engaged
/// with and its responses: the latest activities are mostly still to review.
pub const ENGAGED: u32 = 40;

/// How many of the latest activities with a schedule are kept beside them, for a queue and what
/// it published.
pub const SCHEDULED: u32 = 30;

/// How many of the org's latest leads are kept beside the activities': a list to scroll.
pub const LEADS: u32 = 200;

/// How many of the org's latest runs are kept beside the activities'.
pub const RUNS: u32 = 8;

/// How many of the latest chats are kept.
pub const CHATS: u32 = 6;

/// What stands for the org's id in [`Table::keeps`], quoted when a query is made.
const ORG: &str = ":org";

/// A table the seed keeps, and which of its rows: an SQL condition on it, `:org` standing for the
/// org's id: `leads`, `org_id = :org AND id IN (…)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub name: &'static str,
    pub keeps: String,
}

/// The tables kept, in the order they are loaded, each after those it refers to (users before
/// members, leads before activities, activities before proposals).
pub fn tables() -> Vec<Table> {
    let org = |name| table(name, "org_id = :org".to_string());
    let of_org = |name, condition: String| table(name, format!("org_id = :org AND {condition}"));
    vec![
        table(
            "users",
            "id IN (SELECT user_id FROM members WHERE org_id = :org)".to_string(),
        ),
        table("orgs", "id = :org".to_string()),
        org("members"),
        org("org_settings"),
        org("member_settings"),
        org("tags"),
        org("blacklist"),
        of_org("leads", format!("id IN ({})", leads())),
        org("notes"),
        org("profile_views"),
        org("researches"),
        of_org("runs", format!("id IN ({})", runs())),
        of_org("usage", format!("run_id IN ({})", runs())),
        of_org(
            "scrapes",
            format!(
                "(id IN ({}) OR (run_id IN ({}) AND lead_id IN ({})))",
                activity_scrapes(),
                runs(),
                leads()
            ),
        ),
        of_org("activities", format!("id IN ({})", activities())),
        of_org(
            "activity_tags",
            format!("activity_id IN ({})", activities()),
        ),
        org("strategies"),
        org("strategy_drafts"),
        of_org("proposals", format!("activity_id IN ({})", activities())),
        of_org("choices", format!("proposal_id IN ({})", proposals())),
        of_org("engagements", format!("activity_id IN ({})", activities())),
        of_org("responses", format!("engagement_id IN ({})", engagements())),
        of_org(
            "schedules",
            format!(
                "proposal_id IN ({}) AND (engagement_id IS NULL OR engagement_id IN ({}))",
                proposals(),
                engagements()
            ),
        ),
        org("content_tags"),
        org("idea_groups"),
        org("ideas"),
        org("idea_tags"),
        org("refs"),
        org("ref_tags"),
        org("idea_refs"),
        org("channel_owners"),
        // The org's GitHub repositories, and each one's layers after it (docs/pulls.md).
        org("repositories"),
        org("repository_layers"),
        // The org's tasks, whole: each issue after its project and labels, its links and
        // comments after it. A sub-issue may come before its parent (moved under a later
        // issue): the load defers foreign keys to the end of its batch.
        org("issue_numbers"),
        org("issue_labels"),
        org("projects"),
        org("issues"),
        org("issue_label_links"),
        org("issue_comments"),
        org("issue_ideas"),
        of_org("chats", format!("id IN ({})", chats())),
        of_org("messages", format!("chat_id IN ({})", chats())),
    ]
}

fn table(name: &'static str, keeps: String) -> Table {
    Table { name, keeps }
}

// The ids each kept set is made of, as subqueries, for the tables that keep rows by them. A
// LIMIT inside a UNION needs a SELECT of its own around it.

/// The latest activities, those latest engaged with, and those latest scheduled (by their
/// proposal), each set the latest of its own, so one never crowds out another.
fn activities() -> String {
    format!(
        "SELECT id FROM (SELECT id FROM activities WHERE org_id = :org \
         ORDER BY created_at DESC LIMIT {ACTIVITIES}) \
         UNION SELECT activity_id FROM (SELECT activity_id FROM engagements WHERE org_id = :org \
         ORDER BY created_at DESC LIMIT {ENGAGED}) \
         UNION SELECT activity_id FROM (SELECT proposals.activity_id FROM schedules \
         JOIN proposals ON proposals.id = schedules.proposal_id WHERE schedules.org_id = :org \
         ORDER BY schedules.created_at DESC LIMIT {SCHEDULED})"
    )
}

/// The scrapes the latest activities were found by.
fn activity_scrapes() -> String {
    format!(
        "SELECT scrape_id FROM activities WHERE id IN ({})",
        activities()
    )
}

/// The runs of those scrapes, and the latest runs.
fn runs() -> String {
    format!(
        "SELECT run_id FROM scrapes WHERE id IN ({}) UNION SELECT id FROM (SELECT id FROM runs \
         WHERE org_id = :org ORDER BY started_at DESC LIMIT {RUNS})",
        activity_scrapes()
    )
}

/// The latest activities' leads, those with a note or a profile view, and the latest leads.
fn leads() -> String {
    format!(
        "SELECT lead_id FROM activities WHERE id IN ({}) \
         UNION SELECT lead_id FROM notes WHERE org_id = :org \
         UNION SELECT lead_id FROM profile_views WHERE org_id = :org \
         UNION SELECT id FROM (SELECT id FROM leads WHERE org_id = :org \
         ORDER BY created_at DESC LIMIT {LEADS})",
        activities()
    )
}

/// The latest activities' proposals.
fn proposals() -> String {
    format!(
        "SELECT id FROM proposals WHERE activity_id IN ({})",
        activities()
    )
}

/// The latest activities' engagements.
fn engagements() -> String {
    format!(
        "SELECT id FROM engagements WHERE activity_id IN ({})",
        activities()
    )
}

/// The latest chats.
fn chats() -> String {
    format!("SELECT id FROM chats WHERE org_id = :org ORDER BY updated_at DESC LIMIT {CHATS}")
}

/// The query reading what `table` keeps of the org `org`, in the order its rows were written, so
/// an export written again changes only what changed: `SELECT * FROM tags WHERE org_id =
/// 'c5fb…' ORDER BY rowid`. Refused for an org id that isn't one.
pub fn query(table: &Table, org: &str) -> Result<String, Error> {
    if !is_id(org) {
        return Err(Error(format!("{org:?} is no org id")));
    }
    let keeps = table.keeps.replace(ORG, &format!("'{org}'"));
    Ok(format!(
        "SELECT * FROM {} WHERE {keeps} ORDER BY rowid",
        table.name
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACME: &str = "c5fb9015-ba30-463a-8558-133b3a9bdab2";

    #[test]
    fn keeps_each_table_once_its_references_first() {
        let names: Vec<&str> = tables().iter().map(|table| table.name).collect();
        let at = |name: &str| names.iter().position(|each| *each == name).unwrap();

        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "each once");
        for (first, then) in [
            ("users", "members"),
            ("leads", "activities"),
            ("runs", "scrapes"),
            ("scrapes", "activities"),
            ("strategies", "proposals"),
            ("proposals", "schedules"),
            ("engagements", "schedules"),
            ("refs", "idea_refs"),
            ("users", "repositories"),
            ("repositories", "repository_layers"),
            ("projects", "issues"),
            ("issue_labels", "issue_label_links"),
            ("issues", "issue_label_links"),
            ("issues", "issue_comments"),
            ("ideas", "issue_ideas"),
            ("issues", "issue_ideas"),
            ("chats", "messages"),
        ] {
            assert!(at(first) < at(then), "{first} before {then}");
        }
    }

    #[test]
    fn reads_only_the_orgs_rows_by_its_quoted_id() {
        for table in tables() {
            let query = query(&table, ACME).unwrap();
            assert!(!query.contains(ORG), "{query}");
            assert!(query.contains(&format!("'{ACME}'")), "{query}");
            assert!(query.ends_with("ORDER BY rowid"), "{query}");
        }
    }

    #[test]
    fn never_reads_a_secret_or_a_session() {
        let names: Vec<&str> = tables().iter().map(|table| table.name).collect();
        for kept_out in [
            "org_secrets",
            "sessions",
            "invitations",
            "throttles",
            "imports",
        ] {
            assert!(!names.contains(&kept_out), "{kept_out}");
        }
    }

    #[test]
    fn refuses_an_org_id_that_isnt_one() {
        let leads = tables()
            .into_iter()
            .find(|table| table.name == "leads")
            .unwrap();
        assert!(query(&leads, "x' OR '1").is_err());
    }
}
