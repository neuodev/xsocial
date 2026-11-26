//! Reads how each of an org's leads and its owner (`leads.owner_id`) stand, as core's stage rule
//! takes it (`xsocial_core::stages::relationship::Relationship`), in two queries whatever the
//! number of leads: one row per lead for what holds now (archived, the owner's connection, the
//! marks), and one row per event between the two (the owner's engagements on the lead's
//! activities; the lead's replies and reactions to the owner's comments, and its views of the
//! owner's profile).
//!
//! A lead's reply or reaction counts as theirs when the response's profile is the lead's, or,
//! with none linked, its name is: as the analytics matches them (models/leads.rs, `standings`).
//! Another member's engagements, connection and profile views never count.

use std::collections::HashMap;

use serde::Deserialize;
use worker::D1Type;
use xsocial_core::engagements::Part;
use xsocial_core::ids::{LeadId, OrgId};
use xsocial_core::stages::connection::ConnectionState;
use xsocial_core::stages::mark::Mark;
use xsocial_core::stages::relationship::{
    Connection, Engagement, Relationship, Signal, SignalKind,
};

use crate::models::{Db, json};

/// The queries reading the leads' relationships, reached as `db.relationships()`.
pub struct Relationships<'a> {
    pub(in crate::models) db: &'a Db,
}

/// Which of the org's leads to read: some, by id, or every one on the list or archived. Removed
/// leads are never read: they have no stage to keep.
pub enum LeadSelection<'a> {
    Picked(&'a [LeadId]),
    All,
}

/// One lead's relationship with its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadRelationship {
    pub lead_id: LeadId,
    pub relationship: Relationship,
}

/// A lead as the first query reads it: what holds between it and its owner now.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StandingRow {
    lead_id: LeadId,
    /// 1 when the lead is archived, 0 when not.
    archived: i64,
    /// The owner's connection with the lead; null when never read.
    connection_state: Option<ConnectionState>,
    connection_since: Option<i64>,
    /// 1 when a member marked it so, 0 when not.
    messaged: i64,
    converted: i64,
}

/// An event between a lead and its owner, as the second query reads it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventRow {
    lead_id: LeadId,
    kind: EventKind,
    /// When it happened, in milliseconds.
    at: i64,
}

/// What kind of event a row is, by who did it and what: "owner-comment", "lead-reply", …
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum EventKind {
    OwnerComment,
    OwnerReaction,
    OwnerRepost,
    LeadReply,
    LeadReaction,
    LeadView,
}

/// The leads `selection` names, as [`LeadSelection`] binds them: their ids as a JSON array, or
/// null for every lead.
const PICKED_LEADS: &str = "?2 IS NULL OR leads.id IN (SELECT value FROM json_each(?2))";

impl Relationships<'_> {
    /// Reads the relationship of each lead of `org` in `selection`, in no order. A picked lead
    /// that is removed, or not the org's, is left out.
    pub async fn read_relationships(
        &self,
        org: &OrgId,
        selection: &LeadSelection<'_>,
    ) -> worker::Result<Vec<LeadRelationship>> {
        let picked_ids = match selection {
            LeadSelection::Picked(lead_ids) => Some(json(lead_ids)?),
            LeadSelection::All => None,
        };
        let picked = picked_ids.as_deref().map_or(D1Type::Null, D1Type::Text);
        let values = [D1Type::Text(org.as_str()), picked];
        let standing_rows: Vec<StandingRow> = self
            .db
            .statement(&read_standings_sql(), &values)?
            .all()
            .await?
            .results()?;
        let event_rows: Vec<EventRow> = self
            .db
            .statement(&read_events_sql(), &values)?
            .all()
            .await?
            .results()?;
        Ok(assemble_relationships(standing_rows, event_rows))
    }
}

// Writes the query reading, for each picked lead, whether it is archived, its owner's connection
// and its marks.
fn read_standings_sql() -> String {
    format!(
        "SELECT leads.id AS leadId, leads.archived_at IS NOT NULL AS archived,
                connections.state AS connectionState, connections.since AS connectionSince,
                EXISTS (SELECT 1 FROM marks
                        WHERE marks.org_id = leads.org_id AND marks.lead_id = leads.id
                          AND marks.mark = 'messaged') AS messaged,
                EXISTS (SELECT 1 FROM marks
                        WHERE marks.org_id = leads.org_id AND marks.lead_id = leads.id
                          AND marks.mark = 'converted') AS converted
         FROM leads
         LEFT JOIN connections ON connections.org_id = leads.org_id
                              AND connections.lead_id = leads.id
                              AND connections.member_id = leads.owner_id
         WHERE leads.org_id = ?1 AND leads.removed_at IS NULL AND ({PICKED_LEADS})"
    )
}

// Writes the query reading every event between each picked lead and its owner, one row each.
// The replies and the reactions are read apart, each by its own part, so each uses its index
// (`responses_reply`, `responses_reaction`). A reaction taken back is no engagement.
fn read_events_sql() -> String {
    format!(
        "WITH picked AS (
             SELECT leads.id, leads.owner_id, leads.linkedin_url, leads.name FROM leads
             WHERE leads.org_id = ?1 AND leads.removed_at IS NULL AND ({PICKED_LEADS})),
         owner_comments AS (
             SELECT picked.id AS lead_id, picked.linkedin_url, picked.name,
                    engagements.id AS engagement_id
             FROM picked
             JOIN activities ON activities.lead_id = picked.id
             JOIN engagements ON engagements.activity_id = activities.id
                             AND engagements.member_id = picked.owner_id
                             AND engagements.part = 'comment')
         SELECT picked.id AS leadId, 'owner-' || engagements.part AS kind,
                engagements.made_at AS at
         FROM picked
         JOIN activities ON activities.lead_id = picked.id
         JOIN engagements ON engagements.activity_id = activities.id
                         AND engagements.member_id = picked.owner_id
         WHERE engagements.undone_at IS NULL
         UNION ALL
         SELECT owner_comments.lead_id, 'lead-reply', responses.made_at
         FROM owner_comments
         JOIN responses ON responses.engagement_id = owner_comments.engagement_id
                       AND responses.part = 'reply'
         WHERE responses.by_url = owner_comments.linkedin_url
            OR (responses.by_url IS NULL AND responses.by_name = owner_comments.name)
         UNION ALL
         SELECT owner_comments.lead_id, 'lead-reaction', responses.made_at
         FROM owner_comments
         JOIN responses ON responses.engagement_id = owner_comments.engagement_id
                       AND responses.part = 'reaction'
         WHERE responses.by_url = owner_comments.linkedin_url
            OR (responses.by_url IS NULL AND responses.by_name = owner_comments.name)
         UNION ALL
         SELECT picked.id, 'lead-view', profile_views.viewed_at
         FROM picked
         JOIN profile_views ON profile_views.member_id = picked.owner_id
                           AND profile_views.lead_id = picked.id"
    )
}

/// Assembles each lead's relationship from its standing row and its events, which may come in
/// any order. An event of a lead with no standing row is left out.
///
/// For example, Sara's standing row (not archived, invited since day 3, no marks) and her
/// events (an owner comment on day 1, a lead reply on day 2) make one relationship: invited
/// since day 3, one engagement (a comment, day 1), one signal (a reply, day 2).
fn assemble_relationships(
    standing_rows: Vec<StandingRow>,
    event_rows: Vec<EventRow>,
) -> Vec<LeadRelationship> {
    let mut relationship_by_lead: HashMap<LeadId, Relationship> = standing_rows
        .into_iter()
        .map(|row| (row.lead_id.clone(), make_relationship(&row)))
        .collect();
    for event in event_rows {
        let Some(relationship) = relationship_by_lead.get_mut(&event.lead_id) else {
            continue;
        };
        add_event(relationship, event.kind, event.at);
    }
    relationship_by_lead
        .into_iter()
        .map(|(lead_id, relationship)| LeadRelationship {
            lead_id,
            relationship,
        })
        .collect()
}

// Makes a lead's relationship from its standing row, with no events yet. A connection with no
// time it began is left out: the two columns come from the same row, so it never happens.
fn make_relationship(row: &StandingRow) -> Relationship {
    let connection = row
        .connection_state
        .zip(row.connection_since)
        .map(|(state, since)| Connection { state, since });
    let marks = [
        (row.messaged, Mark::Messaged),
        (row.converted, Mark::Converted),
    ]
    .into_iter()
    .filter(|(marked, _)| *marked == 1)
    .map(|(_, mark)| mark)
    .collect();
    Relationship {
        archived: row.archived == 1,
        marks,
        connection,
        ..Relationship::default()
    }
}

// Adds one event at `at` to the relationship: an owner's engagement or a lead's signal.
fn add_event(relationship: &mut Relationship, kind: EventKind, at: i64) {
    let add_engagement = |relationship: &mut Relationship, part: Part| {
        relationship.engagements.push(Engagement { part, at });
    };
    let add_signal = |relationship: &mut Relationship, signal_kind: SignalKind| {
        relationship.signals.push(Signal {
            kind: signal_kind,
            at,
        });
    };
    match kind {
        EventKind::OwnerComment => add_engagement(relationship, Part::Comment),
        EventKind::OwnerReaction => add_engagement(relationship, Part::Reaction),
        EventKind::OwnerRepost => add_engagement(relationship, Part::Repost),
        EventKind::LeadReply => add_signal(relationship, SignalKind::Reply),
        EventKind::LeadReaction => add_signal(relationship, SignalKind::Reaction),
        EventKind::LeadView => add_signal(relationship, SignalKind::View),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_lead(id: &str) -> LeadId {
        LeadId::parse(id).unwrap()
    }

    fn make_standing_row(id: &str) -> StandingRow {
        StandingRow {
            lead_id: parse_lead(id),
            archived: 0,
            connection_state: None,
            connection_since: None,
            messaged: 0,
            converted: 0,
        }
    }

    fn make_event_row(id: &str, kind: EventKind, at: i64) -> EventRow {
        EventRow {
            lead_id: parse_lead(id),
            kind,
            at,
        }
    }

    #[test]
    fn assembles_each_lead_s_standing_and_events_into_its_relationship() {
        let sara = StandingRow {
            connection_state: Some(ConnectionState::Invited),
            connection_since: Some(3),
            converted: 1,
            ..make_standing_row("sara")
        };
        let events = vec![
            make_event_row("sara", EventKind::LeadReply, 2),
            make_event_row("sara", EventKind::OwnerComment, 1),
            make_event_row("sara", EventKind::OwnerReaction, 4),
            make_event_row("sara", EventKind::LeadView, 5),
        ];

        let relationships = assemble_relationships(vec![sara], events);

        assert_eq!(
            relationships,
            [LeadRelationship {
                lead_id: parse_lead("sara"),
                relationship: Relationship {
                    archived: false,
                    marks: vec![Mark::Converted],
                    connection: Some(Connection {
                        state: ConnectionState::Invited,
                        since: 3,
                    }),
                    signals: vec![
                        Signal {
                            kind: SignalKind::Reply,
                            at: 2
                        },
                        Signal {
                            kind: SignalKind::View,
                            at: 5
                        },
                    ],
                    engagements: vec![
                        Engagement {
                            part: Part::Comment,
                            at: 1
                        },
                        Engagement {
                            part: Part::Reaction,
                            at: 4
                        },
                    ],
                },
            }]
        );
    }

    #[test]
    fn leaves_out_the_events_of_a_lead_not_read() {
        let events = vec![make_event_row("removed", EventKind::OwnerComment, 1)];

        let relationships = assemble_relationships(vec![make_standing_row("omar")], events);

        assert_eq!(
            relationships,
            [LeadRelationship {
                lead_id: parse_lead("omar"),
                relationship: Relationship::default(),
            }]
        );
    }

    #[test]
    fn reads_each_event_kind_from_its_text() {
        let event_kinds: Vec<EventKind> = [
            "owner-comment",
            "owner-reaction",
            "owner-repost",
            "lead-reply",
            "lead-reaction",
            "lead-view",
        ]
        .into_iter()
        .map(|text| serde_json::from_value(text.into()).unwrap())
        .collect();

        assert_eq!(
            event_kinds,
            [
                EventKind::OwnerComment,
                EventKind::OwnerReaction,
                EventKind::OwnerRepost,
                EventKind::LeadReply,
                EventKind::LeadReaction,
                EventKind::LeadView,
            ]
        );
    }
}
