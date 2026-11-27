//! Engagements and their responses (routes.rs): what a member did on LinkedIn on the org's leads'
//! posts and comments, from the window, Claude or the Chrome extension, and what people did in
//! answer to their comments, from LinkedIn's notifications; and what came of the writer's earlier
//! proposals for a lead. Every route enters the org first (orgs.rs, `enter`): a 404 for anyone
//! outside it. Each member's engagements and responses are their own: a route reads and writes
//! the user's alone, on any of the org's activities. The rules they are told apart by are
//! packages/core's (`engagements`), as on the desktop (its models/engagements.rs).
//!
//! ```text
//! POST /v1/orgs/<org>/activities/<id>/engagements { "made": { "part": "reaction", … }, "source": "manual" }
//! POST /v1/orgs/<org>/engaged                     { "kind": "post", "linkedinId": "…", "made": { … } }
//! POST /v1/orgs/<org>/responses                   { "commentUrn": "…", "response": { … }, "by": { … }, … }
//! ```

use futures_util::future::{join, try_join_all};
use serde::{Deserialize, Serialize};
use worker::{D1Result, Request, Response};
use xsocial_core::activities::Kind;
use xsocial_core::engagements::{
    ByHand, Content, Known, Recorded, Source, better_text, comment_id_of, fuller, known_comment,
    post_id_of, same_comment, same_words,
};
use xsocial_core::leads::canonical_url;
use xsocial_core::refs::filled;

use crate::Call;
use crate::http::{self, Refusal};
use crate::models;
use crate::models::activities::Activity;
use crate::models::changes;
use crate::models::engagements::{Comment, CommentChange, Engagement, NewEngagement, ReactionUndo};
use crate::models::proposals::Proposal;
use crate::models::responses::{self, Content as Answered, Person};
use crate::orgs;
use crate::random;

/// How many of a lead's earlier activities with an outcome the writer shows Claude, as the
/// desktop's engagement.rs does (`PAST`), unless it asks for another number, up to 100.
const PAST: usize = 10;

/// `POST /v1/orgs/<org>/activities/<id>/engagements`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ByHandOn {
    made: ByHand,
    /// Who tells it: `manual` (the user, in the window or panel), `claude` or `extension`.
    source: Source,
}

/// `POST /v1/orgs/<org>/engaged`: what the user made on a lead's post or comment, named by its
/// LinkedIn id, as the Chrome extension saw it in LinkedIn's own requests.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Engaged {
    kind: Kind,
    linkedin_id: String,
    made: ByHand,
}

/// `POST /v1/orgs/<org>/engaged/comments`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CommentUrns {
    comment_urns: Vec<String>,
}

/// `POST /v1/orgs/<org>/responses`: what a LinkedIn notification tells of a response to one of
/// the user's comments, as the desktop's `Notified`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Notified {
    /// The user's comment answered, as LinkedIn names it, with the post it is on.
    comment_urn: String,
    /// The comment's text as the notification shows it, perhaps cut short; null when none.
    #[serde(default)]
    comment_text: Option<String>,
    response: Answered,
    by: Person,
    /// About when, in milliseconds, as the notification tells it ("12m" ago).
    made_at: i64,
}

/// `POST /v1/orgs/<org>/responses/shown`: the replies a post's page shows, as the extension
/// reads them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shown {
    replies: Vec<ShownReply>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShownReply {
    urn: String,
    text: String,
}

#[derive(Serialize)]
struct Engagements {
    engagements: Vec<Engagement>,
}

#[derive(Serialize)]
struct Responses {
    responses: Vec<responses::Response>,
}

/// The activities a route changed, or found.
#[derive(Serialize)]
struct Activities<'a> {
    activities: Vec<&'a Activity>,
}

/// One of a lead's earlier activities with an outcome: what Claude proposed for it, and what
/// the user did on LinkedIn.
#[derive(Serialize)]
struct Past {
    activity: Activity,
    proposal: Option<Proposal>,
    engagements: Vec<Engagement>,
}

#[derive(Serialize)]
struct PastList {
    past: Vec<Past>,
}

/// `POST /v1/orgs/<org>/activities/<id>/engagements`: records what the user made by hand on
/// LinkedIn on an activity, told by `source` (the user, Claude or the extension): a reaction in
/// the place of theirs standing, a repost, a comment, or taking their reaction back. Answers
/// the user's engagements on it. A 400 for an empty comment, `source: "schedule"` (only the
/// publisher makes those), or a reaction or repost on a lead's comment, which only gets a reply;
/// a 409 for what changed nothing (the reaction standing, the repost, the comment seen, no
/// reaction to take back).
pub async fn record(
    org: &str,
    activity: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: ByHandOn = http::body(request).await?;
    if body.source == Source::Schedule {
        return Err(Refusal::bad_request(
            "Only the publisher makes a schedule's.",
        ));
    }
    let made = trim_made_by_hand(body.made)?;
    let found = find_activity(call, org, activity).await?;
    if found.kind == Kind::Comment && !matches!(made, ByHand::Comment { .. }) {
        return Err(Refusal::bad_request(
            "A lead's comment only gets a reply: it can't be reacted to or reposted.",
        ));
    }
    let member = Member {
        call,
        org,
        user: &entered.user,
    };
    if !member
        .by_hand(activity, &made, body.source, call.now)
        .await?
    {
        return Err(Refusal::new(409, by_hand_refusal(&made)));
    }
    member.engagements_on(activity).await
}

/// `GET /v1/orgs/<org>/activities/<id>/engagements`: what the user did on an activity, the
/// earliest first, undone reactions included.
pub async fn list(
    org: &str,
    activity: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    find_activity(call, org, activity).await?;
    let member = Member {
        call,
        org,
        user: &entered.user,
    };
    member.engagements_on(activity).await
}

/// `POST /v1/orgs/<org>/engaged`: records what the user made on a lead's post or comment named
/// by its LinkedIn id, on each of the org's activities with that id (a reply to a comment is a
/// comment on it). Answers the activities it changed: none for one no lead made, or what was
/// recorded already, as the extension reports every time it sees one.
pub async fn engaged(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Engaged = http::body(request).await?;
    let made = trim_made_by_hand(body.made)?;
    let member = Member {
        call,
        org,
        user: &entered.user,
    };
    let mut changed = Vec::new();
    for activity in call
        .db
        .activities()
        .with_linkedin_id(org, body.kind, &body.linkedin_id)
        .await?
    {
        if member
            .by_hand(&activity, &made, Source::Extension, call.now)
            .await?
        {
            changed.push(activity);
        }
    }
    member.activities(&changed).await
}

/// `DELETE /v1/orgs/<org>/engagements/<id>`: deletes one of the user's engagements recorded by
/// mistake, e.g. a comment they never posted. A 409 for one the app made through Publora, which
/// is on LinkedIn for sure.
pub async fn delete(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    call.db
        .engagements()
        .find_engagement(org, &entered.user, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    if !call
        .db
        .engagements()
        .delete_engagement(org, &entered.user, id)
        .await?
    {
        return Err(Refusal::new(
            409,
            "The app made this one through Publora: it's on LinkedIn.",
        ));
    }
    Ok(http::done()?)
}

/// `POST /v1/orgs/<org>/engaged/comments`: the activities the user's comments `commentUrns` are
/// on, in the order of the comments, each once: what the extension's panel shows beside
/// LinkedIn's notifications page. A comment not recorded, or a URN that names no comment, is
/// passed over.
pub async fn on_comments(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: CommentUrns = http::body(request).await?;
    let member = Member {
        call,
        org,
        user: &entered.user,
    };
    // Each comment's matches read at once, then the activities they are on, each once, in the
    // order the comments came.
    let matched = try_join_all(
        body.comment_urns
            .iter()
            .filter_map(|urn| comment_id_of(urn))
            .map(|comment_id| member.comments_with_id(comment_id)),
    )
    .await?;
    let mut activities: Vec<String> = Vec::new();
    for comment in matched.into_iter().flatten() {
        if !activities.contains(&comment.activity_id) {
            activities.push(comment.activity_id);
        }
    }
    member.activities(&activities).await
}

/// `POST /v1/orgs/<org>/responses`: records a response to one of the user's comments (a
/// reaction to it, or a reply), as a LinkedIn notification tells it, on each comment it answers.
/// The comment is found
///
/// 1. by its id on LinkedIn, among the user's comments recorded with their URN, whichever post
///    namespace they are named in (`activity:…` or `ugcPost:…`);
/// 2. else, when the notification shows its text, by its words among the user's comments the
///    extension saw made on that post but could not name, named by the URN from then on;
/// 3. else, again by its text, recorded as a comment on the leads' post the URN names: made by
///    hand before the extension watched, at the latest when answered.
///
/// Answers the activities it changed: none for a response recorded already, or a comment on no
/// lead's post. A 400 for a URN that names no comment, nobody's name or an empty reply.
pub async fn respond(
    org: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let notified = trim_notification(http::body(request).await?)?;
    let urn = notified.comment_urn.as_str();
    let (Some(post_id), Some(comment_id)) = (post_id_of(urn), comment_id_of(urn)) else {
        return Err(Refusal::bad_request(format!("{urn} names no comment.")));
    };
    let member = Member {
        call,
        org,
        user: &entered.user,
    };
    let mut changed: Vec<String> = Vec::new();
    let mut comments = member.comments_with_id(comment_id).await?;
    if comments.is_empty()
        && let Some(text) = &notified.comment_text
    {
        changed.extend(
            member
                .name_or_record_comment(urn, post_id, text, notified.made_at)
                .await?,
        );
        comments = member.comments_with_id(comment_id).await?;
    }
    for comment in comments {
        let completed = match &notified.comment_text {
            Some(text) if fuller(&comment.text, text) => {
                call.db
                    .batch(vec![call.db.engagements().prepare_complete_comment(
                        &CommentChange {
                            org,
                            member: &entered.user,
                            id: &comment.id,
                            value: text,
                        },
                    )?])
                    .await?;
                true
            }
            _ => false,
        };
        if (member.respond(&comment.id, &notified).await? || completed)
            && !changed.contains(&comment.activity_id)
        {
            changed.push(comment.activity_id);
        }
    }
    member.activities(&changed).await
}

/// `POST /v1/orgs/<org>/responses/shown`: completes the replies a post's page shows that are
/// recorded from LinkedIn's notifications: each takes the page's text when it says more, or the
/// same with its lines. Answers the activities it changed, once each. A reply with no text, or a
/// URN that names no comment, is passed over.
pub async fn shown(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let body: Shown = http::body(request).await?;
    let member = Member {
        call,
        org,
        user: &entered.user,
    };
    let mut changed: Vec<String> = Vec::new();
    for reply in body.replies {
        let text = reply.text.trim();
        let Some(comment_id) = comment_id_of(&reply.urn) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        let recorded = call
            .db
            .responses()
            .replies(org, &entered.user, None, Some(comment_id))
            .await?;
        let better: Vec<_> = recorded
            .into_iter()
            .filter(|known| {
                same_comment(&known.linkedin_urn, &reply.urn) && better_text(&known.text, text)
            })
            .collect();
        if better.is_empty() {
            continue;
        }
        let statements = better
            .iter()
            .map(|known| call.db.responses().complete(org, &known.id, text))
            .collect::<worker::Result<Vec<_>>>()?;
        call.db.batch(statements).await?;
        for known in better {
            if !changed.contains(&known.activity_id) {
                changed.push(known.activity_id);
            }
        }
    }
    member.activities(&changed).await
}

/// `GET /v1/orgs/<org>/activities/<id>/responses`: what people did in answer to the user's
/// comments on an activity, the earliest first, each with whether the lead made it.
pub async fn responses(
    org: &str,
    activity: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    // The activity and the responses read at once; a 404 for no such activity first.
    let (found, responses) = join(
        find_activity(call, org, activity),
        call.db
            .responses()
            .on_activity(org, &entered.user, activity),
    )
    .await;
    found?;
    let responses = responses?;
    Ok(http::json(200, &Responses { responses })?)
}

/// `GET /v1/orgs/<org>/leads/<id>/past?except=&limit=`: a lead's earlier activities with an
/// outcome for the user, newest first, each with what Claude proposed and what the user did on
/// LinkedIn: what the writer shows Claude, to learn the user's ways with this lead. `except` is
/// the activity being answered; `limit` is 10 unless asked, up to 100.
pub async fn past(
    org: &str,
    lead: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    call.db
        .leads()
        .get(org, lead)
        .await?
        .ok_or_else(Refusal::not_found)?;
    let except = http::query(request, "except")?;
    let limit = match http::query(request, "limit")? {
        None => PAST,
        Some(limit) => limit
            .parse::<usize>()
            .ok()
            .filter(|limit| (1..=100).contains(limit))
            .ok_or_else(|| Refusal::bad_request("Ask for 1 to 100 of them."))?,
    };
    let db = call.db;
    let activities = db
        .activities()
        .past(org, &entered.user, lead, except.as_deref(), limit, call.now)
        .await?;

    // Their proposals, those's choices, and what the user did on them, read in one batch: three
    // queries, where each activity took three of its own (30, one after another, for 10).
    let ids: Vec<&str> = activities
        .iter()
        .map(|activity| activity.id.as_str())
        .collect();
    let ids = serde_json::to_string(&ids)
        .map_err(|error| Refusal::internal(format!("the past activities: {error}")))?;
    let [proposals, choices] = db.proposals().for_activities_statements(org, &ids)?;
    let engagements = db
        .engagements()
        .prepare_list_on_activities(org, &entered.user, &ids)?;
    let [proposals, choices, engagements] = <[D1Result; 3]>::try_from(
        db.batch_results(vec![proposals, choices, engagements])
            .await?,
    )
    .map_err(|_| Refusal::internal("the past's batch answered another number"))?;
    let mut proposals = models::proposals::for_activities_from(&proposals, &choices)?;
    let mut engagements = models::engagements::read_listed_engagements(&engagements)?;

    // Each activity with its own, in the order they were read.
    let past = activities
        .into_iter()
        .map(|activity| {
            let proposal = proposals
                .iter()
                .position(|proposal| proposal.activity_id == activity.id)
                .map(|at| proposals.swap_remove(at));
            let (its, rest) = engagements
                .drain(..)
                .partition(|engagement| engagement.activity_id == activity.id);
            engagements = rest;
            Past {
                proposal,
                engagements: its,
                activity,
            }
        })
        .collect();
    Ok(http::json(200, &PastList { past })?)
}

// --- What the actions share -----------------------------------------------------------------

/// The user in an org, whose engagements and responses an action reads and records.
struct Member<'a> {
    call: &'a Call<'a>,
    org: &'a str,
    user: &'a str,
}

impl Member<'_> {
    /// Records what the user made by hand on `activity` at `at`, told by `source`, and cancels
    /// what of that part waits to go out for them; an unreaction takes the standing reaction
    /// back instead. True when it changed something:
    /// false for what was recorded already (the reaction standing, the repost, a comment seen,
    /// or one named by the URN it now carries), or an unreaction with none standing.
    async fn by_hand(
        &self,
        activity: &str,
        made: &ByHand,
        source: Source,
        at: i64,
    ) -> Result<bool, Refusal> {
        let db = self.call.db;
        let engagements = db.engagements();
        let reaction_undo = ReactionUndo {
            org: self.org,
            member: self.user,
            activity,
            undone_at: at,
        };
        let Some((content, urn)) = made.engagement() else {
            let undo = engagements.prepare_undo_reaction(&reaction_undo)?;
            let results = db.batch_results(vec![undo]).await?;
            return first_changed(&results);
        };
        let id = random::id()?;
        let new = NewEngagement {
            id: &id,
            member: self.user,
            activity,
            content: &content,
            linkedin_urn: urn.as_deref(),
            source,
            made_at: at,
            recorded_at: self.call.now,
        };
        // The part made by hand never goes out twice: what of it waits to go out for the user is
        // cancelled, whether or not this was known already. One being sent goes on.
        let cancel = db.schedules().cancel_waiting(
            self.org,
            self.user,
            activity,
            content.part(),
            self.call.now,
        )?;
        let recording = match &content {
            Content::Reaction { reaction } => {
                let standing = engagements
                    .find_standing_reaction(self.org, self.user, activity)
                    .await?;
                if standing == Some(*reaction) {
                    db.batch(vec![cancel]).await?;
                    return Ok(false);
                }
                vec![
                    engagements.prepare_undo_reaction(&reaction_undo)?,
                    engagements.prepare_record(self.org, &new)?,
                ]
            }
            Content::Repost => vec![engagements.prepare_record(self.org, &new)?],
            Content::Comment { text } => {
                let comments = engagements
                    .list_comments(self.org, self.user, Some(activity))
                    .await?;
                let recorded = recorded(&comments);
                match known_comment(&recorded, text, urn.as_deref()) {
                    Known::New => vec![engagements.prepare_record(self.org, &new)?],
                    Known::Same => {
                        db.batch(vec![cancel]).await?;
                        return Ok(false);
                    }
                    Known::Named(comment) => {
                        let urn = urn.as_deref().unwrap_or_default();
                        db.batch(vec![
                            cancel,
                            engagements.prepare_name_comment(&CommentChange {
                                org: self.org,
                                member: self.user,
                                id: &comment,
                                value: urn,
                            })?,
                        ])
                        .await?;
                        return Ok(false);
                    }
                    Known::Completed(comment) => {
                        vec![engagements.prepare_complete_comment(&CommentChange {
                            org: self.org,
                            member: self.user,
                            id: &comment,
                            value: text,
                        })?]
                    }
                }
            }
        };
        let statements: Vec<_> = std::iter::once(cancel).chain(recording).collect();
        let results = db.batch_results(statements).await?;
        let last = results
            .last()
            .ok_or_else(|| Refusal::internal("a batch with no statements"))?;
        Ok(changes(last)? > 0)
    }

    /// The user's comments recorded as the comment `comment_id` on LinkedIn, by the id itself.
    async fn comments_with_id(&self, comment_id: &str) -> Result<Vec<Comment>, Refusal> {
        let comments = self
            .call
            .db
            .engagements()
            .list_comments_ending_with(self.org, self.user, comment_id)
            .await?;
        Ok(comments
            .into_iter()
            .filter(|comment| {
                comment.linkedin_urn.as_deref().and_then(comment_id_of) == Some(comment_id)
            })
            .collect())
    }

    /// The user's comment `urn`, with `text`, on the post `post_id`, when no recorded comment
    /// carries its id: named by `urn` if the extension recorded it on that post unnamed (its
    /// words the same, or `text` cut short of them), else recorded on the leads' posts with that
    /// id, made by hand at `at`. The activities it is on now; none for a comment on no lead's
    /// post.
    async fn name_or_record_comment(
        &self,
        urn: &str,
        post_id: &str,
        text: &str,
        at: i64,
    ) -> Result<Vec<String>, Refusal> {
        let db = self.call.db;
        let on_post = db.activities().on_post(self.org, post_id).await?;
        let unnamed = db
            .engagements()
            .list_comments(self.org, self.user, None)
            .await?;
        let found = unnamed.iter().find(|comment| {
            comment.linkedin_urn.is_none()
                && on_post.contains(&comment.activity_id)
                && (same_words(&comment.text, text) || fuller(text, &comment.text))
        });
        if let Some(comment) = found {
            db.batch(vec![db.engagements().prepare_name_comment(
                &CommentChange {
                    org: self.org,
                    member: self.user,
                    id: &comment.id,
                    value: urn,
                },
            )?])
            .await?;
            return Ok(vec![comment.activity_id.clone()]);
        }
        let made = ByHand::Comment {
            text: text.to_string(),
            urn: Some(urn.to_string()),
        };
        let mut recorded = Vec::new();
        for activity in db
            .activities()
            .with_linkedin_id(self.org, Kind::Post, post_id)
            .await?
        {
            if self
                .by_hand(&activity, &made, Source::Extension, at)
                .await?
            {
                recorded.push(activity);
            }
        }
        Ok(recorded)
    }

    /// Records the response `notified` tells of on the user's comment `engagement`; true when it
    /// changed something. A person reacts once to a comment, told by their profile, or by their
    /// name when none is linked: a reaction named takes the place of theirs, and one not named
    /// never forgets the one that was. A reply is told by its comment's id (`same_comment`), and
    /// a fuller text of it takes the place of one cut short.
    ///
    /// | recorded before               | notified                     | after                        |
    /// | ----------------------------- | ---------------------------- | ---------------------------- |
    /// | nothing                       | Jane liked                   | Jane's like                  |
    /// | Jane's like                   | Jane celebrated              | Jane's celebrate, made then  |
    /// | Jane's like                   | Jane reacted (not named how) | as it was                    |
    /// | reply "Thanks, Ah…" as u      | reply "Thanks, Ahmed!" as u  | "Thanks, Ahmed!"             |
    async fn respond(&self, engagement: &str, notified: &Notified) -> Result<bool, Refusal> {
        let db = self.call.db;
        let by_url = notified.by.url.as_deref().and_then(canonical_url);
        let id = random::id()?;
        let made = responses::Made {
            id: &id,
            engagement,
            content: &notified.response,
            by_name: &notified.by.name,
            by_url: by_url.as_deref(),
            made_at: notified.made_at,
            now: self.call.now,
        };
        let statement = match &notified.response {
            Answered::Reaction { reaction } => {
                let who = by_url.as_deref().unwrap_or(&notified.by.name);
                match db.responses().reacted(self.org, engagement, who).await? {
                    None => db.responses().record(self.org, &made)?,
                    Some(known) => match reaction {
                        Some(reaction) if known.reaction != Some(*reaction) => db
                            .responses()
                            .react(self.org, &known.id, *reaction, notified.made_at)?,
                        _ => return Ok(false),
                    },
                }
            }
            Answered::Reply { text, urn } => {
                let replies = db
                    .responses()
                    .replies(self.org, self.user, Some(engagement), None)
                    .await?;
                match replies
                    .into_iter()
                    .find(|known| same_comment(&known.linkedin_urn, urn))
                {
                    None => db.responses().record(self.org, &made)?,
                    Some(known) if fuller(&known.text, text) => {
                        db.responses().complete(self.org, &known.id, text)?
                    }
                    Some(_) => return Ok(false),
                }
            }
        };
        let results = db.batch_results(vec![statement]).await?;
        first_changed(&results)
    }

    /// The user's engagements on `activity`, as a route answers them.
    async fn engagements_on(&self, activity: &str) -> Result<Response, Refusal> {
        let engagements = self
            .call
            .db
            .engagements()
            .list_on_activity(self.org, self.user, activity)
            .await?;
        Ok(http::json(200, &Engagements { engagements })?)
    }

    /// The org's activities `ids`, in their order, as a route answers the activities it changed:
    /// none says it changed nothing (`http::unchanged_if`), so the org's desktops aren't told, as
    /// the extension records the same page again and again.
    async fn activities(&self, ids: &[String]) -> Result<Response, Refusal> {
        // All read in one query, where each was one of its own; then each in the order asked, a
        // 404 for one the org has none of, as before.
        let asked = serde_json::to_string(ids)
            .map_err(|error| Refusal::internal(format!("the activities: {error}")))?;
        let found = self
            .call
            .db
            .activities()
            .among(self.org, &asked, self.call.now)
            .await?;
        let activities = ids
            .iter()
            .map(|id| {
                found
                    .iter()
                    .find(|activity| activity.id == *id)
                    .ok_or_else(Refusal::not_found)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let answer = http::json(200, &Activities { activities })?;
        http::unchanged_if(ids.is_empty(), answer)
    }
}

/// The comments recorded, as `known_comment` weighs them.
fn recorded(comments: &[Comment]) -> Vec<Recorded<'_>> {
    comments
        .iter()
        .map(|comment| Recorded {
            id: &comment.id,
            text: &comment.text,
            urn: comment.linkedin_urn.as_deref(),
        })
        .collect()
}

/// Whether the first statement of a batch changed a row.
fn first_changed(results: &[worker::D1Result]) -> Result<bool, Refusal> {
    let first = results
        .first()
        .ok_or_else(|| Refusal::internal("a batch with no statements"))?;
    Ok(changes(first)? > 0)
}

/// The org's activity `id`, or a 404.
async fn find_activity(call: &Call<'_>, org: &str, id: &str) -> Result<Activity, Refusal> {
    call.db
        .activities()
        .get(org, id, call.now)
        .await?
        .ok_or_else(Refusal::not_found)
}

/// What the user made, a comment's text and a URN trimmed, a blank URN as none: a 400 for an
/// empty comment.
///
///   comment " Well said! ", urn " " → comment "Well said!", no URN
///   repost, urn " urn:li:share:7 "  → repost, urn "urn:li:share:7"
fn trim_made_by_hand(made: ByHand) -> Result<ByHand, Refusal> {
    match made {
        ByHand::Comment { text, urn } => {
            let text = text.trim();
            if text.is_empty() {
                return Err(Refusal::bad_request("The comment is empty."));
            }
            Ok(ByHand::Comment {
                text: text.to_string(),
                urn: filled(urn),
            })
        }
        ByHand::Repost { urn } => Ok(ByHand::Repost { urn: filled(urn) }),
        reaction_or_unreaction => Ok(reaction_or_unreaction),
    }
}

/// A notification's texts trimmed, a comment text or profile left empty read as none; a 400 for a
/// URN that names no comment, nobody's name, or an empty reply.
///
///   comment_text "  "        → None
///   by.name " Jane Doe "     → "Jane Doe"
///   by.url " "               → None
///   reply text "   "         → refused: the reply is empty
fn trim_notification(notified: Notified) -> Result<Notified, Refusal> {
    if comment_id_of(&notified.comment_urn).is_none() {
        return Err(Refusal::bad_request(format!(
            "{} names no comment.",
            notified.comment_urn
        )));
    }
    let name = notified.by.name.trim();
    if name.is_empty() {
        return Err(Refusal::bad_request("Who answered has no name."));
    }
    let response = match notified.response {
        Answered::Reply { text, urn } => {
            if comment_id_of(&urn).is_none() {
                return Err(Refusal::bad_request(format!(
                    "The reply's {urn} names no comment."
                )));
            }
            let text = text.trim();
            if text.is_empty() {
                return Err(Refusal::bad_request("The reply is empty."));
            }
            Answered::Reply {
                text: text.to_string(),
                urn,
            }
        }
        reaction @ Answered::Reaction { .. } => reaction,
    };
    Ok(Notified {
        comment_text: notified
            .comment_text
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty()),
        response,
        by: Person {
            name: name.to_string(),
            url: filled(notified.by.url),
        },
        ..notified
    })
}

/// Why recording `made` by hand on an activity changed nothing.
///
/// | made        | already                 | why                                  |
/// | ----------- | ----------------------- | ------------------------------------ |
/// | reaction    | that reaction standing  | it is recorded already               |
/// | unreaction  | no reaction standing    | there is none to take back           |
/// | repost      | reposted already        | a post is reposted once              |
/// | comment     | that comment seen       | it is recorded already               |
fn by_hand_refusal(made: &ByHand) -> &'static str {
    match made {
        ByHand::Reaction { .. } => "This reaction is recorded already.",
        ByHand::Unreaction => "There's no reaction to take back.",
        ByHand::Repost { .. } => "This post is reposted already.",
        ByHand::Comment { .. } => "This comment is recorded already.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_a_comment_and_refuses_an_empty_one() {
        let comment = |text: &str, urn: Option<&str>| ByHand::Comment {
            text: text.to_string(),
            urn: urn.map(str::to_string),
        };

        assert_eq!(
            trim_made_by_hand(comment(" Well said! ", Some(" "))).unwrap(),
            comment("Well said!", None)
        );
        assert_eq!(
            trim_made_by_hand(comment("  ", None)).unwrap_err().status,
            400
        );
        assert_eq!(
            trim_made_by_hand(ByHand::Unreaction).unwrap(),
            ByHand::Unreaction
        );
    }

    // What the table's CHECK on a URN held until 0061, the route's own now.
    #[test]
    fn keeps_a_reposts_urn_trimmed_and_a_blank_one_as_none() {
        let repost = |urn: Option<&str>| ByHand::Repost {
            urn: urn.map(str::to_string),
        };

        assert_eq!(
            trim_made_by_hand(repost(Some(" urn:li:share:7 "))).unwrap(),
            repost(Some("urn:li:share:7"))
        );
        assert_eq!(trim_made_by_hand(repost(Some("  "))).unwrap(), repost(None));
    }
}
