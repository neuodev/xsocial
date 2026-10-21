//! What people did in answer to the user's comments on leads' posts and comments: reacted to one,
//! or replied to it, each a [`Response`] on the comment engagement it answers. The Chrome
//! extension reads them from LinkedIn's notifications ("Jane Doe liked your comment."). The
//! schema is migrations/0046_responses.sql.

use rusqlite::{Connection, OptionalExtension, Row, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::{Database, new_id, now};
use crate::models::engagements::{comment_id_of, fuller, same_comment, same_words};
use crate::models::leads::canonical_url;
use crate::models::proposals::Reaction;
use crate::models::text_enum;

/// What a response is, with what it carries. In JSON, tagged by its part:
///
/// ```json
/// { "part": "reaction", "reaction": "like" }
/// { "part": "reaction", "reaction": null }
/// { "part": "reply", "text": "Thanks, Ahmed!",
///   "urn": "urn:li:comment:(ugcPost:7516386688269733891,7517512688768274432)" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "part", rename_all = "kebab-case")]
pub enum Content {
    /// Reacted to the comment; `None` when LinkedIn does not say how ("Jane Doe and 1 other
    /// reacted to your comment.").
    Reaction { reaction: Option<Reaction> },
    /// Replied to the comment with `text`, perhaps cut short, as the comment `urn` on LinkedIn.
    Reply { text: String, urn: String },
}

impl Content {
    fn part(&self) -> Part {
        match self {
            Self::Reaction { .. } => Part::Reaction,
            Self::Reply { .. } => Part::Reply,
        }
    }

    // Read back from a row's `part`, `reaction`, `text` and `linkedin_urn` columns, which the
    // table's CHECKs keep in step: a reply always has its text and URN.
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        let part: Part = row.get("part")?;
        Ok(match part {
            Part::Reaction => Self::Reaction {
                reaction: row.get("reaction")?,
            },
            Part::Reply => Self::Reply {
                text: row.get("text")?,
                urn: row.get("linkedin_urn")?,
            },
        })
    }
}

// The `part` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Reaction,
    Reply,
}

text_enum!(Part {
    Reaction => "reaction",
    Reply => "reply",
});

/// Who made a response, as the notification names them, with their profile when it links one.
///
/// ```json
/// { "name": "Ahmed Nagib", "url": "https://www.linkedin.com/in/anagib" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub name: String,
    pub url: Option<String>,
}

/// One response, as stored. In JSON, its content's fields sit beside the others:
///
/// ```json
/// { "id": "…", "engagementId": "…", "part": "reaction", "reaction": "like",
///   "by": { "name": "Jane Doe", "url": "https://www.linkedin.com/in/jane-doe" },
///   "byLead": true, "madeAt": 1791000000000, "createdAt": 1791000000500 }
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub id: String,
    /// The user's comment it answers.
    pub engagement_id: String,
    #[serde(flatten)]
    pub content: Content,
    pub by: Person,
    /// Whether the lead made it: their profile is the one `by` links.
    pub by_lead: bool,
    /// About when it was made on LinkedIn, in milliseconds.
    pub made_at: i64,
    pub created_at: i64,
}

impl Response {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            engagement_id: row.get("engagement_id")?,
            content: Content::from_row(row)?,
            by: Person {
                name: row.get("by_name")?,
                url: row.get("by_url")?,
            },
            by_lead: row.get("by_lead")?,
            made_at: row.get("made_at")?,
            created_at: row.get("created_at")?,
        })
    }
}

/// A response to record: what was made, on which engagement, by whom and about when.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub engagement_id: String,
    pub content: Content,
    pub by: Person,
    pub made_at: i64,
}

pub struct Responses<'a> {
    db: &'a Database,
}

impl<'a> Responses<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Records a response, in one transaction; true when it changed something. The notifications
    /// page shows the same ones each time it is opened, so most are known already. A person
    /// reacts once to a comment, as LinkedIn keeps it, and is told by their profile, or by their
    /// name when none is linked; a reply is told by its comment's id (`same_comment`), and a
    /// fuller text of it ([`fuller`]) takes the place of one cut short. `by.url` is stored as
    /// `canonical_url` gives it, or not at all when it is no person's profile.
    ///
    /// | recorded before               | made                         | after                        | changed |
    /// | ----------------------------- | ---------------------------- | ---------------------------- | ------- |
    /// | nothing                       | Jane liked                   | Jane's like                  | yes     |
    /// | Jane's like                   | Jane liked                   | as it was                    | no      |
    /// | Jane's like                   | Jane celebrated              | Jane's celebrate, made then  | yes     |
    /// | Jane's like                   | Jane reacted (not named how) | as it was: never forgotten   | no      |
    /// | Jane's reaction, not named    | Jane liked                   | Jane's like                  | yes     |
    /// | Jane's like                   | John liked                   | both                         | yes     |
    /// | reply "Thanks, Ah…" as u      | reply "Thanks, Ahmed!" as u  | "Thanks, Ahmed!"             | yes     |
    /// | reply "Thanks, Ahmed!" as u   | reply "Thanks, Ah…" as u     | as it was                    | no      |
    /// | reply as u                    | reply as v                   | both                         | yes     |
    ///
    /// Fails, recording nothing, for an unknown engagement, an empty name or an empty reply.
    pub fn record(&self, made: &Made) -> rusqlite::Result<bool> {
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let by_url = made.by.url.as_deref().and_then(canonical_url);
        let changed = match &made.content {
            Content::Reaction { reaction } => {
                record_reaction(&transaction, made, *reaction, by_url.as_deref())?
            }
            Content::Reply { text, urn } => {
                record_reply(&transaction, made, text, urn, by_url.as_deref())?
            }
        };
        transaction.commit()?;
        Ok(changed)
    }

    /// When each lead liked or replied to a comment of the user's on one of its activities, at
    /// or after `since` (milliseconds), as (the lead's id, when), the earliest first. Only the
    /// lead's own responses: told by the profile the notification links, or by the name when it
    /// links none, as the analytics' `Leads::standings` tells them.
    pub fn by_leads_since(&self, since: i64) -> rusqlite::Result<Vec<(String, i64)>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT leads.id, responses.made_at
             FROM responses
             JOIN engagements ON engagements.id = responses.engagement_id
             JOIN activities ON activities.id = engagements.activity_id
             JOIN leads ON leads.id = activities.lead_id
             WHERE engagements.part = 'comment'
                 AND responses.made_at >= ?1
                 AND (
                     responses.by_url = leads.linkedin_url
                     OR (responses.by_url IS NULL AND responses.by_name = leads.name)
                 )
             ORDER BY responses.made_at, responses.rowid",
        )?;
        let rows = statement.query_map([since], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// The responses to what the user did on an activity, the earliest first.
    pub fn for_activity(&self, activity_id: &str) -> rusqlite::Result<Vec<Response>> {
        let connection = self.db.connection();
        // A lead's profile is never NULL, so `IS` is false for a response with none linked.
        let mut statement = connection.prepare(
            "SELECT responses.*, responses.by_url IS leads.linkedin_url AS by_lead
             FROM responses
             JOIN engagements ON engagements.id = responses.engagement_id
             JOIN activities ON activities.id = engagements.activity_id
             JOIN leads ON leads.id = activities.lead_id
             WHERE engagements.activity_id = ?1
             ORDER BY responses.made_at, responses.rowid",
        )?;
        let rows = statement.query_map([activity_id], Response::from_row)?;
        rows.collect()
    }

    /// Gives the reply `urn`, wherever it is recorded, the text its post's page shows
    /// ([`better_text`]), as the Chrome extension reads it there; the activities of the comments
    /// it answers, once each, when that changed one: none for a reply not recorded (one no
    /// notification told of), or one with that text already.
    ///
    /// | recorded, from a notification          | the post's page shows                  | after       |
    /// | -------------------------------------- | -------------------------------------- | ----------- |
    /// | "Thanks! It was plan…"                 | "Thanks! It was planned."              | the page's  |
    /// | "Ahmed Ghait I respect…  You're right" | "Ahmed Ghait\nI respect…\n\nYou're right" | the page's: its lines |
    /// | "Thanks! It was planned."              | "Thanks! It was planned."              | as it was   |
    /// | "Thanks! It was planned."              | "Thanks!"                              | as it was: shorter |
    pub fn complete_reply(&self, urn: &str, text: &str) -> rusqlite::Result<Vec<String>> {
        let Some(comment_id) = comment_id_of(urn) else {
            return Ok(Vec::new());
        };
        let mut connection = self.db.connection();
        let transaction = connection.transaction()?;
        let replies: Vec<(String, String, String, String)> = {
            let mut statement = transaction.prepare(
                "SELECT responses.id, responses.text, responses.linkedin_urn, engagements.activity_id
                 FROM responses JOIN engagements ON engagements.id = responses.engagement_id
                 WHERE responses.part = 'reply'
                   AND responses.linkedin_urn LIKE '%,' || ?1 || ')'",
            )?;
            let rows = statement.query_map([comment_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut activities = Vec::new();
        // LIKE narrows them down; the comment's id and the text decide.
        for (id, recorded, known, activity_id) in replies {
            if !same_comment(&known, urn) || !better_text(&recorded, text) {
                continue;
            }
            transaction.execute(
                "UPDATE responses SET text = ?2 WHERE id = ?1",
                params![id, text],
            )?;
            if !activities.contains(&activity_id) {
                activities.push(activity_id);
            }
        }
        transaction.commit()?;
        Ok(activities)
    }
}

// Whether a reply's text as its post's page shows it, `seen`, should take the place of the one
// recorded from a notification: it says more (`fuller`), or the same words with the line breaks
// the notification drops. The page shows the reply whole, so it is the better of the two.
//
// | recorded               | seen                     | better |
// | ---------------------- | ------------------------ | ------ |
// | "Thanks! It was plan…" | "Thanks! It was planned." | yes   |
// | "Hi Jane  See you"     | "Hi Jane\n\nSee you"     | yes    |
// | "Hi Jane\n\nSee you"   | "Hi Jane\n\nSee you"     | no: the same |
// | "Thanks! It was planned." | "Thanks!"             | no: shorter |
fn better_text(recorded: &str, seen: &str) -> bool {
    fuller(recorded, seen) || (recorded != seen && same_words(recorded, seen))
}

// Records a reaction by the person `made.by`, who is `by_url` when known: in the place of theirs
// when LinkedIn names another one, never forgetting the one named for one it does not name.
fn record_reaction(
    connection: &Connection,
    made: &Made,
    reaction: Option<Reaction>,
    by_url: Option<&str>,
) -> rusqlite::Result<bool> {
    let who = by_url.unwrap_or(&made.by.name);
    let known: Option<(String, Option<Reaction>)> = connection
        .query_row(
            "SELECT id, reaction FROM responses
             WHERE engagement_id = ?1 AND part = 'reaction' AND coalesce(by_url, by_name) = ?2",
            params![made.engagement_id, who],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match known {
        None => insert(connection, made, by_url),
        Some((id, recorded)) if reaction.is_some() && reaction != recorded => {
            connection.execute(
                "UPDATE responses SET reaction = ?2, made_at = ?3 WHERE id = ?1",
                params![id, reaction, made.made_at],
            )?;
            Ok(true)
        }
        Some(_) => Ok(false),
    }
}

// Records a reply as the comment `urn`, unless it is known by its comment's id; then completes
// its text when `text` is fuller.
fn record_reply(
    connection: &Connection,
    made: &Made,
    text: &str,
    urn: &str,
    by_url: Option<&str>,
) -> rusqlite::Result<bool> {
    let mut statement = connection.prepare(
        "SELECT id, text, linkedin_urn FROM responses WHERE engagement_id = ?1 AND part = 'reply'",
    )?;
    let replies: Vec<(String, String, String)> = statement
        .query_map([&made.engagement_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let Some((id, recorded, _)) = replies
        .into_iter()
        .find(|(_, _, known)| same_comment(known, urn))
    else {
        return insert(connection, made, by_url);
    };
    if !fuller(&recorded, text) {
        return Ok(false);
    }
    connection.execute(
        "UPDATE responses SET text = ?2 WHERE id = ?1",
        params![id, text],
    )?;
    Ok(true)
}

// Inserts `made` as a new response, by `by_url` when known.
fn insert(connection: &Connection, made: &Made, by_url: Option<&str>) -> rusqlite::Result<bool> {
    let (reaction, text, urn) = match &made.content {
        Content::Reaction { reaction } => (*reaction, None, None),
        Content::Reply { text, urn } => (None, Some(text.as_str()), Some(urn.as_str())),
    };
    connection.execute(
        "INSERT INTO responses
             (id, engagement_id, part, reaction, text, linkedin_urn, by_name, by_url, made_at,
              created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            new_id(),
            made.engagement_id,
            made.content.part(),
            reaction,
            text,
            urn,
            made.by.name,
            by_url,
            made.made_at,
            now(),
        ],
    )?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::engagements::{ByHand, Source};
    use crate::models::proposals::fixtures::with_post;

    const REPLY: &str = "urn:li:comment:(ugcPost:7516386688269733891,7517512688768274432)";
    // The same reply, its post named by its activity rather than its share.
    const REPLY_ELSEWHERE: &str =
        "urn:li:comment:(activity:7516386700000000000,7517512688768274432)";

    // A lead's post with the user's comment on it: (the activity, the comment's engagement).
    fn commented(db: &Database) -> (String, String) {
        let activity = with_post(db);
        let comment = ByHand::Comment {
            text: "Well said!".to_string(),
            urn: Some("urn:li:comment:(activity:1,2)".to_string()),
        };
        db.engagements()
            .record_by_hand(&activity, &comment, Source::Extension, 1_000)
            .unwrap();
        let engagement = db.engagements().for_activity(&activity).unwrap().remove(0);
        (activity, engagement.id)
    }

    fn person(name: &str, url: Option<&str>) -> Person {
        Person {
            name: name.to_string(),
            url: url.map(str::to_string),
        }
    }

    fn reaction(engagement_id: &str, reaction: Option<Reaction>, by: Person, at: i64) -> Made {
        Made {
            engagement_id: engagement_id.to_string(),
            content: Content::Reaction { reaction },
            by,
            made_at: at,
        }
    }

    fn reply(engagement_id: &str, text: &str, urn: &str) -> Made {
        Made {
            engagement_id: engagement_id.to_string(),
            content: Content::Reply {
                text: text.to_string(),
                urn: urn.to_string(),
            },
            by: person("Jane Doe", None),
            made_at: 2_000,
        }
    }

    #[test]
    fn tells_when_each_lead_itself_responded_to_a_comment() {
        let db = Database::open_in_memory().unwrap();
        let (activity, comment) = commented(&db);
        let (lead_id, profile): (String, String) = db
            .connection()
            .query_row(
                "SELECT leads.id, leads.linkedin_url FROM activities
                 JOIN leads ON leads.id = activities.lead_id WHERE activities.id = ?1",
                [&activity],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        // The lead liked the comment at 1,500 ms; someone else did at 1,600 ms.
        db.responses()
            .record(&reaction(
                &comment,
                None,
                person("Jane", Some(&profile)),
                1_500,
            ))
            .unwrap();
        let someone = person("Sam", Some("https://www.linkedin.com/in/sam"));
        db.responses()
            .record(&reaction(&comment, None, someone, 1_600))
            .unwrap();

        assert_eq!(
            db.responses().by_leads_since(0).unwrap(),
            [(lead_id, 1_500)]
        );
        assert!(db.responses().by_leads_since(1_501).unwrap().is_empty());
    }

    // The reactions on an activity: (who, how).
    fn reactions(db: &Database, activity: &str) -> Vec<(String, Option<Reaction>)> {
        db.responses()
            .for_activity(activity)
            .unwrap()
            .into_iter()
            .filter_map(|response| match response.content {
                Content::Reaction { reaction } => Some((response.by.name, reaction)),
                Content::Reply { .. } => None,
            })
            .collect()
    }

    #[test]
    fn keeps_one_reaction_per_person_the_last_named() {
        let db = Database::open_in_memory().unwrap();
        let (activity, comment) = commented(&db);
        let jane = || person("Jane Doe", Some("linkedin.com/in/jane-doe/"));
        let responses = db.responses();

        assert!(
            responses
                .record(&reaction(&comment, None, jane(), 2_000))
                .unwrap()
        );
        assert!(
            responses
                .record(&reaction(&comment, Some(Reaction::Like), jane(), 3_000))
                .unwrap()
        );
        assert!(
            !responses
                .record(&reaction(&comment, Some(Reaction::Like), jane(), 3_000))
                .unwrap()
        );
        assert!(
            !responses
                .record(&reaction(&comment, None, jane(), 4_000))
                .unwrap()
        );
        assert!(
            responses
                .record(&reaction(
                    &comment,
                    Some(Reaction::Celebrate),
                    jane(),
                    5_000
                ))
                .unwrap()
        );
        // Another person, known by name only, reacts beside her.
        assert!(
            responses
                .record(&reaction(&comment, None, person("John Roe", None), 6_000))
                .unwrap()
        );

        assert_eq!(
            reactions(&db, &activity),
            vec![
                ("Jane Doe".to_string(), Some(Reaction::Celebrate)),
                ("John Roe".to_string(), None),
            ]
        );
        let stored = responses.for_activity(&activity).unwrap().remove(0);
        assert_eq!(
            (stored.by.url.as_deref(), stored.made_at),
            (Some("https://www.linkedin.com/in/jane-doe"), 5_000)
        );
    }

    #[test]
    fn records_a_reply_once_by_its_comments_id_completing_its_text() {
        let db = Database::open_in_memory().unwrap();
        let (activity, comment) = commented(&db);
        let responses = db.responses();

        assert!(
            responses
                .record(&reply(&comment, "Thanks, Ah…", REPLY))
                .unwrap()
        );
        assert!(
            responses
                .record(&reply(&comment, "Thanks, Ahmed!", REPLY_ELSEWHERE))
                .unwrap()
        );
        assert!(
            !responses
                .record(&reply(&comment, "Thanks, Ah…", REPLY))
                .unwrap()
        );
        assert!(
            responses
                .record(&reply(
                    &comment,
                    "One more thing",
                    "urn:li:comment:(ugcPost:7516386688269733891,7517512688768274433)"
                ))
                .unwrap()
        );

        let texts: Vec<Content> = responses
            .for_activity(&activity)
            .unwrap()
            .into_iter()
            .map(|response| response.content)
            .collect();
        assert_eq!(
            texts,
            vec![
                Content::Reply {
                    text: "Thanks, Ahmed!".to_string(),
                    urn: REPLY.to_string(),
                },
                Content::Reply {
                    text: "One more thing".to_string(),
                    urn: "urn:li:comment:(ugcPost:7516386688269733891,7517512688768274433)"
                        .to_string(),
                },
            ]
        );
    }

    #[test]
    fn tells_a_response_by_the_lead() {
        let db = Database::open_in_memory().unwrap();
        let (activity, comment) = commented(&db);
        let lead: String = db
            .connection()
            .query_row(
                "SELECT leads.linkedin_url FROM leads
                 JOIN activities ON activities.lead_id = leads.id WHERE activities.id = ?1",
                [&activity],
                |row| row.get(0),
            )
            .unwrap();
        // The lead's profile as a notification may link it: its slug in another case, with a
        // trailing slash and a query, e.g. ".../in/JANE-…/?miniProfileUrn=x".
        let (profiles, slug) = lead.split_once("/in/").unwrap();
        let linked = format!("{profiles}/in/{}/?miniProfileUrn=x", slug.to_uppercase());

        let made = [
            reaction(&comment, None, person("The lead", Some(&linked)), 2_000),
            reaction(&comment, None, person("Someone", None), 3_000),
            reaction(
                &comment,
                None,
                person("Another", Some("https://www.linkedin.com/in/another")),
                4_000,
            ),
        ];
        for response in &made {
            db.responses().record(response).unwrap();
        }

        let by_lead: Vec<bool> = db
            .responses()
            .for_activity(&activity)
            .unwrap()
            .iter()
            .map(|response| response.by_lead)
            .collect();
        assert_eq!(by_lead, vec![true, false, false]);
    }

    // Mina's reply, as her notification showed it on one line, then as the post's page shows it,
    // its lines kept and its post named by its activity: the page's text takes its place, once.
    #[test]
    fn completes_a_reply_with_the_text_its_posts_page_shows() {
        let db = Database::open_in_memory().unwrap();
        let (activity, comment) = commented(&db);
        let notified = "Ahmed Ghait I respect your perspective.  You're right.";
        let shown = "Ahmed Ghait\nI respect your perspective.\n\nYou're right.";
        db.responses()
            .record(&reply(&comment, notified, REPLY))
            .unwrap();

        let completed = db
            .responses()
            .complete_reply(REPLY_ELSEWHERE, shown)
            .unwrap();
        let again = db.responses().complete_reply(REPLY, shown).unwrap();
        let shorter = db.responses().complete_reply(REPLY, "Ahmed Ghait").unwrap();
        let unknown = db
            .responses()
            .complete_reply("urn:li:comment:(activity:1,3)", "Hi")
            .unwrap();

        assert_eq!(completed, std::slice::from_ref(&activity));
        assert!(again.is_empty() && shorter.is_empty() && unknown.is_empty());
        let text = match &db.responses().for_activity(&activity).unwrap()[0].content {
            Content::Reply { text, .. } => text.clone(),
            Content::Reaction { .. } => panic!("recorded a reply"),
        };
        assert_eq!(text, shown);
    }

    #[test]
    fn deletes_the_responses_with_their_engagement() {
        let db = Database::open_in_memory().unwrap();
        let (activity, comment) = commented(&db);
        db.responses()
            .record(&reply(&comment, "Thanks!", REPLY))
            .unwrap();

        assert!(db.engagements().delete(&comment).unwrap());

        assert!(db.responses().for_activity(&activity).unwrap().is_empty());
    }

    #[test]
    fn records_nothing_for_an_unknown_engagement() {
        let db = Database::open_in_memory().unwrap();

        let recorded = db.responses().record(&reply("nope", "Thanks!", REPLY));

        assert!(recorded.is_err());
    }
}
