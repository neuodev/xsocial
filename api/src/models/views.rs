//! The leads who viewed a member's own LinkedIn profile, one [`ProfileView`] per view, as
//! LinkedIn's "Who's viewed your profile" page shows them to the Chrome extension. Each member's
//! own. See migrations/0007_views.sql, and the desktop's models/viewings.rs, whose rules these
//! follow. (A view here is a person's look at a profile, not a SQL view.)

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};

use super::{Db, json, ms, optional};

pub struct Views<'a> {
    pub(super) db: &'a Db,
}

/// One view of a member's profile by a lead, as the desktop's `ProfileView`.
///
/// ```json
/// { "id": "…", "leadId": "…", "viewedAt": 1791000000000, "precision": 86400000,
///   "headline": "EBU Solutions Architect & Business Analyst @ e&", "createdAt": 1791000000500 }
/// ```
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    pub id: String,
    pub lead_id: String,
    /// About when, in milliseconds, as LinkedIn said it ("Viewed 3d ago").
    pub viewed_at: i64,
    /// How precise `viewed_at` is: the unit LinkedIn rounded to, in milliseconds.
    pub precision: i64,
    pub headline: Option<String>,
    pub created_at: i64,
}

const VIEW: &str = "id, lead_id AS leadId, viewed_at AS viewedAt, precision, headline,
    created_at AS createdAt";

/// A view to record: by which lead, about when, how precisely, and their headline then.
pub struct Viewed<'a> {
    pub id: &'a str,
    pub member: &'a str,
    pub lead: &'a str,
    pub viewed_at: i64,
    pub precision: i64,
    pub headline: Option<&'a str>,
}

/// Which of a member's views a reading of one may be: the lead's (`?3`) within the precision of
/// either (`?4` the reading's time, `?5` its precision), the nearest first.
const SAME_VIEW: &str = "SELECT id FROM profile_views
     WHERE org_id = ?1 AND member_id = ?2 AND lead_id = ?3
       AND abs(viewed_at - ?4) <= max(precision, ?5)
     ORDER BY abs(viewed_at - ?4), id LIMIT 1";

impl Views<'_> {
    /// Records a reading of a view of `viewed.member`'s profile in `org`: two statements for the
    /// caller's batch, which change one row between them when it changed something. A reading
    /// within the precision of either is the same view, as the page shows the same views each
    /// time it is opened, each a little further back; the more precise reading of the two is
    /// kept.
    ///
    /// | recorded                 | read                          | after                    |
    /// | ------------------------ | ----------------------------- | ------------------------ |
    /// | nothing                  | 3d ago (a day)                | that view                |
    /// | 3d ago (a day)           | 4d ago, read a day later      | as it was                |
    /// | 1d ago (a day)           | 1d ago less 40m (a minute)    | the minute's reading     |
    /// | 48m ago (a minute)       | 1d ago (a day), the same view | as it was: more precise  |
    /// | 3d ago (a day)           | 1h ago (an hour)              | both: a new view         |
    ///
    /// The update comes first: a view it moves is still within the reading's precision, so the
    /// insert then finds it, and adds nothing.
    pub fn record(
        &self,
        org: &str,
        viewed: &Viewed,
        now: i64,
    ) -> worker::Result<[D1PreparedStatement; 2]> {
        let values = || {
            [
                D1Type::Text(org),
                D1Type::Text(viewed.member),
                D1Type::Text(viewed.lead),
                ms(viewed.viewed_at),
                ms(viewed.precision),
            ]
        };
        let [org_value, member, lead, at, precision] = values();
        let sharpen = self.db.statement(
            &format!(
                "UPDATE profile_views SET viewed_at = ?4, precision = ?5
                 WHERE id = ({SAME_VIEW}) AND precision > ?5"
            ),
            &[org_value, member, lead, at, precision],
        )?;
        let [org_value, member, lead, at, precision] = values();
        let add = self.db.statement(
            &format!(
                "INSERT INTO profile_views
                     (id, org_id, member_id, lead_id, viewed_at, precision, headline, created_at)
                 SELECT ?6, ?1, ?2, ?3, ?4, ?5, ?7, ?8
                 WHERE NOT EXISTS ({SAME_VIEW})"
            ),
            &[
                org_value,
                member,
                lead,
                at,
                precision,
                D1Type::Text(viewed.id),
                optional(viewed.headline),
                ms(now),
            ],
        )?;
        Ok([sharpen, add])
    }

    /// `member`'s views in `org` by the leads `leads` (a JSON array of ids), the latest first.
    pub async fn of_leads(
        &self,
        org: &str,
        member: &str,
        leads: &[&str],
    ) -> worker::Result<Vec<ProfileView>> {
        let leads = json(leads)?;
        self.db
            .statement(
                &format!(
                    "SELECT {VIEW} FROM profile_views
                     WHERE org_id = ?1 AND member_id = ?2
                       AND lead_id IN (SELECT value FROM json_each(?3))
                     ORDER BY viewed_at DESC, id DESC"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(member),
                    D1Type::Text(&leads),
                ],
            )?
            .all()
            .await?
            .results()
    }

    /// `member`'s views in `org` since `since`, by leads still on the list, the latest first.
    pub async fn since(
        &self,
        org: &str,
        member: &str,
        since: i64,
    ) -> worker::Result<Vec<ProfileView>> {
        self.db
            .statement(
                "SELECT profile_views.id, profile_views.lead_id AS leadId,
                        profile_views.viewed_at AS viewedAt, profile_views.precision,
                        profile_views.headline, profile_views.created_at AS createdAt
                 FROM profile_views JOIN leads ON leads.id = profile_views.lead_id
                 WHERE profile_views.org_id = ?1 AND profile_views.member_id = ?2
                   AND profile_views.viewed_at >= ?3 AND leads.removed_at IS NULL
                 ORDER BY profile_views.viewed_at DESC, profile_views.id DESC",
                &[D1Type::Text(org), D1Type::Text(member), ms(since)],
            )?
            .all()
            .await?
            .results()
    }
}
