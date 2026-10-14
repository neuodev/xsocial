//! What the user made by hand on LinkedIn, rather than through Publora: a reaction to the lead's
//! post, a repost of it, or a comment (on the post, or replying to the lead's comment). The Chrome
//! extension sees LinkedIn's answer and tells the app, or the user says they did it.
//!
//! Recording a part makes it done, whatever was planned for it, so it never goes out twice:
//!
//! - what the user made becomes what the proposal does: reacting with "celebrate" where "like"
//!   was planned sets the plan to "celebrate", and reposting a post sets it to repost;
//! - the part is no longer due, so the queue does not send it again;
//! - the proposal is published once nothing it does is left ([`settle`](super::queue::settle)),
//!   e.g. a post in review liked and commented on by hand.
//!
//! | made by hand | proposal before                      | after                       |
//! | ------------ | ------------------------------------ | --------------------------- |
//! | celebrate    | in review, like planned, no comment  | `published`, celebrate      |
//! | like         | in review, like planned, a comment   | `proposed`, liked           |
//! | comment      | in review, liked, a comment          | `published`, its text       |
//! | comment      | queued, comment due at 10:31         | `published`, never sent     |
//! | like         | declined                             | `declined`, liked           |
//! | unreaction   | published, liked                     | `published`, no reaction    |
//!
//! Recorded whatever the proposal's status, even while Claude is still writing it or after the
//! user declined it: it happened on LinkedIn either way. Only its status follows the rules above.

use rusqlite::params;
use schemars::JsonSchema;
use serde::Deserialize;

use super::Proposals;
use super::Reaction;

/// One thing the user made by hand on LinkedIn, on the activity a proposal answers. In JSON (the
/// window, MCP), tagged by its `part`:
///
/// ```json
/// { "part": "reaction", "reaction": "celebrate" }
/// { "part": "repost", "urn": "urn:li:share:7350000000000000000" }
/// { "part": "comment", "text": "Well said!", "urn": null }
/// { "part": "unreaction" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(tag = "part", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ByHand {
    /// Reacted to the lead's post, in place of any reaction before.
    Reaction { reaction: Reaction },
    /// Took back their reaction to the lead's post. The proposal's status stays as it is: one
    /// published is not reopened, and one in review waits for a reaction again.
    Unreaction,
    /// Reposted the lead's post, as the post `urn` on LinkedIn when it was seen.
    Repost { urn: Option<String> },
    /// Commented on the lead's post, or replied to their comment, with `text`, as the comment
    /// `urn` on LinkedIn when it was seen.
    Comment { text: String, urn: Option<String> },
}

impl Proposals<'_> {
    /// Records that the user made `made` by hand at `at`, and settles the proposal (see above).
    /// False, with nothing changed, for an unknown id, a reaction or repost on a reply (a
    /// comment of the lead's, which only gets a reply), a post reposted already, a comment
    /// when one is out already, or an unreaction with no reaction to take back. The text must
    /// not be empty.
    pub fn by_hand(&self, id: &str, made: &ByHand, at: i64) -> rusqlite::Result<bool> {
        match made {
            ByHand::Reaction { reaction } => self.record(
                id,
                at,
                "UPDATE proposals
                 SET reaction = ?2, reacted_at = ?3, reacted_by = 'user', planned_reaction = ?2,
                     reaction_due_at = NULL, updated_at = ?3
                 WHERE id = ?1 AND kind = 'comment'",
                params![id, reaction, at],
            ),
            ByHand::Unreaction => {
                let changed = self.db.connection().execute(
                    "UPDATE proposals
                     SET reaction = NULL, reacted_at = NULL, reacted_by = NULL, updated_at = ?2
                     WHERE id = ?1 AND kind = 'comment' AND reaction IS NOT NULL",
                    params![id, at],
                )?;
                Ok(changed == 1)
            }
            ByHand::Repost { urn } => self.record(
                id,
                at,
                "UPDATE proposals
                 SET reposted_at = ?2, repost_urn = ?3, reposted_by = 'user', planned_repost = 1,
                     repost_due_at = NULL, updated_at = ?2
                 WHERE id = ?1 AND kind = 'comment' AND reposted_at IS NULL",
                params![id, at, urn],
            ),
            ByHand::Comment { text, urn } => self.record(
                id,
                at,
                "UPDATE proposals
                 SET text = ?2, linkedin_urn = ?3, published_at = ?4, commented_by = 'user',
                     updated_at = ?4
                 WHERE id = ?1 AND published_at IS NULL",
                params![id, text, urn, at],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::models::proposals::fixtures::{comment_at, get, in_review, with_post};
    use crate::models::proposals::{Action, Approval, Kind, Maker, Part, Status};

    fn reacted(reaction: Reaction) -> ByHand {
        ByHand::Reaction { reaction }
    }

    fn comment(text: &str) -> ByHand {
        ByHand::Comment {
            text: text.to_string(),
            urn: Some("urn:li:comment:1".to_string()),
        }
    }

    #[test]
    fn publishes_a_post_with_no_comment_once_reacted_to_by_hand_whatever_the_reaction() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);

        let celebrate = reacted(Reaction::Celebrate);
        assert!(db.proposals().by_hand(&id, &celebrate, 5_000).unwrap());

        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Published);
        assert_eq!(proposal.reaction, Some(Reaction::Celebrate));
        assert_eq!(proposal.planned_reaction, Some(Reaction::Celebrate));
        assert_eq!(proposal.reacted_by, Some(Maker::User));
        assert_eq!(proposal.reacted_at, Some(5_000));
    }

    #[test]
    fn waits_for_the_comment_then_publishes_once_it_is_made_by_hand() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);

        let like = reacted(Reaction::Like);
        db.proposals().by_hand(&id, &like, 5_000).unwrap();
        assert_eq!(get(&db, &id).status, Status::Proposed);

        assert!(
            db.proposals()
                .by_hand(&id, &comment("Well said"), 6_000)
                .unwrap()
        );
        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Published);
        assert_eq!(proposal.text.as_deref(), Some("Well said"));
        assert_eq!(proposal.scheduled_at, None);
        assert_eq!(proposal.commented_by, Some(Maker::User));

        // Once out, a second comment is not recorded over it.
        assert!(
            !db.proposals()
                .by_hand(&id, &comment("Again"), 7_000)
                .unwrap()
        );
    }

    #[test]
    fn takes_a_queued_part_made_by_hand_out_of_the_queue() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Comment);
        let approval = Approval {
            reaction_at: Some(5_000),
            ..comment_at("Nice!", 6_000)
        };
        db.proposals().approve(&id, &approval).unwrap();

        db.proposals()
            .by_hand(&id, &reacted(Reaction::Like), 5_500)
            .unwrap();
        db.proposals()
            .by_hand(&id, &comment("Nice one!"), 5_600)
            .unwrap();

        let proposal = get(&db, &id);
        assert!(proposal.pending().is_empty());
        assert_eq!(proposal.status, Status::Published);
        assert_eq!(db.proposals().next_due(i64::MAX).unwrap(), None);
    }

    #[test]
    fn keeps_a_post_with_a_repost_planned_until_it_is_reposted_by_hand() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::Repost);
        db.proposals().plan_repost(&id, true).unwrap();

        db.proposals()
            .by_hand(&id, &reacted(Reaction::Like), 5_000)
            .unwrap();
        assert_eq!(get(&db, &id).status, Status::Proposed);

        // Marked done by the user, so LinkedIn's URN for it is not known.
        let repost = ByHand::Repost { urn: None };
        assert!(db.proposals().by_hand(&id, &repost, 6_000).unwrap());
        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Published);
        assert_eq!(proposal.reposted_by, Some(Maker::User));
        assert!(!db.proposals().by_hand(&id, &repost, 7_000).unwrap());
    }

    #[test]
    fn takes_back_a_reaction_without_reopening_the_proposal() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);
        db.proposals()
            .by_hand(&id, &reacted(Reaction::Like), 5_000)
            .unwrap();
        assert_eq!(get(&db, &id).status, Status::Published);

        assert!(
            db.proposals()
                .by_hand(&id, &ByHand::Unreaction, 6_000)
                .unwrap()
        );

        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Published);
        assert_eq!((proposal.reaction, proposal.reacted_by), (None, None));
        // Nothing left to take back.
        assert!(
            !db.proposals()
                .by_hand(&id, &ByHand::Unreaction, 7_000)
                .unwrap()
        );
    }

    #[test]
    fn records_on_a_declined_post_without_changing_its_status() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);
        db.proposals().decline(&id).unwrap();

        db.proposals()
            .by_hand(&id, &reacted(Reaction::Love), 5_000)
            .unwrap();

        let proposal = get(&db, &id);
        assert_eq!(proposal.status, Status::Declined);
        assert_eq!(proposal.reaction, Some(Reaction::Love));
    }

    #[test]
    fn records_only_a_reply_on_a_comment_of_the_lead() {
        let db = Database::open_in_memory().unwrap();
        let activity = with_post(&db);
        let id = db
            .proposals()
            .open(&activity, Kind::Reply)
            .unwrap()
            .unwrap()
            .id;

        let like = reacted(Reaction::Like);
        assert!(!db.proposals().by_hand(&id, &like, 5_000).unwrap());
        assert!(
            !db.proposals()
                .by_hand(&id, &ByHand::Repost { urn: None }, 5_000)
                .unwrap()
        );
        assert!(
            db.proposals()
                .by_hand(&id, &comment("Thanks!"), 5_000)
                .unwrap()
        );
        assert_eq!(get(&db, &id).commented_by, Some(Maker::User));
    }

    #[test]
    fn reads_what_was_made_from_json_tagged_by_its_part() {
        let read = |json: &str| serde_json::from_str::<ByHand>(json);

        assert_eq!(
            read(r#"{ "part": "reaction", "reaction": "celebrate" }"#).unwrap(),
            reacted(Reaction::Celebrate)
        );
        assert_eq!(
            read(r#"{ "part": "repost", "urn": null }"#).unwrap(),
            ByHand::Repost { urn: None }
        );
        assert_eq!(
            read(r#"{ "part": "comment", "text": "Hi", "urn": "urn:li:comment:1" }"#).unwrap(),
            comment("Hi")
        );
        assert!(read(r#"{ "part": "reaction", "reaction": "wow" }"#).is_err());
        assert!(read(r#"{ "part": "comment", "text": "Hi", "extra": 1 }"#).is_err());
    }

    // A part Publora makes is recorded as the app's, which the schema needs its URN for.
    #[test]
    fn tells_a_part_made_through_publora_from_one_made_by_hand() {
        let db = Database::open_in_memory().unwrap();
        let id = in_review(&db, Reaction::Like, Action::None);
        db.proposals().plan(&id, Part::Reaction, 5_000).unwrap();

        db.proposals().react(&id, Reaction::Like, 5_000).unwrap();

        assert_eq!(get(&db, &id).reacted_by, Some(Maker::Publora));
    }
}
