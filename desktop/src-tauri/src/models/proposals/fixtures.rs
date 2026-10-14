//! What the proposals' tests start from: a lead's post in the database, a proposal at a given
//! point of its life, and the values that go into one.

use crate::db::{Database, new_id};
use crate::models::activities::{Found, Kind as ActivityKind};
use crate::models::scrapes::Source;

use super::{Action, Approval, Kind, Proposal, Reaction, Status, Suggestion, Written};

/// Adds a lead and one post of theirs, a new one each time (so a test can hold several), and
/// returns the post's activity id. Also what the schedules' and engagements' tests start from.
pub(crate) fn with_post(db: &Database) -> String {
    let external_id = new_id();
    let lead = db
        .leads()
        .add(&format!("linkedin.com/in/jane-{external_id}"))
        .unwrap()
        .unwrap();
    let run = db.runs().start(None).unwrap();
    let scrape = db
        .scrapes()
        .start(&run.id, &lead.id, Source::Posts)
        .unwrap();
    let post = Found {
        kind: ActivityKind::Post,
        external_id: external_id.clone(),
        url: "https://www.linkedin.com/posts/1".to_string(),
        text: Some("We're hiring!".to_string()),
        occurred_at: Some(1),
        target: None,
        engagement: None,
        raw: "{}".to_string(),
    };
    db.activities()
        .record(&lead.id, &scrape.id, &[post])
        .unwrap();
    db.connection()
        .query_row(
            "SELECT id FROM activities WHERE external_id = ?1",
            [external_id],
            |row| row.get(0),
        )
        .unwrap()
}

/// A proposal for a new post, still being written; returns its id.
pub(crate) fn being_written(db: &Database) -> String {
    let activity = with_post(db);
    db.proposals()
        .open(&activity, Kind::Comment)
        .unwrap()
        .unwrap()
        .id
}

/// A post in review, as the writer leaves it: Claude suggests `reaction` and `action`, with one
/// choice of comment when it suggests commenting, none otherwise. Returns its id.
pub(crate) fn in_review(db: &Database, reaction: Reaction, action: Action) -> String {
    let id = being_written(db);
    db.proposals()
        .suggest(&id, &suggestion(reaction, action))
        .unwrap();
    let choices = match action {
        Action::Comment => vec![written("a", true)],
        Action::None | Action::Repost => Vec::new(),
    };
    db.proposals().propose(&id, &choices).unwrap();
    id
}

/// A choice as Claude writes it, its reason "because {text}".
pub(super) fn written(text: &str, pick: bool) -> Written {
    Written {
        text: text.to_string(),
        reason: format!("because {text}"),
        pick,
    }
}

/// Claude's suggestion, its reason "Because.".
pub(super) fn suggestion(reaction: Reaction, action: Action) -> Suggestion {
    Suggestion {
        reaction,
        action,
        reason: "Because.".to_string(),
    }
}

/// Approving only a comment, due at `at`.
pub(super) fn comment_at(text: &str, at: i64) -> Approval {
    Approval {
        comment: Some((text.to_string(), at)),
        reaction_at: None,
        repost_at: None,
    }
}

/// The proposal with this id, which the test knows is there.
pub(super) fn get(db: &Database, id: &str) -> Proposal {
    db.proposals().get(id).unwrap().unwrap()
}

/// A post in review that will get a like and nothing more, nothing due: for the pure tests, which
/// change what they need with `..reviewed()`.
pub(super) fn reviewed() -> Proposal {
    Proposal {
        id: "p".to_string(),
        activity_id: "a".to_string(),
        kind: Kind::Comment,
        status: Status::Proposed,
        choices: Vec::new(),
        suggestion: Some(suggestion(Reaction::Like, Action::None)),
        planned_reaction: Some(Reaction::Like),
        planned_repost: false,
        reaction_due_at: None,
        repost_due_at: None,
        text: None,
        scheduled_at: None,
        published_at: None,
        linkedin_urn: None,
        commented_by: None,
        reaction: None,
        reacted_at: None,
        reacted_by: None,
        reposted_at: None,
        reposted_by: None,
        error: None,
        created_at: 0,
        updated_at: 0,
    }
}
