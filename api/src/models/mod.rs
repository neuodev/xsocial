//! One module per table: its row types and its queries, reached as `db.users().by_email(…)`, as
//! the desktop's models are (desktop/src-tauri/src/models). Every query of the API lives here.
//!
//! A write that must happen with others is returned as a statement for the caller to run in one
//! D1 `batch()`, which is atomic: all its statements land, or none does (accounts.rs, creating
//! an account). D1 has no other transactions.
//!
//! Values cross into D1 as JavaScript values: text, null, and numbers, which are 64-bit floats,
//! so a timestamp in milliseconds is bound as [`ms`], exact up to 2^53 (the year 287,396).

pub mod invitations;
pub mod members;
pub mod orgs;
pub mod sessions;
pub mod throttles;
pub mod users;

use worker::{D1Database, D1PreparedStatement, D1Result, D1Type};

/// The database.
pub struct Db {
    d1: D1Database,
}

impl Db {
    pub fn new(d1: D1Database) -> Self {
        Self { d1 }
    }

    pub fn invitations(&self) -> invitations::Invitations<'_> {
        invitations::Invitations { db: self }
    }

    pub fn members(&self) -> members::Members<'_> {
        members::Members { db: self }
    }

    pub fn orgs(&self) -> orgs::Orgs<'_> {
        orgs::Orgs { db: self }
    }

    pub fn sessions(&self) -> sessions::Sessions<'_> {
        sessions::Sessions { db: self }
    }

    pub fn throttles(&self) -> throttles::Throttles<'_> {
        throttles::Throttles { db: self }
    }

    pub fn users(&self) -> users::Users<'_> {
        users::Users { db: self }
    }

    /// `sql` with its `?1`, `?2`, … bound to `values`, in order.
    fn statement(&self, sql: &str, values: &[D1Type]) -> worker::Result<D1PreparedStatement> {
        self.d1.prepare(sql).bind_refs(values)
    }

    /// Runs `statements` together: all land, or none does.
    pub async fn batch(&self, statements: Vec<D1PreparedStatement>) -> worker::Result<()> {
        self.d1.batch(statements).await?;
        Ok(())
    }
}

/// How many rows a statement changed. D1 always counts them; a result without a count is a
/// failure, not none.
fn changes(result: &D1Result) -> worker::Result<usize> {
    result
        .meta()?
        .and_then(|meta| meta.changes)
        .ok_or_else(|| worker::Error::RustError("D1 gave no count of the rows changed".into()))
}

/// A timestamp, in milliseconds, as D1 takes a number.
fn ms(value: i64) -> D1Type<'static> {
    D1Type::Real(value as f64)
}
