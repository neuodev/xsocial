//! Records and counts the LinkedIn pages each member's account viewed (the `visits` table).
//!
//! Only the Chrome extension records visits, as each LinkedIn page loads, and it says whether
//! each was Xsocial's (a page it opened for Xsocial) or the member's own browsing. The counts
//! here are what the side panel and the window weigh against the member's limits, over the last
//! day, week and month.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::{LeadId, Membership, OrgId, UserId, VisitId};
use xsocial_core::visits::{VisitKind, VisitOrigin, VisitSource};

use crate::models::{Db, changes, ms, optional};

/// The queries on the `visits` table, reached as `db.visits()`.
pub struct Visits<'a> {
    pub(in crate::models) db: &'a Db,
}

/// A visit to record, as the extension sends it, with its address already in its stored form
/// (core's `canonicalize_page_url`).
pub struct NewVisit<'a> {
    /// The UUID the extension gave it. Recording the same visit again saves nothing more.
    pub id: &'a VisitId,
    pub source: VisitSource,
    /// Where in Xsocial the page was opened from. `None` for the member's own visits.
    pub origin: Option<VisitOrigin>,
    pub kind: VisitKind,
    /// The page's stored address, for profiles, posts and companies only.
    pub url: Option<&'a str>,
    /// The org's lead whose profile it is, when it is one.
    pub lead: Option<&'a LeadId>,
    /// When Chrome loaded the page, in milliseconds.
    pub visited_at: i64,
}

/// The span the 30-day chart counts profiles over: from `since` to now, in slices of
/// `bucket_ms` milliseconds each, such as 15 minutes (900,000 ms).
pub struct ChartSpan {
    /// When the chart begins, in milliseconds.
    pub since: i64,
    /// How long each slice is, in milliseconds.
    pub bucket_ms: i32,
}

/// The moments the last day, week and month begin, in milliseconds. Each count includes the
/// visits from its moment on.
///
/// For example, at 12:00 on 30 November: the day begins at 12:00 on 29 November, the week at
/// 12:00 on 23 November, and the month at 12:00 on 31 October.
pub struct PeriodStarts {
    pub day: i64,
    pub week: i64,
    pub month: i64,
}

/// How many visits of one kind and one source a member made in each period. A visit counted in
/// the day is also counted in the week and the month.
///
/// ```json
/// { "source": "xsocial", "kind": "profile", "day": 90, "week": 410, "month": 1520 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindCount {
    pub source: VisitSource,
    pub kind: VisitKind,
    pub day: u32,
    pub week: u32,
    pub month: u32,
}

/// How many profiles one member viewed from one source in each period, for an admin's list of
/// every member's counts.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberCount {
    pub member_id: UserId,
    pub source: VisitSource,
    pub day: u32,
    pub week: u32,
    pub month: u32,
}

/// How many profiles a member viewed from one source within one slice of time, for the 30-day
/// chart. The slice is `bucket` × the slice's length after 1970: with 15-minute slices,
/// bucket 1,992,616 begins at 1,992,616 × 900,000 = 1,793,354,400,000 ms.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BucketCount {
    pub bucket: i64,
    pub source: VisitSource,
    pub count: u32,
}

impl Visits<'_> {
    /// Prepares the statement that records `visit`, made by `membership`'s member in its org,
    /// saved at `now`, for the caller to run in a batch with the others it received. A visit
    /// with an id already recorded is left as it is, so a batch the extension sends twice
    /// counts once.
    pub fn prepare_record(
        &self,
        membership: &Membership,
        visit: &NewVisit,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO visits (id, org_id, member_id, source, origin, kind, url, lead_id,
                                 visited_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT (id) DO NOTHING",
            &[
                D1Type::Text(visit.id.as_str()),
                D1Type::Text(membership.org.as_str()),
                D1Type::Text(membership.member.as_str()),
                D1Type::Text(visit.source.as_str()),
                optional(visit.origin.map(VisitOrigin::as_str)),
                D1Type::Text(visit.kind.as_str()),
                optional(visit.url),
                optional(visit.lead.map(LeadId::as_str)),
                ms(visit.visited_at),
                ms(now),
            ],
        )
    }

    /// Counts the visits of `membership`'s member in its org in each period, by source and
    /// kind: one row for each source and kind they have visits of in the last month.
    ///
    /// The month's count is every visit since `starts.month`. The week's and the day's are the
    /// visits among those from `starts.week` and `starts.day` on: `visited_at >= ?3` is 1 for a
    /// visit in the day and 0 otherwise, so summing it counts the day's visits.
    pub async fn count_by_kind(
        &self,
        membership: &Membership,
        starts: &PeriodStarts,
    ) -> worker::Result<Vec<KindCount>> {
        self.db
            .statement(
                "SELECT source, kind,
                        sum(visited_at >= ?3) AS day, sum(visited_at >= ?4) AS week,
                        count(*) AS month
                 FROM visits
                 WHERE org_id = ?1 AND member_id = ?2 AND visited_at >= ?5
                 GROUP BY source, kind
                 ORDER BY source, kind",
                &[
                    D1Type::Text(membership.org.as_str()),
                    D1Type::Text(membership.member.as_str()),
                    ms(starts.day),
                    ms(starts.week),
                    ms(starts.month),
                ],
            )?
            .all()
            .await?
            .results()
    }

    /// Counts the profiles each of `org`'s members viewed in each period, by source, for an
    /// admin's list. Only profiles count against the limits, so only they are counted here.
    /// Members with no profile viewed in the last month have no row.
    pub async fn count_profiles_by_member(
        &self,
        org: &OrgId,
        starts: &PeriodStarts,
    ) -> worker::Result<Vec<MemberCount>> {
        self.db
            .statement(
                "SELECT member_id AS memberId, source,
                        sum(visited_at >= ?2) AS day, sum(visited_at >= ?3) AS week,
                        count(*) AS month
                 FROM visits
                 WHERE org_id = ?1 AND kind = 'profile' AND visited_at >= ?4
                 GROUP BY member_id, source
                 ORDER BY member_id, source",
                &[
                    D1Type::Text(org.as_str()),
                    ms(starts.day),
                    ms(starts.week),
                    ms(starts.month),
                ],
            )?
            .all()
            .await?
            .results()
    }

    /// Counts the profiles `membership`'s member viewed in its org over `span`, by source, one
    /// count per slice, for the 30-day chart. The caller groups the slices into the member's
    /// days, so a day starts at their midnight, whatever their time zone.
    ///
    /// The slice a visit falls in is `visited_at / bucket_ms` with the remainder dropped: with
    /// 15-minute slices (900,000 ms), a visit at 1,793,354,512,345 ms is in slice 1,992,616.
    /// D1 may send `bucket_ms` as a decimal number (900000.0), which would keep the remainder,
    /// so the result is cast to a whole number.
    pub async fn count_profiles_by_bucket(
        &self,
        membership: &Membership,
        span: &ChartSpan,
    ) -> worker::Result<Vec<BucketCount>> {
        self.db
            .statement(
                "SELECT CAST(visited_at / ?4 AS INTEGER) AS bucket, source, count(*) AS count
                 FROM visits
                 WHERE org_id = ?1 AND member_id = ?2 AND kind = 'profile' AND visited_at >= ?3
                 GROUP BY bucket, source
                 ORDER BY bucket, source",
                &[
                    D1Type::Text(membership.org.as_str()),
                    D1Type::Text(membership.member.as_str()),
                    ms(span.since),
                    D1Type::Integer(span.bucket_ms),
                ],
            )?
            .all()
            .await?
            .results()
    }

    /// Deletes `org`'s visits from before `before`, in milliseconds, and returns how many there
    /// were. The Org object's alarm runs it with `before` 90 days ago (core's
    /// `VISIT_DAYS_KEPT`).
    pub async fn delete_before(&self, org: &OrgId, before: i64) -> worker::Result<usize> {
        let delete_result = self
            .db
            .statement(
                "DELETE FROM visits WHERE org_id = ?1 AND visited_at < ?2",
                &[D1Type::Text(org.as_str()), ms(before)],
            )?
            .run()
            .await?;
        changes(&delete_result)
    }
}
