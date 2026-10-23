//! The people an org monitors, one per LinkedIn profile, each owned by a member (docs/cloud.md,
//! §2). Never deleted: removing one sets `removed_at`, and adding it again brings it back with its
//! history. See migrations/0002_leads.sql.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};

use super::{Db, changes, json, ms, optional};

pub struct Leads<'a> {
    pub(super) db: &'a Db,
}

/// How one of a member's leads stands, for the analytics of the list since a moment: when it
/// was added and removed, and whether since then it posted or commented, the member engaged with
/// it, commented on its activity, and it answered one of those comments. As the desktop's
/// `models::leads::Standing`.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub added_at: i64,
    pub removed_at: Option<i64>,
    pub active: bool,
    pub engaged: bool,
    pub commented: bool,
    pub responded: bool,
}

impl Leads<'_> {
    /// How each of `owner`'s leads in `org` stands since `since`, removed ones too, oldest first
    /// (see [`Standing`]). The lead answered a comment when the response's profile is the lead's,
    /// or, with none linked, its name is.
    pub async fn standings(
        &self,
        org: &str,
        owner: &str,
        since: i64,
    ) -> worker::Result<Vec<Standing>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            added_at: i64,
            removed_at: Option<i64>,
            active: i64,
            engaged: i64,
            commented: i64,
            responded: i64,
        }
        let rows: Vec<Row> = self
            .db
            .statement(
                "SELECT leads.created_at AS addedAt, leads.removed_at AS removedAt,
                     EXISTS (SELECT 1 FROM activities
                             WHERE activities.lead_id = leads.id
                               AND activities.kind IN ('post', 'comment')
                               AND coalesce(activities.occurred_at, activities.created_at) >= ?3
                     ) AS active,
                     EXISTS (SELECT 1 FROM engagements
                             JOIN activities ON activities.id = engagements.activity_id
                             WHERE activities.lead_id = leads.id
                               AND engagements.member_id = ?2
                               AND engagements.made_at >= ?3
                               AND engagements.undone_at IS NULL
                     ) AS engaged,
                     EXISTS (SELECT 1 FROM engagements
                             JOIN activities ON activities.id = engagements.activity_id
                             WHERE activities.lead_id = leads.id
                               AND engagements.member_id = ?2
                               AND engagements.part = 'comment'
                               AND engagements.made_at >= ?3
                     ) AS commented,
                     EXISTS (SELECT 1 FROM responses
                             JOIN engagements ON engagements.id = responses.engagement_id
                             JOIN activities ON activities.id = engagements.activity_id
                             WHERE activities.lead_id = leads.id
                               AND engagements.member_id = ?2
                               AND engagements.part = 'comment'
                               AND engagements.made_at >= ?3
                               AND (responses.by_url = leads.linkedin_url
                                    OR (responses.by_url IS NULL
                                        AND responses.by_name = leads.name))
                     ) AS responded
                 FROM leads
                 WHERE leads.org_id = ?1 AND leads.owner_id = ?2
                 ORDER BY leads.created_at, leads.id",
                &[D1Type::Text(org), D1Type::Text(owner), ms(since)],
            )?
            .all()
            .await?
            .results()?;
        Ok(rows
            .into_iter()
            .map(|row| Standing {
                added_at: row.added_at,
                removed_at: row.removed_at,
                active: row.active == 1,
                engaged: row.engaged == 1,
                commented: row.commented == 1,
                responded: row.responded == 1,
            })
            .collect())
    }
}

/// A lead, as the desktop's `Lead` (desktop/src-tauri/src/models/leads.rs), with its owner.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lead {
    pub id: String,
    /// The member whose lead it is.
    pub owner_id: String,
    /// Always canonical (packages/core, leads::canonical_url).
    pub linkedin_url: String,
    pub name: Option<String>,
    pub picture_url: Option<String>,
    pub headline: Option<String>,
    pub location: Option<String>,
    pub created_at: i64,
    pub removed_at: Option<i64>,
}

/// What the page a lead was added from shows of them: its canonical profile, and the rest each
/// trimmed, a blank one as none (the caller cleans them).
#[derive(Debug, Serialize)]
pub struct Details {
    pub url: String,
    pub name: Option<String>,
    pub headline: Option<String>,
    pub location: Option<String>,
    pub picture_url: Option<String>,
}

/// One page of an org's leads, oldest first: `total` matching across every page, and the lead
/// the next page starts at, `None` after the last.
#[derive(Debug, Serialize)]
pub struct Page {
    pub leads: Vec<Lead>,
    pub total: i64,
    pub next: Option<String>,
}

/// The columns of a [`Lead`], as its fields are named.
const LEAD: &str = "id, owner_id AS ownerId, linkedin_url AS linkedinUrl, name,
                    picture_url AS pictureUrl, headline, location, created_at AS createdAt,
                    removed_at AS removedAt";

/// The most words a search matches on, so its statement stays within D1's 100 bound values.
pub const MAX_WORDS: usize = 20;

#[derive(Deserialize)]
struct Count {
    total: i64,
}

impl Leads<'_> {
    /// Every one of `org`'s leads on the list, oldest first: what the desktop searches, ranks
    /// and counts itself (its search.rs and priority.rs), in one read rather than page by page.
    pub async fn all(&self, org: &str) -> worker::Result<Vec<Lead>> {
        self.db
            .statement(
                &format!(
                    "SELECT {LEAD} FROM leads WHERE org_id = ?1 AND removed_at IS NULL
                     ORDER BY created_at, id"
                ),
                &[D1Type::Text(org)],
            )?
            .all()
            .await?
            .results()
    }

    /// Up to `limit` of `org`'s leads on the list, oldest first, from the lead `from` on (the
    /// previous page's `next`; the first page when `None`), keeping those holding every one of
    /// `words` (lower-cased) in their name, headline, location or profile link.
    ///
    /// A `from` that isn't one of the org's leads on the list gives an empty page.
    pub async fn page(
        &self,
        org: &str,
        words: &[String],
        from: Option<&str>,
        limit: usize,
    ) -> worker::Result<Page> {
        // ?1 the org, ?2 the cursor, ?3 how many to read, ?4… the words.
        let mut matching = String::from("org_id = ?1 AND removed_at IS NULL");
        for index in 0..words.len() {
            matching.push_str(&format!(
                " AND instr(lower(coalesce(name, '') || ' ' || coalesce(headline, '') || ' ' ||
                                 coalesce(location, '') || ' ' || linkedin_url), ?{}) > 0",
                index + 4
            ));
        }
        let mut values = vec![
            D1Type::Text(org),
            optional(from),
            // One more than asked, to know whether a next page starts after it.
            D1Type::Integer((limit + 1) as i32),
        ];
        values.extend(words.iter().map(|word| D1Type::Text(word)));

        let after = "?2 IS NULL OR (created_at, id) >= (SELECT created_at, id FROM leads
                     WHERE id = ?2 AND org_id = ?1 AND removed_at IS NULL)";
        let mut leads: Vec<Lead> = self
            .db
            .statement(
                &format!(
                    "SELECT {LEAD} FROM leads WHERE {matching} AND ({after})
                     ORDER BY created_at, id LIMIT ?3"
                ),
                &values,
            )?
            .all()
            .await?
            .results()?;
        let next = (leads.len() > limit)
            .then(|| leads.pop().map(|lead| lead.id))
            .flatten();

        // ?2 and ?3 unused here, but bound alike, so the words keep their numbers.
        let total = self
            .db
            .statement(
                &format!(
                    "SELECT count(*) AS total FROM leads WHERE {matching} AND ?2 IS ?2 AND ?3 IS ?3"
                ),
                &values,
            )?
            .first::<Count>(None)
            .await?
            .map_or(0, |count| count.total);
        Ok(Page { leads, total, next })
    }

    /// `org`'s lead `id`, on the list or removed.
    pub async fn get(&self, org: &str, id: &str) -> worker::Result<Option<Lead>> {
        self.db
            .statement(
                &format!("SELECT {LEAD} FROM leads WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await
    }

    /// `org`'s lead on the list with the canonical profile `url`.
    pub async fn find(&self, org: &str, url: &str) -> worker::Result<Option<Lead>> {
        self.db
            .statement(
                &format!(
                    "SELECT {LEAD} FROM leads
                     WHERE org_id = ?1 AND linkedin_url = ?2 AND removed_at IS NULL"
                ),
                &[D1Type::Text(org), D1Type::Text(url)],
            )?
            .first(None)
            .await
    }

    /// Adds the canonical profiles of `new` to `org`'s leads, owned by `owner`, at `now`, in one
    /// statement however many there are, and answers them in the order given. One already on the
    /// list stays as it is, its owner too; one removed comes back with its history.
    pub async fn add_all(
        &self,
        org: &str,
        owner: &str,
        new: &[NewLead],
        now: i64,
    ) -> worker::Result<Vec<Lead>> {
        let rows = json(new)?;
        // "WHERE true" lets SQLite tell the upsert's ON CONFLICT from a join's ON.
        let added: Vec<Lead> = self
            .db
            .statement(
                &format!(
                    "INSERT INTO leads (id, org_id, owner_id, linkedin_url, created_at, updated_at)
                     SELECT value ->> 'id', ?1, ?2, value ->> 'url', ?3, ?3
                     FROM json_each(?4) WHERE true
                     ON CONFLICT (org_id, linkedin_url) DO UPDATE
                         SET removed_at = NULL,
                             updated_at = CASE WHEN removed_at IS NULL THEN updated_at ELSE ?3 END
                     RETURNING {LEAD}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(owner),
                    ms(now),
                    D1Type::Text(&rows),
                ],
            )?
            .all()
            .await?
            .results()?;
        // RETURNING follows no order; the list given does.
        Ok(new
            .iter()
            .filter_map(|lead| added.iter().find(|row| row.linkedin_url == lead.url))
            .map(Lead::clone)
            .collect())
    }

    /// Fills in what is still unknown of `org`'s leads from the pages they were added from, in
    /// one statement: what is known already stays, as a scrape knows better.
    pub async fn remember_all(&self, org: &str, seen: &[Details], now: i64) -> worker::Result<()> {
        if seen.is_empty() {
            return Ok(());
        }
        let rows = json(seen)?;
        // Each column takes the value seen for the lead's profile, if it has none yet.
        let seen_as = |field: &str| {
            format!(
                "coalesce({field}, (SELECT value ->> '{field}' FROM json_each(?2)
                                    WHERE value ->> 'url' = leads.linkedin_url))"
            )
        };
        self.db
            .statement(
                &format!(
                    "UPDATE leads SET name = {}, headline = {}, location = {},
                                      picture_url = {}, updated_at = ?3
                     WHERE org_id = ?1
                       AND linkedin_url IN (SELECT value ->> 'url' FROM json_each(?2))",
                    seen_as("name"),
                    seen_as("headline"),
                    seen_as("location"),
                    seen_as("picture_url"),
                ),
                &[D1Type::Text(org), D1Type::Text(&rows), ms(now)],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Remembers what a scrape at `now` showed of `org`'s lead `id`: the name, only if it has
    /// none yet (the first seen sticks); the picture, the latest; the headline, the latest; and,
    /// for its first check (`looked_up`), that its latest post was looked up.
    pub fn remember_scrape(
        &self,
        org: &str,
        id: &str,
        seen: &Seen,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "UPDATE leads SET name = coalesce(name, ?3), picture_url = coalesce(?4, picture_url),
                              headline = coalesce(?5, headline),
                              looked_up_at = CASE WHEN ?6 THEN ?7 ELSE looked_up_at END,
                              updated_at = ?7
             WHERE org_id = ?1 AND id = ?2",
            &[
                D1Type::Text(org),
                D1Type::Text(id),
                optional(seen.name.as_deref()),
                optional(seen.picture_url.as_deref()),
                optional(seen.headline.as_deref()),
                D1Type::Boolean(seen.looked_up),
                ms(now),
            ],
        )
    }

    /// `org`'s leads `ids`, on the list or removed, in the order given.
    pub async fn all_of(&self, org: &str, ids: &[String]) -> worker::Result<Vec<Lead>> {
        let list = json(ids)?;
        let found: Vec<Lead> = self
            .db
            .statement(
                &format!(
                    "SELECT {LEAD} FROM leads
                     WHERE org_id = ?1 AND id IN (SELECT value FROM json_each(?2))"
                ),
                &[D1Type::Text(org), D1Type::Text(&list)],
            )?
            .all()
            .await?
            .results()?;
        Ok(ids
            .iter()
            .filter_map(|id| found.iter().find(|lead| &lead.id == id))
            .map(Lead::clone)
            .collect())
    }

    /// Gives `owner` at `now` `org`'s leads on the list whose id is one of `ids` or whose profile
    /// is one of `urls`; how many changed hands (one already theirs does not).
    pub async fn assign(
        &self,
        org: &str,
        ids: &[String],
        urls: &[String],
        owner: &str,
        now: i64,
    ) -> worker::Result<usize> {
        let (ids, urls) = (json(ids)?, json(urls)?);
        let result = self
            .db
            .statement(
                "UPDATE leads SET owner_id = ?4, updated_at = ?5
                 WHERE org_id = ?1 AND removed_at IS NULL AND owner_id <> ?4
                   AND (id IN (SELECT value FROM json_each(?2))
                        OR linkedin_url IN (SELECT value FROM json_each(?3)))",
                &[
                    D1Type::Text(org),
                    D1Type::Text(&ids),
                    D1Type::Text(&urls),
                    D1Type::Text(owner),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        changes(&result)
    }

    /// Takes off `org`'s list at `now` its leads whose id is one of `ids` or whose profile is one
    /// of `urls`, only those `owner` owns when given (a member removes their own; an admin,
    /// anyone's); how many were on it.
    pub async fn remove(
        &self,
        org: &str,
        ids: &[String],
        urls: &[String],
        owner: Option<&str>,
        now: i64,
    ) -> worker::Result<usize> {
        let (ids, urls) = (json(ids)?, json(urls)?);
        let result = self
            .db
            .statement(
                "UPDATE leads SET removed_at = ?4, updated_at = ?4
                 WHERE org_id = ?1 AND removed_at IS NULL
                   AND (id IN (SELECT value FROM json_each(?2))
                        OR linkedin_url IN (SELECT value FROM json_each(?3)))
                   AND (?5 IS NULL OR owner_id = ?5)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(&ids),
                    D1Type::Text(&urls),
                    ms(now),
                    optional(owner),
                ],
            )?
            .run()
            .await?;
        changes(&result)
    }
}

/// What a scrape showed of its lead, each trimmed and not blank (the caller cleans them).
#[derive(Debug, Default)]
pub struct Seen {
    pub name: Option<String>,
    pub picture_url: Option<String>,
    pub headline: Option<String>,
    /// Whether this was its first check, which looks its latest post up.
    pub looked_up: bool,
}

/// A lead about to be added: its new id, and its canonical profile.
#[derive(Debug, Serialize)]
pub struct NewLead {
    pub id: String,
    pub url: String,
}
