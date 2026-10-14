//! What approving a proposal schedules: every part it will do that is not done or due yet, each
//! in its own slot of the paced queue, in the order they go out (the reaction, the repost, then
//! the comment). Nothing approved skips the queue; "Post now" gives every part the same slot,
//! now, and sends them at once (AppState::approve_proposal).
//!
//! Pure: the slots come from the caller ([`approval`]'s `next`), so this is tested without a
//! clock, and the database stores what it decides (models::proposals::Proposals::approve).

use crate::models::proposals::{Approval, Proposal, Status};

/// What approving `proposal` with the comment `text` schedules, each new part due at the next
/// slot `next` gives; or why it cannot be approved, in words for the user.
///
/// | proposal                                  | text          | schedules                           |
/// | ----------------------------------------- | ------------- | ----------------------------------- |
/// | a post: like, a repost, three choices     | `" Nice! "`   | like, repost, `"Nice!"`, 3 slots    |
/// | a post: like, no comments                 | none          | like                                |
/// | a post: like given on its own already     | none          | nothing new, refused                |
/// | a post: like due on its own, no comments  | none          | nothing new; the like keeps its time|
/// | a reply                                   | `"Thanks!"`   | `"Thanks!"`                         |
/// | three choices                             | none, `"  "`  | refused: the comment is empty       |
/// | no comments                               | `"Nice!"`     | refused: it has no comment          |
/// | not in review                             | any           | refused                             |
pub fn approval(
    proposal: &Proposal,
    text: Option<&str>,
    mut next: impl FnMut() -> i64,
) -> Result<Approval, String> {
    if proposal.status != Status::Proposed {
        return Err("only a proposal waiting for you can be approved".to_string());
    }
    let text = comment(proposal, text)?;
    let reaction = proposal.planned_reaction.filter(|planned| {
        proposal.reaction != Some(*planned) && proposal.reaction_due_at.is_none()
    });
    let repost = proposal.planned_repost
        && proposal.reposted_at.is_none()
        && proposal.repost_due_at.is_none();
    let due = proposal.reaction_due_at.is_some() || proposal.repost_due_at.is_some();
    if reaction.is_none() && !repost && text.is_none() && !due {
        return Err("there is nothing left to send: it is all done already".to_string());
    }
    // Called in the order the parts go out, so each takes the slot after the one before.
    let reaction_at = reaction.map(|_| next());
    let repost_at = repost.then(&mut next);
    let comment = text.map(|text| (text, next()));
    Ok(Approval {
        comment,
        reaction_at,
        repost_at,
    })
}

// The comment to send, trimmed: required when the proposal has choices, refused when it has
// none (the user or Claude removed them, so approving sends only the reaction and repost).
fn comment(proposal: &Proposal, text: Option<&str>) -> Result<Option<String>, String> {
    let text = text.map(str::trim);
    match (proposal.choices.is_empty(), text) {
        (true, None) => Ok(None),
        (true, Some(_)) => Err("it has no comment to approve: send it without one".to_string()),
        (false, Some(text)) if !text.is_empty() => Ok(Some(text.to_string())),
        (false, _) => Err("the comment is empty: write one, or remove the comment".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::proposals::{Choice, Kind, Reaction};

    // A post in review that will get a like, with one choice of comment.
    fn post() -> Proposal {
        Proposal {
            id: "p".to_string(),
            activity_id: "a".to_string(),
            kind: Kind::Comment,
            status: Status::Proposed,
            choices: vec![Choice {
                id: "c".to_string(),
                position: 1,
                text: "Nice!".to_string(),
                reason: "Short.".to_string(),
                pick: true,
            }],
            suggestion: None,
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

    // Slots 10, 20, 30, … as the queue would give them, one per call.
    fn slots() -> impl FnMut() -> i64 {
        let mut last = 0;
        move || {
            last += 10;
            last
        }
    }

    #[test]
    fn schedules_every_part_in_order_each_in_its_own_slot() {
        let proposal = Proposal {
            planned_repost: true,
            ..post()
        };

        let approval = approval(&proposal, Some(" Nice! "), slots()).unwrap();

        assert_eq!(
            approval,
            Approval {
                reaction_at: Some(10),
                repost_at: Some(20),
                comment: Some(("Nice!".to_string(), 30)),
            }
        );
    }

    #[test]
    fn schedules_only_the_reaction_of_a_post_with_no_comments() {
        let proposal = Proposal {
            choices: Vec::new(),
            ..post()
        };

        let approval = approval(&proposal, None, slots()).unwrap();

        assert_eq!(approval.reaction_at, Some(10));
        assert_eq!((approval.repost_at, approval.comment), (None, None));
    }

    #[test]
    fn leaves_what_is_done_or_already_due_as_it_is() {
        // The like was given on its own; the repost is due on its own.
        let proposal = Proposal {
            reaction: Some(Reaction::Like),
            reacted_at: Some(5),
            planned_repost: true,
            repost_due_at: Some(40),
            ..post()
        };

        let approval = approval(&proposal, Some("Nice!"), slots()).unwrap();

        assert_eq!(approval.reaction_at, None);
        assert_eq!(approval.repost_at, None);
        assert_eq!(approval.comment, Some(("Nice!".to_string(), 10)));
    }

    #[test]
    fn reacts_again_when_the_user_chose_another_reaction_than_the_one_given() {
        let proposal = Proposal {
            reaction: Some(Reaction::Like),
            reacted_at: Some(5),
            planned_reaction: Some(Reaction::Celebrate),
            ..post()
        };

        let approval = approval(&proposal, Some("Nice!"), slots()).unwrap();

        assert_eq!(approval.reaction_at, Some(10));
    }

    #[test]
    fn approves_a_post_whose_parts_are_all_due_already() {
        let proposal = Proposal {
            choices: Vec::new(),
            reaction_due_at: Some(40),
            ..post()
        };

        let approval = approval(&proposal, None, slots()).unwrap();

        assert_eq!(
            approval,
            Approval {
                comment: None,
                reaction_at: None,
                repost_at: None,
            }
        );
    }

    #[test]
    fn approves_a_reply_with_its_comment_alone() {
        let reply = Proposal {
            kind: Kind::Reply,
            planned_reaction: None,
            ..post()
        };

        let approval = approval(&reply, Some("Thanks!"), slots()).unwrap();

        assert_eq!(approval.comment, Some(("Thanks!".to_string(), 10)));
        assert_eq!((approval.reaction_at, approval.repost_at), (None, None));
    }

    #[test]
    fn refuses_what_cannot_be_approved() {
        let no_comments = Proposal {
            choices: Vec::new(),
            ..post()
        };
        let done = Proposal {
            choices: Vec::new(),
            reaction: Some(Reaction::Like),
            reacted_at: Some(5),
            ..post()
        };
        let queued = Proposal {
            status: Status::Queued,
            ..post()
        };

        assert!(approval(&post(), None, slots()).is_err());
        assert!(approval(&post(), Some("   "), slots()).is_err());
        assert!(approval(&no_comments, Some("Nice!"), slots()).is_err());
        assert!(approval(&done, None, slots()).is_err());
        assert!(approval(&queued, Some("Nice!"), slots()).is_err());
    }
}
