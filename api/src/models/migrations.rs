//! The migrations applied to the database: wrangler's own `d1_migrations` table, one row per
//! file of migrations/ it applied (`wrangler d1 migrations apply`), which no migration of ours
//! makes and nothing of ours writes. Read by `GET /health` (health.rs).

use super::Db;

pub struct Migrations<'a> {
    pub(super) db: &'a Db,
}

impl Migrations<'_> {
    /// How many migrations the database has applied: 31 once 0001_accounts.sql to
    /// 0031_paces.sql are in. Answering at all proves D1 is reached.
    pub async fn applied(&self) -> worker::Result<i64> {
        // `count(*)` always gives one row, so `first` finding none is D1 failing, said as such.
        self.db
            .statement("SELECT count(*) AS applied FROM d1_migrations", &[])?
            .first::<i64>(Some("applied"))
            .await?
            .ok_or_else(|| worker::Error::RustError("count(*) gave no row".into()))
    }
}
