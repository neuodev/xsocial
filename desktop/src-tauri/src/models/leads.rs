//! The people we monitor, one per LinkedIn profile.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use rusqlite::{Row, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::db::{Database, new_id, now};
use crate::priority::{self, Candidate};

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Lead {
    pub id: String,
    /// Always canonical: see [`canonical_url`].
    pub linkedin_url: String,
    /// Null until the page they were added from, or a scrape, names them.
    pub name: Option<String>,
    /// Their profile picture on LinkedIn's servers, as the latest scrape (or the page they were
    /// added from) found it. The link expires after a few weeks, so it may already be dead.
    pub picture_url: Option<String>,
    /// What they do, as the page they were added from showed it: "SR HR at Estarta Solutions".
    pub headline: Option<String>,
    /// Where they are, as that page showed it: "Cairo, Egypt".
    pub location: Option<String>,
    pub created_at: i64,
    pub removed_at: Option<i64>,
}

impl Lead {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            linkedin_url: row.get("linkedin_url")?,
            name: row.get("name")?,
            picture_url: row.get("picture_url")?,
            headline: row.get("headline")?,
            location: row.get("location")?,
            created_at: row.get("created_at")?,
            removed_at: row.get("removed_at")?,
        })
    }
}

/// What a page shows about a person as they are added as a lead, any of it absent: the Chrome
/// extension reads it from the LinkedIn or Apollo page it adds them from.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Details {
    pub name: Option<String>,
    /// What they do: "SR HR at Estarta Solutions".
    pub headline: Option<String>,
    /// Where they are: "Cairo, Egypt".
    pub location: Option<String>,
    /// Their profile picture's address on LinkedIn's servers.
    pub picture_url: Option<String>,
}

/// One profile's [`Details`], as `add_leads` takes them alongside its list of profiles: the
/// profile in any form [`canonical_url`] accepts, then what its page shows. Flat rather than
/// nesting `Details`, which serde cannot combine with `deny_unknown_fields`.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Seen {
    /// The LinkedIn profile, as in `profiles`.
    pub profile: String,
    pub name: Option<String>,
    /// What they do: "SR HR at Estarta Solutions".
    pub headline: Option<String>,
    /// Where they are: "Cairo, Egypt".
    pub location: Option<String>,
    /// Their profile picture's address on LinkedIn's servers.
    pub picture_url: Option<String>,
}

impl Seen {
    /// The profile, and the details to remember for it.
    pub fn into_parts(self) -> (String, Details) {
        let details = Details {
            name: self.name,
            headline: self.headline,
            location: self.location,
            picture_url: self.picture_url,
        };
        (self.profile, details)
    }
}

/// A lead as the analytics count it (src/analytics/leads.rs): when it was added and removed, and
/// what happened with it since a moment, `since`:
///
/// - `active`: it posted or commented on LinkedIn, as far as the runs collected (when it did so,
///   or when it was collected for an activity with no time);
/// - `engaged`: the user reacted to, reposted or commented on one of its activities (a reaction
///   taken back does not count);
/// - `commented`: the user commented on one of its activities;
/// - `responded`: the lead itself liked or replied to one of those comments, told by the profile
///   the notification links, or by the name when it links none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standing {
    pub added_at: i64,
    pub removed_at: Option<i64>,
    pub active: bool,
    pub engaged: bool,
    pub commented: bool,
    pub responded: bool,
}

/// A lead on the list that posted or commented since a moment, `since`, none of whose activities
/// the user engaged with since: the leads the analytics' funnel counts as active and not engaged
/// ([`Standing`]), each with who it is and what it did since. src/analytics/leads.rs ranks them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Unengaged {
    pub id: String,
    pub linkedin_url: String,
    pub name: Option<String>,
    pub headline: Option<String>,
    pub picture_url: Option<String>,
    /// Its posts and comments since.
    pub activities: u32,
    /// Of those, how many Claude judged of high importance, and of medium.
    pub high: u32,
    pub medium: u32,
    /// When the latest of them was posted, or collected for one with no time, in milliseconds.
    pub latest_at: i64,
}

pub struct Leads<'a> {
    db: &'a Database,
}

impl<'a> Leads<'a> {
    pub(crate) fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// The leads on the list, oldest first; removed ones are left out.
    pub fn list(&self) -> rusqlite::Result<Vec<Lead>> {
        let connection = self.db.connection();
        let mut statement = connection
            .prepare("SELECT * FROM leads WHERE removed_at IS NULL ORDER BY created_at, rowid")?;
        let rows = statement.query_map([], Lead::from_row)?;
        rows.collect()
    }

    /// Every lead, removed ones too (the analytics count when they were removed), each with what
    /// happened with it since `since`, in milliseconds: see [`Standing`].
    pub fn standings(&self, since: i64) -> rusqlite::Result<Vec<Standing>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT leads.created_at, leads.removed_at,
                 EXISTS (
                     SELECT 1 FROM activities
                     WHERE activities.lead_id = leads.id
                         AND activities.kind IN ('post', 'comment')
                         AND coalesce(activities.occurred_at, activities.created_at) >= ?1
                 ) AS active,
                 EXISTS (
                     SELECT 1 FROM engagements
                     JOIN activities ON activities.id = engagements.activity_id
                     WHERE activities.lead_id = leads.id
                         AND engagements.made_at >= ?1
                         AND engagements.undone_at IS NULL
                 ) AS engaged,
                 EXISTS (
                     SELECT 1 FROM engagements
                     JOIN activities ON activities.id = engagements.activity_id
                     WHERE activities.lead_id = leads.id
                         AND engagements.part = 'comment'
                         AND engagements.made_at >= ?1
                 ) AS commented,
                 EXISTS (
                     SELECT 1 FROM responses
                     JOIN engagements ON engagements.id = responses.engagement_id
                     JOIN activities ON activities.id = engagements.activity_id
                     WHERE activities.lead_id = leads.id
                         AND engagements.part = 'comment'
                         AND engagements.made_at >= ?1
                         AND (
                             responses.by_url = leads.linkedin_url
                             OR (responses.by_url IS NULL AND responses.by_name = leads.name)
                         )
                 ) AS responded
             FROM leads
             ORDER BY leads.created_at, leads.rowid",
        )?;
        let rows = statement.query_map([since], |row| {
            Ok(Standing {
                added_at: row.get(0)?,
                removed_at: row.get(1)?,
                active: row.get(2)?,
                engaged: row.get(3)?,
                commented: row.get(4)?,
                responded: row.get(5)?,
            })
        })?;
        rows.collect()
    }

    /// The leads on the list that posted or commented since `since`, in milliseconds, with no
    /// engagement of the user's since on any of their activities (a reaction taken back does not
    /// count), oldest lead first: see [`Unengaged`]. The same leads [`Leads::standings`] finds
    /// active and not engaged.
    pub fn unengaged(&self, since: i64) -> rusqlite::Result<Vec<Unengaged>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "WITH recent AS (
                 SELECT lead_id, importance, coalesce(occurred_at, created_at) AS at
                 FROM activities
                 WHERE kind IN ('post', 'comment') AND coalesce(occurred_at, created_at) >= ?1
             )
             SELECT leads.id, leads.linkedin_url, leads.name, leads.headline, leads.picture_url,
                 count(*) AS activities,
                 count(*) FILTER (WHERE recent.importance = 'high') AS high,
                 count(*) FILTER (WHERE recent.importance = 'medium') AS medium,
                 max(recent.at) AS latest_at
             FROM leads
             JOIN recent ON recent.lead_id = leads.id
             WHERE leads.removed_at IS NULL
                 AND NOT EXISTS (
                     SELECT 1 FROM engagements
                     JOIN activities ON activities.id = engagements.activity_id
                     WHERE activities.lead_id = leads.id
                         AND engagements.made_at >= ?1
                         AND engagements.undone_at IS NULL
                 )
             GROUP BY leads.id
             ORDER BY leads.created_at, leads.rowid",
        )?;
        let rows = statement.query_map([since], |row| {
            Ok(Unengaged {
                id: row.get("id")?,
                linkedin_url: row.get("linkedin_url")?,
                name: row.get("name")?,
                headline: row.get("headline")?,
                picture_url: row.get("picture_url")?,
                activities: row.get("activities")?,
                high: row.get("high")?,
                medium: row.get("medium")?,
                latest_at: row.get("latest_at")?,
            })
        })?;
        rows.collect()
    }

    /// The leads on the list as a run orders them (src/priority.rs), at `now` in milliseconds:
    /// when its posts were last checked successfully, when its latest post was posted, whether
    /// its latest post was looked up, and of its posts in the last [`priority::DORMANT_MS`] how
    /// many Claude judged of high and of medium importance, and which tags it put on them.
    pub fn candidates(&self, now: i64) -> rusqlite::Result<Vec<Candidate>> {
        let connection = self.db.connection();
        let mut statement = connection.prepare(
            "SELECT leads.id,
                 (
                     SELECT max(started_at) FROM scrapes
                     WHERE scrapes.lead_id = leads.id AND source = 'posts' AND status = 'succeeded'
                 ) AS checked_at,
                 (
                     SELECT max(coalesce(occurred_at, created_at)) FROM activities
                     WHERE activities.lead_id = leads.id AND kind = 'post'
                 ) AS posted_at,
                 leads.looked_up_at IS NOT NULL AS looked_up,
                 (
                     SELECT count(*) FROM activities
                     WHERE activities.lead_id = leads.id AND kind = 'post' AND importance = 'high'
                         AND coalesce(occurred_at, created_at) >= ?1
                 ) AS high,
                 (
                     SELECT count(*) FROM activities
                     WHERE activities.lead_id = leads.id AND kind = 'post'
                         AND importance = 'medium'
                         AND coalesce(occurred_at, created_at) >= ?1
                 ) AS medium,
                 (
                     SELECT json_group_array(DISTINCT activity_tags.tag_id) FROM activity_tags
                     JOIN activities ON activities.id = activity_tags.activity_id
                     WHERE activities.lead_id = leads.id AND kind = 'post'
                         AND coalesce(occurred_at, created_at) >= ?1
                 ) AS tags
             FROM leads
             WHERE removed_at IS NULL
             ORDER BY leads.created_at, leads.rowid",
        )?;
        let rows = statement.query_map([now - priority::DORMANT_MS], |row| {
            let tags: String = row.get("tags")?;
            Ok(Candidate {
                lead_id: row.get("id")?,
                checked_at: row.get("checked_at")?,
                posted_at: row.get("posted_at")?,
                looked_up: row.get("looked_up")?,
                high: row.get("high")?,
                medium: row.get("medium")?,
                tags: serde_json::from_str(&tags).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        6,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?,
            })
        })?;
        rows.collect()
    }

    /// Records that the lead's latest post was looked up at `at`, however old it was, so a lead
    /// with no post since is known never to have posted (src/priority.rs, `Tier::Dormant`).
    pub fn looked_up(&self, id: &str, at: i64) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE leads SET looked_up_at = ?2 WHERE id = ?1",
            params![id, at],
        )?;
        Ok(())
    }

    /// The lead with this id, removed or not; `None` for an unknown id.
    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Lead>> {
        use rusqlite::OptionalExtension;

        self.db
            .connection()
            .query_row("SELECT * FROM leads WHERE id = ?1", [id], Lead::from_row)
            .optional()
    }

    /// The lead on the list for the profile at `url`, in any form `canonical_url` accepts:
    /// "https://eg.linkedin.com/in/Jane-Doe/" finds the lead added as "linkedin.com/in/jane-doe".
    /// `None` when that profile is not on the list (never added, or removed), or `url` is not a
    /// person's profile.
    pub fn find(&self, url: &str) -> rusqlite::Result<Option<Lead>> {
        use rusqlite::OptionalExtension;

        let Some(linkedin_url) = canonical_url(url) else {
            return Ok(None);
        };
        self.db
            .connection()
            .query_row(
                "SELECT * FROM leads WHERE linkedin_url = ?1 AND removed_at IS NULL",
                [linkedin_url],
                Lead::from_row,
            )
            .optional()
    }

    /// Puts the profile at `url` on the list, in its canonical form, and returns its lead.
    /// Adding a profile that is already on the list returns the same lead; adding one that was
    /// removed puts it back, with its history. `None` when `url` is not a person's profile.
    pub fn add(&self, url: &str) -> rusqlite::Result<Option<Lead>> {
        let Some(linkedin_url) = canonical_url(url) else {
            return Ok(None);
        };
        self.db
            .connection()
            .query_row(
                "INSERT INTO leads (id, linkedin_url, created_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (linkedin_url) DO UPDATE SET removed_at = NULL
                 RETURNING *",
                params![new_id(), linkedin_url, now()],
                Lead::from_row,
            )
            .map(Some)
    }

    /// Takes the leads with these ids off the list, in one statement, so either all of them go
    /// or, on an error, none do. Their activities stay, so adding them back restores them.
    /// Returns how many were on the list: an unknown id, one removed already, or one given twice
    /// counts once at most.
    ///
    /// The ids travel as one JSON array that SQLite's `json_each` unpacks, so the statement is
    /// the same whatever their number and nothing is spliced into the SQL:
    /// `["a", "b"]` → `… WHERE id IN (SELECT value FROM json_each('["a","b"]'))`.
    pub fn remove_all(&self, ids: &[String]) -> rusqlite::Result<usize> {
        let ids = serde_json::to_string(ids)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        self.db.connection().execute(
            "UPDATE leads SET removed_at = ?2
             WHERE removed_at IS NULL AND id IN (SELECT value FROM json_each(?1))",
            params![ids, now()],
        )
    }

    /// Takes one lead off the list, as [`Self::remove_all`] does. False when no lead on the list
    /// has this id. Only the tests remove a single lead by id; the app goes through
    /// `AppState::remove_leads`.
    #[cfg(test)]
    pub fn remove(&self, id: &str) -> rusqlite::Result<bool> {
        Ok(self.remove_all(&[id.to_string()])? == 1)
    }

    /// Records the lead's name, as a scrape found it, unless it is already known: the first name
    /// seen sticks, so it does not flicker between spellings from run to run.
    pub fn remember_name(&self, id: &str, name: &str) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE leads SET name = ?2 WHERE id = ?1 AND name IS NULL",
            params![id, name],
        )?;
        Ok(())
    }

    /// Keeps the lead's LinkedIn headline up to date with the latest a run found, so it says what
    /// they do now. Compared first: only a headline that differs from the one known is written,
    /// so a run that finds the same one changes nothing. Returns whether it changed.
    ///
    /// | known                     | the run finds              | after                      | changed |
    /// | ------------------------- | -------------------------- | -------------------------- | ------- |
    /// | none                      | "Chief AI Officer @ URCA"  | "Chief AI Officer @ URCA"  | yes     |
    /// | "CTO @ Aguru"             | "Chief AI Officer @ URCA"  | "Chief AI Officer @ URCA"  | yes     |
    /// | "Chief AI Officer @ URCA" | "Chief AI Officer @ URCA"  | unchanged                  | no      |
    pub fn remember_headline(&self, id: &str, headline: &str) -> rusqlite::Result<bool> {
        let changed = self.db.connection().execute(
            "UPDATE leads SET headline = ?2 WHERE id = ?1 AND headline IS NOT ?2",
            params![id, headline],
        )?;
        Ok(changed == 1)
    }

    /// Records what the page the lead was added from says about them, each detail only where
    /// nothing is known yet: a run's findings, or an earlier page's, are kept. A blank detail
    /// counts as none.
    ///
    /// | known before            | the page says                | after                        |
    /// | ----------------------- | ---------------------------- | ---------------------------- |
    /// | nothing                 | name "Nada", headline "HR"   | name "Nada", headline "HR"   |
    /// | name "Nada Moussa"      | name "Nada", location "Egypt"| name "Nada Moussa", location "Egypt" |
    /// | headline "HR"           | headline "  "                | headline "HR"                |
    pub fn remember_details(&self, id: &str, details: &Details) -> rusqlite::Result<()> {
        let given = |detail: &Option<String>| {
            detail
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
        };
        self.db.connection().execute(
            "UPDATE leads
             SET name = COALESCE(name, ?2), headline = COALESCE(headline, ?3),
                 location = COALESCE(location, ?4), picture_url = COALESCE(picture_url, ?5)
             WHERE id = ?1",
            params![
                id,
                given(&details.name),
                given(&details.headline),
                given(&details.location),
                given(&details.picture_url),
            ],
        )?;
        Ok(())
    }

    /// Records the lead's profile picture, as a scrape found it. Unlike the name, the latest
    /// always wins: LinkedIn's picture links expire after a few weeks, and each run brings a
    /// fresh one.
    pub fn remember_picture(&self, id: &str, url: &str) -> rusqlite::Result<()> {
        self.db.connection().execute(
            "UPDATE leads SET picture_url = ?2 WHERE id = ?1",
            params![id, url],
        )?;
        Ok(())
    }
}

// Characters kept as they are in a slug, as JavaScript's encodeURIComponent keeps them; every
// other byte is percent-encoded.
const SLUG_KEEPS: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// A person's profile in the one form we store it in, `https://www.linkedin.com/in/<slug>`, so
/// the same person pasted in different ways is recognised as one. `None` for anything that is
/// not a person's profile.
///
/// | input                                                  | result                                    |
/// | ------------------------------------------------------ | ----------------------------------------- |
/// | `https://www.linkedin.com/in/jane-doe/`                | `https://www.linkedin.com/in/jane-doe`    |
/// | `linkedin.com/in/Jane-Doe?utm_source=share`            | `https://www.linkedin.com/in/jane-doe`    |
/// | `http://eg.linkedin.com/in/jane-doe/recent-activity/`  | `https://www.linkedin.com/in/jane-doe`    |
/// | `https://www.linkedin.com/in/%d8%b3%d8%a7%d8%b1%d8%a9` | the same, escapes upper-cased             |
/// | `https://www.linkedin.com/company/neuodev`             | `None`: a company, not a person           |
/// | `https://example.com/in/jane-doe`, `jane`, empty       | `None`                                    |
pub fn canonical_url(input: &str) -> Option<String> {
    let text = input.trim();
    let lower = text.to_ascii_lowercase();
    let has_scheme = lower.starts_with("http://") || lower.starts_with("https://");
    let with_scheme = if has_scheme {
        text.to_string()
    } else {
        format!("https://{text}")
    };
    // Url lower-cases the scheme and host, so "HTTPS://LinkedIn.com" passes too.
    let url = Url::parse(&with_scheme).ok()?;
    if !is_linkedin(url.host_str()?) {
        return None;
    }

    // "/in/jane-doe/recent-activity/" -> "in", "jane-doe", "recent-activity"
    let mut segments = url.path_segments()?.filter(|segment| !segment.is_empty());
    if segments.next()? != "in" {
        return None;
    }
    let slug = canonical_slug(segments.next()?)?;
    Some(format!("https://www.linkedin.com/in/{slug}"))
}

// linkedin.com, www.linkedin.com, and the country subdomains it redirects from (eg., uk., …);
// not a look-alike such as linkedin.com.evil.io.
fn is_linkedin(host: &str) -> bool {
    let Some(subdomain) = host.strip_suffix("linkedin.com") else {
        return false;
    };
    match subdomain.strip_suffix('.') {
        None => subdomain.is_empty(),
        Some("www") => true,
        Some(country) => {
            (2..=3).contains(&country.len()) && country.bytes().all(|b| b.is_ascii_lowercase())
        }
    }
}

// Slugs are case-insensitive on LinkedIn, so they are lower-cased. One with non-Latin letters
// arrives percent-encoded, so it is decoded, lower-cased and encoded again, which also makes
// "%d8" and "%D8" one. `None` when the escapes do not decode to UTF-8 text.
fn canonical_slug(slug: &str) -> Option<String> {
    let decoded = percent_decode_str(slug).decode_utf8().ok()?;
    Some(utf8_percent_encode(&decoded.to_lowercase(), SLUG_KEEPS).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn canonicalises_profile_urls() {
        let cases = [
            ("https://www.linkedin.com/in/jane-doe", "jane-doe"),
            ("https://www.linkedin.com/in/jane-doe/", "jane-doe"),
            ("  linkedin.com/in/Jane-Doe?utm_source=share  ", "jane-doe"),
            (
                "http://eg.linkedin.com/in/jane-doe/recent-activity/",
                "jane-doe",
            ),
            ("HTTPS://LinkedIn.com/in/jane-doe#about", "jane-doe"),
            ("https://www.linkedin.com/in/john.smith_99", "john.smith_99"),
            (
                "https://www.linkedin.com/in/%d8%b3%d8%a7%d8%b1%d8%a9",
                "%D8%B3%D8%A7%D8%B1%D8%A9",
            ),
        ];
        for (input, slug) in cases {
            let expected = format!("https://www.linkedin.com/in/{slug}");
            assert_eq!(canonical_url(input), Some(expected), "{input}");
        }
    }

    #[test]
    fn rejects_anything_but_a_profile() {
        let cases = [
            "https://www.linkedin.com/company/neuodev",
            "https://www.linkedin.com/in/",
            "https://example.com/in/jane-doe",
            "https://linkedin.com.evil.io/in/jane-doe",
            "https://notlinkedin.com/in/jane-doe",
            "https://abcd.linkedin.com/in/jane-doe",
            "https://www.linkedin.com/in/%FF",
            "jane doe",
            "",
        ];
        for input in cases {
            assert_eq!(canonical_url(input), None, "{input}");
        }
    }

    #[test]
    fn adds_a_lead_in_canonical_form() {
        let db = Database::open_in_memory().unwrap();

        let lead = db
            .leads()
            .add("linkedin.com/in/Jane-Doe/")
            .unwrap()
            .unwrap();

        assert_eq!(lead.linkedin_url, "https://www.linkedin.com/in/jane-doe");
        assert_eq!(lead.name, None);
        assert_eq!(db.leads().list().unwrap(), vec![lead.clone()]);
        assert_eq!(db.leads().get(&lead.id).unwrap(), Some(lead));
    }

    #[test]
    fn finds_a_lead_by_any_form_of_its_url() {
        let db = Database::open_in_memory().unwrap();
        let jane = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();
        let john = db.leads().add("linkedin.com/in/john").unwrap().unwrap();
        db.leads().remove(&john.id).unwrap();

        let find = |url: &str| db.leads().find(url).unwrap();

        assert_eq!(find("https://eg.linkedin.com/in/Jane-Doe/?x=1"), Some(jane));
        assert_eq!(find("https://www.linkedin.com/in/someone-else"), None);
        assert_eq!(find("https://www.linkedin.com/in/john"), None, "removed");
        assert_eq!(
            find("https://www.linkedin.com/feed/"),
            None,
            "not a profile"
        );
    }

    #[test]
    fn adding_the_same_profile_twice_keeps_one_lead() {
        let db = Database::open_in_memory().unwrap();

        let first = db
            .leads()
            .add("https://www.linkedin.com/in/jane-doe")
            .unwrap();
        let again = db
            .leads()
            .add("https://eg.linkedin.com/in/JANE-DOE/?x=1")
            .unwrap();

        assert_eq!(first, again);
        assert_eq!(db.leads().list().unwrap().len(), 1);
    }

    #[test]
    fn does_not_add_what_is_not_a_profile() {
        let db = Database::open_in_memory().unwrap();

        assert_eq!(
            db.leads()
                .add("https://www.linkedin.com/company/neuodev")
                .unwrap(),
            None
        );
        assert!(db.leads().list().unwrap().is_empty());
    }

    // One statement for many: an id given twice, an unknown one and one removed already count
    // for nothing, and the leads not named stay.
    #[test]
    fn removes_many_leads_in_one_statement() {
        let db = Database::open_in_memory().unwrap();
        let add = |slug: &str| db.leads().add(slug).unwrap().unwrap().id;
        let (jane, john, sam, kim) = (
            add("linkedin.com/in/jane"),
            add("linkedin.com/in/john"),
            add("linkedin.com/in/sam"),
            add("linkedin.com/in/kim"),
        );
        db.leads().remove(&kim).unwrap();

        let ids = [jane.clone(), john, jane, kim, "unknown".to_string()];
        assert_eq!(db.leads().remove_all(&ids).unwrap(), 2);

        let left: Vec<String> = db
            .leads()
            .list()
            .unwrap()
            .into_iter()
            .map(|l| l.id)
            .collect();
        assert_eq!(left, [sam]);
        assert_eq!(db.leads().remove_all(&[]).unwrap(), 0);
    }

    #[test]
    fn removing_hides_a_lead_and_adding_it_back_restores_it() {
        let db = Database::open_in_memory().unwrap();
        let lead = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();

        assert!(db.leads().remove(&lead.id).unwrap());
        assert!(!db.leads().remove(&lead.id).unwrap());
        assert!(db.leads().list().unwrap().is_empty());
        assert!(
            db.leads()
                .get(&lead.id)
                .unwrap()
                .unwrap()
                .removed_at
                .is_some()
        );

        let restored = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();
        assert_eq!(restored.id, lead.id);
        assert_eq!(restored.removed_at, None);
    }

    #[test]
    fn lists_leads_oldest_first() {
        let db = Database::open_in_memory().unwrap();
        let jane = db.leads().add("linkedin.com/in/jane").unwrap().unwrap();
        let john = db.leads().add("linkedin.com/in/john").unwrap().unwrap();

        let ids: Vec<String> = db
            .leads()
            .list()
            .unwrap()
            .into_iter()
            .map(|l| l.id)
            .collect();

        assert_eq!(ids, vec![jane.id, john.id]);
    }

    #[test]
    fn remembers_the_first_name_seen() {
        let db = Database::open_in_memory().unwrap();
        let lead = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();

        db.leads().remember_name(&lead.id, "Jane Doe").unwrap();
        db.leads().remember_name(&lead.id, "Jane D.").unwrap();

        let name = db.leads().get(&lead.id).unwrap().unwrap().name;
        assert_eq!(name.as_deref(), Some("Jane Doe"));
    }

    #[test]
    fn remembers_the_latest_picture_seen() {
        let db = Database::open_in_memory().unwrap();
        let lead = db.leads().add("linkedin.com/in/jane-doe").unwrap().unwrap();
        assert_eq!(lead.picture_url, None);

        db.leads().remember_picture(&lead.id, "https://a").unwrap();
        db.leads().remember_picture(&lead.id, "https://b").unwrap();

        let picture = db.leads().get(&lead.id).unwrap().unwrap().picture_url;
        assert_eq!(picture.as_deref(), Some("https://b"));
    }

    #[test]
    fn fills_in_what_the_page_says_only_where_nothing_is_known() {
        let db = Database::open_in_memory().unwrap();
        let lead = db.leads().add("linkedin.com/in/nada").unwrap().unwrap();
        db.leads().remember_name(&lead.id, "Nada Moussa").unwrap();

        let page = Details {
            name: Some("Nada".to_string()),
            headline: Some(" SR HR at Estarta Solutions ".to_string()),
            location: Some("   ".to_string()),
            picture_url: None,
        };
        db.leads().remember_details(&lead.id, &page).unwrap();

        let known = db.leads().get(&lead.id).unwrap().unwrap();
        // The name a run found stays; the headline is new, trimmed; a blank location is none.
        assert_eq!(known.name.as_deref(), Some("Nada Moussa"));
        assert_eq!(
            known.headline.as_deref(),
            Some("SR HR at Estarta Solutions")
        );
        assert_eq!(known.location, None);

        // A later page fills what is still missing, and changes nothing else.
        let later = Details {
            headline: Some("Recruiter".to_string()),
            location: Some("Egypt".to_string()),
            ..Details::default()
        };
        db.leads().remember_details(&lead.id, &later).unwrap();
        let known = db.leads().get(&lead.id).unwrap().unwrap();
        assert_eq!(
            known.headline.as_deref(),
            Some("SR HR at Estarta Solutions")
        );
        assert_eq!(known.location.as_deref(), Some("Egypt"));
    }

    #[test]
    fn get_returns_none_for_an_unknown_id() {
        let db = Database::open_in_memory().unwrap();

        assert_eq!(db.leads().get("nope").unwrap(), None);
    }

    // The lead whose activity this is: (its id, its profile).
    fn lead_of(db: &Database, activity: &str) -> (String, String) {
        db.connection()
            .query_row(
                "SELECT leads.id, leads.linkedin_url FROM activities
                 JOIN leads ON leads.id = activities.lead_id WHERE activities.id = ?1",
                [activity],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    // The user's comment on an activity, at 1,000 ms; returns its engagement's id.
    fn comment_on(db: &Database, activity: &str) -> String {
        use crate::models::engagements::{ByHand, Source};

        let comment = ByHand::Comment {
            text: "Well said!".to_string(),
            urn: None,
        };
        db.engagements()
            .record_by_hand(activity, &comment, Source::Extension, 1_000)
            .unwrap();
        db.engagements()
            .for_activity(activity)
            .unwrap()
            .remove(0)
            .id
    }

    // A like on the comment `engagement_id`, by the person at `url`, at 1,200 ms.
    fn like(db: &Database, engagement_id: &str, url: &str) {
        use crate::models::responses::{Content, Made, Person};

        db.responses()
            .record(&Made {
                engagement_id: engagement_id.to_string(),
                content: Content::Reaction { reaction: None },
                by: Person {
                    name: "Someone".to_string(),
                    url: Some(url.to_string()),
                },
                made_at: 1_200,
            })
            .unwrap();
    }

    #[test]
    fn tells_what_happened_with_each_lead_since_a_moment() {
        use crate::models::engagements::{ByHand, Source};
        use crate::models::proposals::Reaction;
        use crate::models::proposals::fixtures::with_post;

        let db = Database::open_in_memory().unwrap();
        // Each lead posted at 1 ms (the fixture's post).
        // Jane: the user commented, and she liked the comment.
        let jane = with_post(&db);
        let (_, jane_url) = lead_of(&db, &jane);
        let comment = comment_on(&db, &jane);
        like(&db, &comment, &jane_url);
        // Omar: the user liked his post, then took the like back; then he was removed.
        let omar = with_post(&db);
        let like_it = ByHand::Reaction {
            reaction: Reaction::Like,
        };
        db.engagements()
            .record_by_hand(&omar, &like_it, Source::Extension, 1_000)
            .unwrap();
        db.engagements().undo_reaction(&omar, 1_500).unwrap();
        let (omar_id, _) = lead_of(&db, &omar);
        db.leads().remove(&omar_id).unwrap();
        // Sara: the user commented, and someone who is not Sara liked the comment.
        let sara = with_post(&db);
        let comment = comment_on(&db, &sara);
        like(&db, &comment, "https://www.linkedin.com/in/someone-else");

        let flags = |since| -> Vec<(bool, bool, bool, bool, bool)> {
            db.leads()
                .standings(since)
                .unwrap()
                .into_iter()
                .map(|lead| {
                    let removed = lead.removed_at.is_some();
                    (
                        removed,
                        lead.active,
                        lead.engaged,
                        lead.commented,
                        lead.responded,
                    )
                })
                .collect()
        };

        // (removed, active, engaged, commented, responded), in the order they were added.
        assert_eq!(
            flags(0),
            [
                (false, true, true, true, true),
                (true, true, false, false, false),
                (false, true, true, true, false),
            ]
        );
        // After 2,000 ms nothing happened: every post, comment and like came before.
        assert_eq!(
            flags(2_000),
            [
                (false, false, false, false, false),
                (true, false, false, false, false),
                (false, false, false, false, false),
            ]
        );
    }

    #[test]
    fn finds_the_active_leads_the_user_did_not_engage_with() {
        use crate::models::engagements::{ByHand, Source};
        use crate::models::proposals::Reaction;
        use crate::models::proposals::fixtures::with_post;

        let db = Database::open_in_memory().unwrap();
        // Each lead posted at 1 ms (the fixture's post).
        // Jane: the user commented on her post: engaged, left out.
        let jane = with_post(&db);
        comment_on(&db, &jane);
        // Omar: the user liked his post, then took the like back: not engaged. His post is of
        // high importance.
        let omar = with_post(&db);
        db.connection()
            .execute(
                "UPDATE activities SET importance = 'high' WHERE id = ?1",
                [&omar],
            )
            .unwrap();
        let like_it = ByHand::Reaction {
            reaction: Reaction::Like,
        };
        db.engagements()
            .record_by_hand(&omar, &like_it, Source::Extension, 1_000)
            .unwrap();
        db.engagements().undo_reaction(&omar, 1_500).unwrap();
        // Sara: nothing done with her post, but she was removed: left out.
        let sara = with_post(&db);
        let (sara_id, _) = lead_of(&db, &sara);
        db.leads().remove(&sara_id).unwrap();
        // Nada: nothing done with her post, which Claude has not judged yet (no importance):
        // listed, with none of high or medium importance.
        let nada = with_post(&db);

        let unengaged = db.leads().unengaged(0).unwrap();

        let (omar_id, _) = lead_of(&db, &omar);
        let (nada_id, nada_url) = lead_of(&db, &nada);
        assert_eq!(
            unengaged
                .iter()
                .map(|lead| (lead.id.as_str(), lead.high, lead.medium, lead.activities))
                .collect::<Vec<_>>(),
            [(omar_id.as_str(), 1, 0, 1), (nada_id.as_str(), 0, 0, 1)]
        );
        assert_eq!(unengaged[1].linkedin_url, nada_url);
        assert_eq!(unengaged[1].latest_at, 1);
        // After 2,000 ms none of them posted: no one is left.
        assert_eq!(db.leads().unengaged(2_000).unwrap(), []);
    }

    #[test]
    fn reads_what_the_order_of_a_run_needs_of_each_lead() {
        use crate::models::proposals::fixtures::with_post;
        use crate::models::scrapes::Source;

        let db = Database::open_in_memory().unwrap();
        // Jane: one post (at 1 ms, the fixture's), of high importance and tagged Funding, her
        // posts checked once, her latest post looked up.
        let post = with_post(&db);
        let (jane, _) = lead_of(&db, &post);
        db.connection()
            .execute(
                "UPDATE activities SET importance = 'high' WHERE id = ?1",
                [&post],
            )
            .unwrap();
        let funding = db.tags().add("Funding", "A round.").unwrap().unwrap();
        db.tags()
            .attach(&post, std::slice::from_ref(&funding.id))
            .unwrap();
        let run = db.runs().start(None).unwrap();
        let check = db.scrapes().start(&run.id, &jane, Source::Posts).unwrap();
        db.scrapes().succeed(&check.id, 1, 1).unwrap();
        db.leads().looked_up(&jane, 5).unwrap();
        // Omar: added, never looked at.
        let omar = db.leads().add("linkedin.com/in/omar").unwrap().unwrap();

        let candidates = db.leads().candidates(1_000).unwrap();

        assert_eq!(
            candidates,
            [
                Candidate {
                    lead_id: jane,
                    checked_at: Some(check.started_at),
                    posted_at: Some(1),
                    looked_up: true,
                    high: 1,
                    medium: 0,
                    tags: vec![funding.id],
                },
                Candidate {
                    lead_id: omar.id,
                    ..Candidate::default()
                },
            ]
        );
        // Sixty days and a moment later, her post no longer counts for importance or tags.
        let later = db.leads().candidates(priority::DORMANT_MS + 2).unwrap();
        let first = later.first().unwrap();
        assert_eq!((first.high, first.tags.len()), (0, 0));
    }
}
