//! A member's local database moving into an org: the import ([`Import`]), how far each table got,
//! the local rows that did not land under their own id (`import_ids`), and the statements that
//! land each table's rows. See migrations/0011_imports.sql, and src/imports.rs for the protocol.
//!
//! Every row lands with `INSERT … SELECT … FROM json_each(?3) WHERE true ON CONFLICT DO
//! NOTHING`: a whole chunk in one statement, and a row already there (sent again, or the org's
//! under the same natural key) changing nothing. Before that, src/imports.rs points each row at
//! the org's rows it relies on, and maps those the org has already ([`natural`]).
//!
//! Each statement binds the org as `?1`, the importer as `?2`, and the rows as a JSON array as
//! `?3` (in [`xsocial_core::imports`]'s shapes, their ids and the ids they point at already the
//! org's): every row keeps its own times. D1 refuses a statement bound with more values than it
//! names, so each names `?3`, the highest.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::imports::Table;

use super::{Db, json, ms};

pub struct Imports<'a> {
    pub(super) db: &'a Db,
}

/// An import, with how far each table got.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Import {
    pub id: String,
    pub device: String,
    /// `importing`, or `done` once verified.
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub finished_at: Option<i64>,
    pub tables: Vec<Progress>,
}

/// How far an import got with one table: the desktop's cursor in it, and the rows it sent.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub name: Table,
    pub last: String,
    pub sent: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    device: String,
    status: String,
    created_at: i64,
    updated_at: i64,
    finished_at: Option<i64>,
}

/// A local row's landing, as `import_ids` keeps it: under the org's id `remote`, or not at all,
/// for `reason`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Landed {
    pub local: String,
    pub remote: Option<String>,
    pub reason: Option<String>,
}

/// A local row the org has under another id: the local id, and the org's.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Pair {
    pub local: String,
    pub remote: String,
}

/// The table `table`'s rows land in, told by their `id`; `None` for transcripts, which go to
/// R2, and the member's files, told by their name.
pub fn api_table(table: Table) -> Option<&'static str> {
    Some(match table {
        Table::Leads => "leads",
        Table::Blocklist => "blacklist",
        Table::Tags => "tags",
        Table::Notes => "notes",
        Table::Runs => "runs",
        Table::Scrapes => "scrapes",
        Table::Usage => "usage",
        Table::Researches => "researches",
        Table::Activities => "activities",
        Table::ActivityTags => "activity_tags",
        Table::Proposals => "proposals",
        Table::Choices => "choices",
        Table::Engagements => "engagements",
        Table::Schedules => "schedules",
        Table::Responses => "responses",
        Table::ProfileViews => "profile_views",
        Table::Refs => "refs",
        Table::Chats => "chats",
        Table::Messages => "messages",
        Table::MessageImages => "message_images",
        Table::Links => "links",
        Table::Transcripts | Table::Files => return None,
    })
}

/// The statement finding which of the rows (`?3`) the org (`?1`) has already under another id,
/// by the natural key the API keeps them unique by, as [`Pair`]s; `None` for a table kept unique
/// by its id alone. The importer is `?2`: their engagements, schedules and responses are theirs.
///
/// | table       | the same as the org's                                       |
/// | ----------- | ----------------------------------------------------------- |
/// | leads       | lead of the same profile                                    |
/// | blocklist   | blacklisted profile                                         |
/// | tags        | tag of the same name, whatever its case                     |
/// | activities  | activity of the same lead, kind and LinkedIn id             |
/// | proposals   | proposal for the same activity                              |
/// | choices     | choice of the same proposal at the same position            |
/// | engagements | the importer's standing reaction, or repost, on the activity |
/// | schedules   | the importer's part of the proposal still to go out         |
/// | responses   | reply with the same URN, or reaction by the same person     |
/// | refs        | ref of the same post                                        |
/// | links       | the importer's link to the same address                     |
pub fn natural(table: Table) -> Option<&'static str> {
    Some(match table {
        Table::Leads => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN leads AS x ON x.org_id = ?1 AND x.linkedin_url = r.value ->> 'linkedinUrl'
             WHERE x.id <> r.value ->> 'id'"
        }
        Table::Blocklist => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN blacklist AS x ON x.org_id = ?1 AND x.linkedin_url = r.value ->> 'linkedinUrl'
             WHERE x.id <> r.value ->> 'id'"
        }
        Table::Tags => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN tags AS x ON x.org_id = ?1 AND x.name = r.value ->> 'name'
             WHERE x.id <> r.value ->> 'id'"
        }
        Table::Activities => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN activities AS x ON x.lead_id = r.value ->> 'leadId'
                 AND x.kind = r.value ->> 'kind' AND x.external_id = r.value ->> 'externalId'
             WHERE x.org_id = ?1 AND x.id <> r.value ->> 'id'"
        }
        Table::Proposals => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN proposals AS x ON x.activity_id = r.value ->> 'activityId'
             WHERE x.org_id = ?1 AND x.id <> r.value ->> 'id'"
        }
        Table::Choices => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN choices AS x ON x.proposal_id = r.value ->> 'proposalId'
                 AND x.position = r.value ->> 'position'
             WHERE x.org_id = ?1 AND x.id <> r.value ->> 'id'"
        }
        Table::Engagements => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN engagements AS x ON x.activity_id = r.value ->> 'activityId'
                 AND x.member_id = ?2 AND x.part = r.value ->> 'part'
                 AND ((x.part = 'reaction' AND x.undone_at IS NULL
                       AND r.value ->> 'undoneAt' IS NULL)
                      OR x.part = 'repost')
             WHERE x.org_id = ?1 AND x.id <> r.value ->> 'id'"
        }
        Table::Schedules => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN schedules AS x ON x.proposal_id = r.value ->> 'proposalId'
                 AND x.part = r.value ->> 'part'
                 AND x.status IN ('scheduled', 'sending')
                 AND r.value ->> 'status' IN ('scheduled', 'sending')
             WHERE x.org_id = ?1 AND x.id <> r.value ->> 'id'"
        }
        Table::Responses => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN responses AS x ON x.engagement_id = r.value ->> 'engagementId'
                 AND x.part = r.value ->> 'part'
                 AND ((x.part = 'reply' AND x.linkedin_urn = r.value ->> 'linkedinUrn')
                      OR (x.part = 'reaction' AND coalesce(x.by_url, x.by_name)
                          = coalesce(r.value ->> 'byUrl', r.value ->> 'byName')))
             WHERE x.org_id = ?1 AND x.id <> r.value ->> 'id'"
        }
        Table::Refs => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN refs AS x ON x.org_id = ?1 AND x.urn = r.value ->> 'urn'
             WHERE x.id <> r.value ->> 'id'"
        }
        Table::Links => {
            "SELECT r.value ->> 'id' AS local, x.id AS remote FROM json_each(?3) AS r
             JOIN links AS x ON x.org_id = ?1 AND x.member_id = ?2
                 AND x.url = r.value ->> 'url'
             WHERE x.id <> r.value ->> 'id'"
        }
        Table::Notes
        | Table::Runs
        | Table::Scrapes
        | Table::Usage
        | Table::Researches
        | Table::ActivityTags
        | Table::Transcripts
        | Table::ProfileViews
        | Table::Chats
        | Table::Messages
        | Table::MessageImages
        | Table::Files => return None,
    })
}

/// The statement landing the rows of `table`; `None` for transcripts, which go to R2. What only
/// the org has is filled in: the org, and the importer as each row's owner, member or author
/// (`owner_id`, `member_id`, `started_by`, `created_by`, `saved_by`). A lead or note is last
/// changed when it was made; a run's lease ran out when it finished. A chat's session is on the
/// device the import comes from (`sessionDevice`, which src/imports.rs adds), a link's saved
/// page is named by its id (which may be the org's own, not the local one), and a file's size
/// and time are as src/imports.rs read and received it (`bytes`, `updatedAt`); the bytes of an
/// image, a saved page and a file are in R2, not here.
pub fn insert(table: Table) -> Option<&'static str> {
    Some(match table {
        Table::Leads => {
            "INSERT INTO leads (id, org_id, owner_id, linkedin_url, name, picture_url, headline,
                                location, looked_up_at, created_at, updated_at, removed_at)
             SELECT value ->> 'id', ?1, ?2, value ->> 'linkedinUrl', value ->> 'name',
                    value ->> 'pictureUrl', value ->> 'headline', value ->> 'location',
                    value ->> 'lookedUpAt', value ->> 'createdAt', value ->> 'createdAt',
                    value ->> 'removedAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Blocklist => {
            "INSERT INTO blacklist (id, org_id, linkedin_url, created_by, created_at)
             SELECT value ->> 'id', ?1, value ->> 'linkedinUrl', ?2, value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Tags => {
            "INSERT INTO tags (id, org_id, name, description, priority, created_at, updated_at)
             SELECT value ->> 'id', ?1, value ->> 'name', value ->> 'description',
                    value ->> 'priority', value ->> 'createdAt', value ->> 'updatedAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Notes => {
            "INSERT INTO notes (id, org_id, lead_id, member_id, text, created_at, updated_at)
             SELECT value ->> 'id', ?1, value ->> 'leadId', ?2, value ->> 'text',
                    value ->> 'createdAt', value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Runs => {
            // Last heard from, and held until, as it finished, or as it started for one the
            // device left running: such a run is past its lease at once, and the next read ends
            // it at its start (models/runs.rs, `end_expired`). Without `heard_at` it ended with
            // no finish, which the table refuses, failing every read of the runs.
            "INSERT INTO runs (id, org_id, started_by, trigger, slot, status, planned,
                               planned_tiers, started_at, heard_at, lease_until, finished_at)
             SELECT value ->> 'id', ?1, ?2, value ->> 'trigger', value ->> 'slot',
                    value ->> 'status', value ->> 'planned',
                    CASE WHEN value ->> 'plannedTiers' IS NULL THEN NULL
                         ELSE value -> 'plannedTiers' END,
                    value ->> 'startedAt',
                    coalesce(value ->> 'finishedAt', value ->> 'startedAt'),
                    coalesce(value ->> 'finishedAt', value ->> 'startedAt'),
                    value ->> 'finishedAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Scrapes => {
            "INSERT INTO scrapes (id, org_id, run_id, lead_id, source, status, apify_run_id,
                                  found, added, error, cost_usd, tier, started_at, finished_at)
             SELECT value ->> 'id', ?1, value ->> 'runId', value ->> 'leadId',
                    value ->> 'source', value ->> 'status', value ->> 'apifyRunId',
                    value ->> 'found', value ->> 'added', value ->> 'error',
                    value ->> 'costUsd', value ->> 'tier', value ->> 'startedAt',
                    value ->> 'finishedAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Usage => {
            "INSERT INTO usage (id, org_id, run_id, source, leads, active, budget, returned,
                                cost_usd, created_at)
             SELECT value ->> 'id', ?1, value ->> 'runId', value ->> 'source',
                    value ->> 'leads', value ->> 'active', value ->> 'budget',
                    value ->> 'returned', value ->> 'costUsd', value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Researches => {
            "INSERT INTO researches (id, org_id, member_id, profile_url, details, posts,
                                     comments, returned, cost_usd, created_at)
             SELECT value ->> 'id', ?1, ?2, value ->> 'profileUrl', value ->> 'details',
                    value ->> 'posts', value ->> 'comments', value ->> 'returned',
                    value ->> 'costUsd', value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Activities => {
            "INSERT INTO activities (id, org_id, lead_id, scrape_id, kind, external_id, url,
                                     text, occurred_at, target_url, target_text, target_author,
                                     target_author_picture, target_author_url, share_id,
                                     thread_id, counted_at, reaction_count, comment_count,
                                     share_count, like_count, celebrate_count, support_count,
                                     love_count, insightful_count, funny_count, summary,
                                     importance, settled_at, snoozed_until, media, created_at)
             SELECT value ->> 'id', ?1, value ->> 'leadId', value ->> 'scrapeId',
                    value ->> 'kind', value ->> 'externalId', value ->> 'url', value ->> 'text',
                    value ->> 'occurredAt', value ->> 'targetUrl', value ->> 'targetText',
                    value ->> 'targetAuthor', value ->> 'targetAuthorPicture',
                    value ->> 'targetAuthorUrl', value ->> 'shareId', value ->> 'threadId',
                    value ->> 'countedAt', value ->> 'reactionCount', value ->> 'commentCount',
                    value ->> 'shareCount', value ->> 'likeCount', value ->> 'celebrateCount',
                    value ->> 'supportCount', value ->> 'loveCount',
                    value ->> 'insightfulCount', value ->> 'funnyCount', value ->> 'summary',
                    value ->> 'importance', value ->> 'settledAt', value ->> 'snoozedUntil',
                    value -> 'media', value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::ActivityTags => {
            "INSERT INTO activity_tags (org_id, activity_id, tag_id)
             SELECT ?1, value ->> 'activityId', value ->> 'tagId'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Proposals => {
            "INSERT INTO proposals (id, org_id, activity_id, kind, status, error,
                                    suggested_reaction, suggested_action, suggestion_reason,
                                    created_at, updated_at)
             SELECT value ->> 'id', ?1, value ->> 'activityId', value ->> 'kind',
                    value ->> 'status', value ->> 'error', value ->> 'suggestedReaction',
                    value ->> 'suggestedAction', value ->> 'suggestionReason',
                    value ->> 'createdAt', value ->> 'updatedAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Choices => {
            "INSERT INTO choices (id, org_id, proposal_id, position, text, reason, pick)
             SELECT value ->> 'id', ?1, value ->> 'proposalId', value ->> 'position',
                    value ->> 'text', value ->> 'reason', value ->> 'pick'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Engagements => {
            "INSERT INTO engagements (id, org_id, member_id, activity_id, part, reaction, text,
                                      linkedin_urn, source, made_at, undone_at, created_at)
             SELECT value ->> 'id', ?1, ?2, value ->> 'activityId', value ->> 'part',
                    value ->> 'reaction', value ->> 'text', value ->> 'linkedinUrn',
                    value ->> 'source', value ->> 'madeAt', value ->> 'undoneAt',
                    value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Schedules => {
            "INSERT INTO schedules (id, org_id, member_id, proposal_id, part, reaction, text,
                                    due_at, status, engagement_id, error, created_at,
                                    updated_at)
             SELECT value ->> 'id', ?1, ?2, value ->> 'proposalId', value ->> 'part',
                    value ->> 'reaction', value ->> 'text', value ->> 'dueAt',
                    value ->> 'status', value ->> 'engagementId', value ->> 'error',
                    value ->> 'createdAt', value ->> 'updatedAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Responses => {
            "INSERT INTO responses (id, org_id, engagement_id, part, reaction, text,
                                    linkedin_urn, by_name, by_url, made_at, created_at)
             SELECT value ->> 'id', ?1, value ->> 'engagementId', value ->> 'part',
                    value ->> 'reaction', value ->> 'text', value ->> 'linkedinUrn',
                    value ->> 'byName', value ->> 'byUrl', value ->> 'madeAt',
                    value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::ProfileViews => {
            "INSERT INTO profile_views (id, org_id, member_id, lead_id, viewed_at, precision,
                                        headline, created_at)
             SELECT value ->> 'id', ?1, ?2, value ->> 'leadId', value ->> 'viewedAt',
                    value ->> 'precision', value ->> 'headline', value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Refs => {
            "INSERT INTO refs (id, org_id, saved_by, kind, urn, url, author_name, author_url,
                               author_picture_url, author_headline, context, text, media,
                               reactions, comments, reposts, posted_at, precision, page_url,
                               note, created_at, updated_at)
             SELECT value ->> 'id', ?1, ?2, 'linkedin-post', value ->> 'urn', value ->> 'url',
                    value ->> 'authorName', value ->> 'authorUrl', value ->> 'authorPictureUrl',
                    value ->> 'authorHeadline', value ->> 'context', value ->> 'text',
                    value -> 'media', value ->> 'reactions', value ->> 'comments',
                    value ->> 'reposts', value ->> 'postedAt', value ->> 'precision',
                    value ->> 'pageUrl', value ->> 'note', value ->> 'createdAt',
                    value ->> 'updatedAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Chats => {
            "INSERT INTO chats (id, org_id, member_id, title, session_id, session_device,
                               created_at, updated_at)
             SELECT value ->> 'id', ?1, ?2, value ->> 'title', value ->> 'sessionId',
                    CASE WHEN value ->> 'sessionId' IS NULL THEN NULL
                         ELSE value ->> 'sessionDevice' END,
                    value ->> 'createdAt', value ->> 'updatedAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Messages => {
            "INSERT INTO messages (id, org_id, chat_id, role, text, tool_input, tool_status,
                                  tool_output, proposal_id, page_title, page_url, created_at)
             SELECT value ->> 'id', ?1, value ->> 'chatId', value ->> 'role', value ->> 'text',
                    CASE WHEN value ->> 'toolInput' IS NULL THEN NULL
                         ELSE value -> 'toolInput' END,
                    value ->> 'toolStatus', value ->> 'toolOutput', value ->> 'proposalId',
                    value ->> 'pageTitle', value ->> 'pageUrl', value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::MessageImages => {
            "INSERT INTO message_images (id, org_id, message_id, position, media_type)
             SELECT value ->> 'id', ?1, value ->> 'messageId', value ->> 'position',
                    value ->> 'mediaType'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Links => {
            "INSERT INTO links (id, org_id, member_id, url, title, file, fetched_at, created_at)
             SELECT value ->> 'id', ?1, ?2, value ->> 'url', value ->> 'title',
                    value ->> 'id' || CASE WHEN value ->> 'file' GLOB '*.pdf' THEN '.pdf'
                                           ELSE '.md' END,
                    value ->> 'fetchedAt', value ->> 'createdAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Files => {
            "INSERT INTO knowledge_files (org_id, member_id, name, bytes, updated_at)
             SELECT ?1, ?2, value ->> 'name', value ->> 'bytes', value ->> 'updatedAt'
             FROM json_each(?3) WHERE true ON CONFLICT DO NOTHING"
        }
        Table::Transcripts => return None,
    })
}

impl Imports<'_> {
    /// `member`'s import into `org` from `device`: the one started before, or a new one as `id`
    /// at `now`. Answers it.
    pub async fn start(
        &self,
        org: &str,
        member: &str,
        device: &str,
        id: &str,
        now: i64,
    ) -> worker::Result<Option<Import>> {
        self.db
            .statement(
                "INSERT INTO imports (id, org_id, member_id, device, status, created_at,
                                      updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'importing', ?5, ?5)
                 ON CONFLICT (org_id, member_id, device) DO UPDATE SET updated_at = excluded.updated_at",
                &[
                    D1Type::Text(id),
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(device),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        self.of_device(org, member, device).await
    }

    /// `member`'s import into `org` from `device`.
    async fn of_device(
        &self,
        org: &str,
        member: &str,
        device: &str,
    ) -> worker::Result<Option<Import>> {
        let row: Option<Row> = self
            .db
            .statement(
                "SELECT id, device, status, created_at AS createdAt, updated_at AS updatedAt,
                        finished_at AS finishedAt
                 FROM imports WHERE org_id = ?1 AND member_id = ?2 AND device = ?3",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(device),
                ],
            )?
            .first(None)
            .await?;
        self.with_progress(row).await
    }

    /// `member`'s import `id` into `org`; `None` for another's, or none.
    pub async fn get(&self, org: &str, member: &str, id: &str) -> worker::Result<Option<Import>> {
        let row: Option<Row> = self
            .db
            .statement(
                "SELECT id, device, status, created_at AS createdAt, updated_at AS updatedAt,
                        finished_at AS finishedAt
                 FROM imports WHERE org_id = ?1 AND member_id = ?2 AND id = ?3",
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        self.with_progress(row).await
    }

    async fn with_progress(&self, row: Option<Row>) -> worker::Result<Option<Import>> {
        let Some(row) = row else {
            return Ok(None);
        };
        let tables: Vec<Progress> = self
            .db
            .statement(
                "SELECT name, last, sent FROM import_tables WHERE import_id = ?1 ORDER BY name",
                &[D1Type::Text(&row.id)],
            )?
            .all()
            .await?
            .results()?;
        Ok(Some(Import {
            id: row.id,
            device: row.device,
            status: row.status,
            created_at: row.created_at,
            updated_at: row.updated_at,
            finished_at: row.finished_at,
            tables,
        }))
    }

    /// Marks `member`'s import `id` into `org` done at `now`; false for another's, or one done
    /// already.
    pub async fn finish(
        &self,
        org: &str,
        member: &str,
        id: &str,
        now: i64,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "UPDATE imports SET status = 'done', finished_at = ?4, updated_at = ?4
                 WHERE org_id = ?1 AND member_id = ?2 AND id = ?3 AND status = 'importing'",
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(id),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(super::changes(&result)? == 1)
    }

    /// How the local rows of `table` among `locals` (a JSON array of their ids) landed, as
    /// recorded: those under another id, and those not imported. A row landed under its own id
    /// is not among them.
    pub async fn landed(
        &self,
        import: &str,
        table: Table,
        locals: &str,
    ) -> worker::Result<Vec<Landed>> {
        self.db
            .statement(
                "SELECT local_id AS local, remote_id AS remote, reason FROM import_ids
                 WHERE import_id = ?1 AND name = ?2
                   AND local_id IN (SELECT value FROM json_each(?3))",
                &[
                    D1Type::Text(import),
                    D1Type::Text(table.as_str()),
                    D1Type::Text(locals),
                ],
            )?
            .all()
            .await?
            .results()
    }

    /// Records how the local rows of `table` landed (`landed`, a list of [`Landed`]), for rows
    /// sent after them to rely on; for the caller's batch. One recorded again takes its new
    /// landing: a row not imported for want of its lead lands once the lead does.
    pub fn record(
        &self,
        import: &str,
        table: Table,
        landed: &[Landed],
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO import_ids (import_id, name, local_id, remote_id, reason)
             SELECT ?1, ?2, value ->> 'local', value ->> 'remote', value ->> 'reason'
             FROM json_each(?3) WHERE true
             ON CONFLICT (import_id, name, local_id) DO UPDATE SET
                 remote_id = excluded.remote_id, reason = excluded.reason",
            &[
                D1Type::Text(import),
                D1Type::Text(table.as_str()),
                D1Type::Text(&json(landed)?),
            ],
        )
    }

    /// Moves `table`'s progress on to the desktop's cursor `last`, with `sent` more rows, at
    /// `now`; for the caller's batch.
    pub fn progress(
        &self,
        import: &str,
        table: Table,
        last: &str,
        sent: usize,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO import_tables (import_id, name, last, sent, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (import_id, name) DO UPDATE SET
                 last = excluded.last, sent = sent + excluded.sent,
                 updated_at = excluded.updated_at",
            &[
                D1Type::Text(import),
                D1Type::Text(table.as_str()),
                D1Type::Text(last),
                D1Type::Integer(sent as i32),
                ms(now),
            ],
        )
    }

    /// Which of `ids` (a JSON array) `org`'s `table` holds (an API table: [`api_table`]).
    pub async fn held(&self, table: &str, org: &str, ids: &str) -> worker::Result<Vec<String>> {
        self.ids(
            &format!(
                "SELECT id FROM {table}
                 WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?2))"
            ),
            org,
            ids,
        )
        .await
    }

    /// Which of `ids` (a JSON array) another org than `org` holds in `table`: a local database
    /// imported into a second org, whose rows must land there under ids of their own.
    pub async fn elsewhere(
        &self,
        table: &str,
        org: &str,
        ids: &str,
    ) -> worker::Result<Vec<String>> {
        self.ids(
            &format!(
                "SELECT id FROM {table}
                 WHERE org_id <> ?1 AND id IN (SELECT value FROM json_each(?2))"
            ),
            org,
            ids,
        )
        .await
    }

    async fn ids(&self, sql: &str, org: &str, ids: &str) -> worker::Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Id {
            id: String,
        }
        let found: Vec<Id> = self
            .db
            .statement(sql, &[D1Type::Text(org), D1Type::Text(ids)])?
            .all()
            .await?
            .results()?;
        Ok(found.into_iter().map(|found| found.id).collect())
    }

    /// The rows (`rows`, a JSON array) of `table` the org has under other ids, by [`natural`].
    pub async fn same(
        &self,
        table: Table,
        org: &str,
        member: &str,
        rows: &str,
    ) -> worker::Result<Vec<Pair>> {
        let Some(sql) = natural(table) else {
            return Ok(Vec::new());
        };
        self.db
            .statement(
                sql,
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(rows)],
            )?
            .all()
            .await?
            .results()
    }

    /// The statement landing `rows` (a JSON array) of `table` in `org` for `member` ([`insert`]);
    /// `None` for transcripts. For the caller's batch.
    pub fn land(
        &self,
        table: Table,
        org: &str,
        member: &str,
        rows: &str,
    ) -> worker::Result<Option<D1PreparedStatement>> {
        let Some(sql) = insert(table) else {
            return Ok(None);
        };
        self.db
            .statement(
                sql,
                &[D1Type::Text(org), D1Type::Text(member), D1Type::Text(rows)],
            )
            .map(Some)
    }
}
