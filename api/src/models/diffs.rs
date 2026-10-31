//! The diffs of the org's pull requests (`diffs`, 0047_diffs.sql): each one build of a PR's
//! changed files at one head commit, read into core's `diffs::Diff`, the shape the desktop reads
//! too (the rules: packages/core, `diffs`). Their files are in R2 (src/diffs/start.rs); here,
//! where each stands, who builds it, the layers it copied and, once built, its groups.
//!
//! Starting one supersedes the one under way on the same PR in the same batch ([`Diffs::start`]):
//! the index `diffs_active` lets one be under way at a time, and the old one's lease is let go,
//! so its desktop's next write, guarded by that lease, is refused (docs/pulls.md, §5).
//!
//! ```text
//!   waiting ──lease──> building ──built──> built
//!                       │  ↺ renew         ├─fail──> failed (or stuck: 3 leases run out)
//!                       │                  └─start over──> superseded
//!                       └─lease run out──> leased again, by any of the starter's desktops
//! ```
//!
//! A desktop's every write carries its lease, guarded by [`HELD`] in the statement itself.

use serde::Deserialize;
use worker::D1Type;
use xsocial_core::diffs::{Diff, Group, LEASE_MS, MAX_ATTEMPTS, STUCK, Status};
use xsocial_core::layers::Layer;

use super::{Db, changes, json, ms, number};

pub struct Diffs<'a> {
    pub(super) db: &'a Db,
}

/// The most of a pull request's diffs read at once, newest first: its latest builds.
pub const MAX_LISTED: i64 = 20;

/// The guard of every write from the desktop building a diff, binding `?1` the org, `?2` the
/// diff and `?3` the lease it holds: the diff is still being built under that very lease. A
/// lease taken over, or a diff superseded, built or failed meanwhile, changes nothing, so a
/// desktop's late work never lands on a newer build (docs/pulls.md, §5).
const HELD: &str = "org_id = ?1 AND id = ?2 AND status = 'building' AND lease_id = ?3";

/// What asking for a lease did: the diff leased, if one was, and how many stuck diffs it failed
/// first (their desktops are told, though none was leased).
pub struct Claimed {
    pub id: Option<String>,
    pub failed: usize,
}

/// A diff's columns, named as [`Row`] reads them.
const DIFF: &str = "id, repository_id AS repositoryId, number, head_sha AS headSha,
    base_sha AS baseSha, status, started_by AS startedBy, leased_on AS leasedOn,
    heard_at AS heardAt, lease_until AS leaseUntil, attempts, layers, groups, files, truncated,
    error, superseded_by AS supersededBy, created_at AS createdAt, updated_at AS updatedAt";

/// A diff as its row holds it: its layers and groups as JSON text, `truncated` as 0 or 1.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    repository_id: String,
    number: u32,
    head_sha: String,
    base_sha: String,
    status: Status,
    started_by: String,
    leased_on: Option<String>,
    heard_at: Option<i64>,
    lease_until: Option<i64>,
    attempts: u32,
    layers: String,
    groups: Option<String>,
    files: u32,
    truncated: i64,
    error: Option<String>,
    superseded_by: Option<String>,
    created_at: i64,
    updated_at: i64,
}

impl Row {
    /// The diff the row holds, its JSON read; an error for JSON the table's CHECKs would have
    /// refused, which no row holds.
    fn diff(self) -> worker::Result<Diff> {
        let layers: Vec<Layer> = read(&self.layers)?;
        let groups: Option<Vec<Group>> = self.groups.as_deref().map(read).transpose()?;
        Ok(Diff {
            id: self.id,
            repository_id: self.repository_id,
            number: self.number,
            head_sha: self.head_sha,
            base_sha: self.base_sha,
            status: self.status,
            started_by: self.started_by,
            leased_on: self.leased_on,
            heard_at: self.heard_at,
            lease_until: self.lease_until,
            attempts: self.attempts,
            layers,
            groups,
            files: self.files,
            truncated: self.truncated != 0,
            error: self.error,
            superseded_by: self.superseded_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

/// `text`, a JSON column, read as `T`.
fn read<T: serde::de::DeserializeOwned>(text: &str) -> worker::Result<T> {
    serde_json::from_str(text).map_err(|error| worker::Error::RustError(error.to_string()))
}

/// A diff to start: on which pull request, at which commits, by whom, with the layers it copies
/// and how many files its snapshot (already in R2) holds.
pub struct NewDiff<'a> {
    pub id: &'a str,
    pub repository: &'a str,
    pub number: u32,
    pub head: &'a str,
    pub base: &'a str,
    pub member: &'a str,
    pub layers: &'a [Layer],
    pub files: usize,
    pub truncated: bool,
}

/// A diff just started, and the one it superseded, if one was under way: its snapshot is no
/// longer read (a superseded diff is never built), for the caller to remove.
pub struct Started {
    pub diff: Diff,
    pub superseded: Vec<String>,
}

/// A row's id, as a statement `RETURNING id` answers it.
#[derive(Deserialize)]
struct Id {
    id: String,
}

impl Diffs<'_> {
    /// Starts `new` in `org` at `now`, waiting for one of its member's desktops, in one batch
    /// with superseding the diff under way on the same pull request, if one is: it becomes
    /// `superseded` by the new one, its lease let go. The diff started, and the id superseded.
    pub async fn start(&self, org: &str, new: &NewDiff<'_>, now: i64) -> worker::Result<Started> {
        // The PR's number, as each statement binds it (a bound value can't be shared).
        let pull = || number(i64::from(new.number));

        // The one under way first, so the new one finds no other under way (`diffs_active`).
        let supersede = self.db.statement(
            "UPDATE diffs SET status = 'superseded', superseded_by = ?4, lease_id = NULL,
                              updated_at = max(updated_at, ?5)
             WHERE org_id = ?1 AND repository_id = ?2 AND number = ?3
               AND status IN ('waiting', 'building')
             RETURNING id",
            &[
                D1Type::Text(org),
                D1Type::Text(new.repository),
                pull(),
                D1Type::Text(new.id),
                ms(now),
            ],
        )?;

        // Then the new one, waiting, its layers copied as they stand.
        let layers = json(new.layers)?;
        let files = i64::try_from(new.files)
            .map_err(|_| worker::Error::RustError("too many files".to_string()))?;
        let add = self.db.statement(
            "INSERT INTO diffs (id, org_id, repository_id, number, head_sha, base_sha, status,
                                started_by, layers, files, truncated, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'waiting', ?7, ?8, ?9, ?10, ?11, ?11)",
            &[
                D1Type::Text(new.id),
                D1Type::Text(org),
                D1Type::Text(new.repository),
                pull(),
                D1Type::Text(new.head),
                D1Type::Text(new.base),
                D1Type::Text(new.member),
                D1Type::Text(&layers),
                number(files),
                number(i64::from(new.truncated)),
                ms(now),
            ],
        )?;
        let results = self.db.batch_results(vec![supersede, add]).await?;

        // The first statement's rows: the id it superseded, if any.
        let superseded: Vec<Id> = match results.first() {
            Some(result) => result.results()?,
            None => Vec::new(),
        };
        let diff = self.find(org, new.id).await?.ok_or_else(|| {
            worker::Error::RustError("the diff started can't be read".to_string())
        })?;
        Ok(Started {
            diff,
            superseded: superseded.into_iter().map(|row| row.id).collect(),
        })
    }

    /// `org`'s diff `id`; `None` when it has none so.
    pub async fn find(&self, org: &str, id: &str) -> worker::Result<Option<Diff>> {
        let row: Option<Row> = self
            .db
            .statement(
                &format!("SELECT {DIFF} FROM diffs WHERE org_id = ?1 AND id = ?2"),
                &[D1Type::Text(org), D1Type::Text(id)],
            )?
            .first(None)
            .await?;
        row.map(Row::diff).transpose()
    }

    /// The latest [`MAX_LISTED`] diffs of pull request `pull` of `org`'s repository `repository`,
    /// newest first: the one under way, if one is, then those before it.
    pub async fn of_pull(
        &self,
        org: &str,
        repository: &str,
        pull: u32,
    ) -> worker::Result<Vec<Diff>> {
        let rows: Vec<Row> = self
            .db
            .statement(
                &format!(
                    "SELECT {DIFF} FROM diffs
                     WHERE org_id = ?1 AND repository_id = ?2 AND number = ?3
                     ORDER BY created_at DESC, rowid DESC
                     LIMIT ?4"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(repository),
                    number(i64::from(pull)),
                    number(MAX_LISTED),
                ],
            )?
            .all()
            .await?
            .results()?;
        rows.into_iter().map(Row::diff).collect()
    }

    /// Leases `org`'s oldest diff `member` started that a desktop may build (core's
    /// `claimable`) to the desktop on `device`, under the new `lease`, until [`LEASE_MS`] after
    /// `now`: it becomes `building`, heard from now, one more attempt. One statement, so of two
    /// desktops asking at once, the second finds it held and leases the next, or none. In the
    /// same batch, first, the member's diffs left stuck (core's `stuck`) fail, so none is leased
    /// a fourth time.
    ///
    ///   oldest waiting #117 at 14:00 → building, lease until 14:02, attempts 0 → 1
    pub async fn lease(
        &self,
        org: &str,
        member: &str,
        (lease, device): (&str, &str),
        now: i64,
    ) -> worker::Result<Claimed> {
        // Those whose third lease ran out, failed with core's `STUCK`.
        let fail_stuck = self.db.statement(
            "UPDATE diffs SET status = 'failed', error = ?3, lease_id = NULL,
                              updated_at = max(updated_at, ?4)
             WHERE org_id = ?1 AND started_by = ?2 AND status = 'building' AND attempts >= ?5
               AND (lease_until IS NULL OR lease_until <= ?4)",
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(STUCK),
                ms(now),
                number(i64::from(MAX_ATTEMPTS)),
            ],
        )?;

        // Then the oldest claimable: waiting, or building under a lease run out with an attempt
        // left.
        let lease = self.db.statement(
            "UPDATE diffs SET status = 'building', lease_id = ?3, lease_until = ?4 + ?5,
                              heard_at = ?4, leased_on = ?6, attempts = attempts + 1,
                              updated_at = max(updated_at, ?4)
             WHERE id = (SELECT id FROM diffs
                         WHERE org_id = ?1 AND started_by = ?2
                           AND (status = 'waiting'
                                OR (status = 'building' AND attempts < ?7
                                    AND (lease_until IS NULL OR lease_until <= ?4)))
                         ORDER BY created_at, rowid LIMIT 1)
             RETURNING id",
            &[
                D1Type::Text(org),
                D1Type::Text(member),
                D1Type::Text(lease),
                ms(now),
                ms(LEASE_MS),
                D1Type::Text(device),
                number(i64::from(MAX_ATTEMPTS)),
            ],
        )?;
        let results = self.db.batch_results(vec![fail_stuck, lease]).await?;

        // How many failed, and the one leased, if one was.
        let failed = match results.first() {
            Some(result) => changes(result)?,
            None => 0,
        };
        let leased: Vec<Id> = match results.get(1) {
            Some(result) => result.results()?,
            None => Vec::new(),
        };
        Ok(Claimed {
            id: leased.into_iter().next().map(|row| row.id),
            failed,
        })
    }

    /// Whether `org`'s diff `id` is being built under `lease`.
    pub async fn holds(&self, org: &str, id: &str, lease: &str) -> worker::Result<bool> {
        #[derive(Deserialize)]
        struct Held {
            held: i64,
        }
        let answer: Option<Held> = self
            .db
            .statement(
                &format!("SELECT EXISTS (SELECT 1 FROM diffs WHERE {HELD}) AS held"),
                &[D1Type::Text(org), D1Type::Text(id), D1Type::Text(lease)],
            )?
            .first(None)
            .await?;
        Ok(answer.is_some_and(|answer| answer.held == 1))
    }

    /// Hears from the desktop building `org`'s diff `id` under `lease` at `now`: held until
    /// [`LEASE_MS`] after it. Whether the lease still held: one run out that no other desktop
    /// took over is held again.
    ///
    ///   heard at 14:01:30 → lease until 14:03:30
    pub async fn renew(&self, org: &str, id: &str, lease: &str, now: i64) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                &format!("UPDATE diffs SET heard_at = ?4, lease_until = ?4 + ?5 WHERE {HELD}"),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(lease),
                    ms(now),
                    ms(LEASE_MS),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Keeps `groups`, checked and in order, as `org`'s diff `id`'s, built under `lease`, at
    /// `now`, and lets the lease go. Whether the lease still held.
    pub async fn built(
        &self,
        org: &str,
        id: &str,
        lease: &str,
        groups: &[Group],
        now: i64,
    ) -> worker::Result<bool> {
        let groups = json(groups)?;
        let result = self
            .db
            .statement(
                &format!(
                    "UPDATE diffs SET status = 'built', groups = ?4, lease_id = NULL,
                                      updated_at = max(updated_at, ?5)
                     WHERE {HELD}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(lease),
                    D1Type::Text(&groups),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// Records why `org`'s diff `id`, built under `lease`, couldn't be, at `now`, and lets the
    /// lease go. Whether the lease still held.
    pub async fn fail(
        &self,
        org: &str,
        id: &str,
        lease: &str,
        error: &str,
        now: i64,
    ) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                &format!(
                    "UPDATE diffs SET status = 'failed', error = ?4, lease_id = NULL,
                                      updated_at = max(updated_at, ?5)
                     WHERE {HELD}"
                ),
                &[
                    D1Type::Text(org),
                    D1Type::Text(id),
                    D1Type::Text(lease),
                    D1Type::Text(error),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(changes(&result)? == 1)
    }

    /// The ids of `org`'s repository `repository`'s diffs, for their snapshots to be removed
    /// from R2 with them.
    pub async fn ids_of_repository(
        &self,
        org: &str,
        repository: &str,
    ) -> worker::Result<Vec<String>> {
        let ids: Vec<Id> = self
            .db
            .statement(
                "SELECT id FROM diffs WHERE org_id = ?1 AND repository_id = ?2",
                &[D1Type::Text(org), D1Type::Text(repository)],
            )?
            .all()
            .await?
            .results()?;
        Ok(ids.into_iter().map(|id| id.id).collect())
    }
}
