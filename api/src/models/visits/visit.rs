//! Records and counts the LinkedIn pages each member's account viewed (the `visits` table).
//!
//! Only the Chrome extension records visits, as each LinkedIn page loads, and it says whether
//! each was Xsocial's (a page it opened for Xsocial) or the member's own browsing. The counts
//! here are what the side panel and the window weigh against the member's limits, over the last
//! day, week and month.

use serde::{Deserialize, Serialize};
use worker::{D1PreparedStatement, D1Type};
use xsocial_core::ids::{Membership, VisitId};
use xsocial_core::visits::{VisitKind, VisitOrigin, VisitSource};

use crate::models::{Db, ms, optional};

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
    /// saved at `now`, for the caller to run in a batch with the others it received.
    ///
    /// - A visit with an id already recorded is left as it is, so a batch the extension sends
    ///   twice counts once.
    /// - When the page is the profile of one of the org's leads, the visit is linked to that
    ///   lead, found by its address in the same statement: the visit's address and the lead's
    ///   are stored in the same form (core's `canonical_url`).
    pub fn prepare_record(
        &self,
        membership: &Membership,
        visit: &NewVisit,
        now: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "INSERT INTO visits (id, org_id, member_id, source, origin, kind, url, lead_id,
                                 visited_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
                     (SELECT id FROM leads
                      WHERE org_id = ?2 AND linkedin_url = ?7 AND ?6 = 'profile' LIMIT 1),
                     ?8, ?9)
             ON CONFLICT (id) DO NOTHING",
            &[
                D1Type::Text(visit.id.as_str()),
                D1Type::Text(membership.org.as_str()),
                D1Type::Text(membership.member.as_str()),
                D1Type::Text(visit.source.as_str()),
                optional(visit.origin.map(VisitOrigin::as_str)),
                D1Type::Text(visit.kind.as_str()),
                optional(visit.url),
                ms(visit.visited_at),
                ms(now),
            ],
        )
    }

    /// Prepares the statement that deletes the visits of `membership`'s member in its org from
    /// before `before`, in milliseconds, for the batch recording their new visits. Recording
    /// runs it with `before` 90 days ago (core's `VISIT_DAYS_KEPT`), so no visit is kept longer
    /// than 90 days after the member's latest.
    pub fn prepare_delete_before(
        &self,
        membership: &Membership,
        before: i64,
    ) -> worker::Result<D1PreparedStatement> {
        self.db.statement(
            "DELETE FROM visits WHERE org_id = ?1 AND member_id = ?2 AND visited_at < ?3",
            &[
                D1Type::Text(membership.org.as_str()),
                D1Type::Text(membership.member.as_str()),
                ms(before),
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
}
