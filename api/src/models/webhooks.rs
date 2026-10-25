//! The webhook each org's Publora sends its posts' news to (migrations/0025_webhooks.sql):
//! Publora's id for it and its signing secret, sealed (src/events.rs registers, reads and forgets
//! it).

use serde::Deserialize;
use worker::D1Type;

use super::{Db, changes, ms};

pub struct Webhooks<'a> {
    pub(super) db: &'a Db,
}

/// An org's webhook: Publora's id for it, and its signing secret, sealed.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Webhook {
    pub webhook_id: String,
    pub sealed: String,
}

impl Webhooks<'_> {
    /// `org`'s webhook; `None` when its Publora took none.
    pub async fn find(&self, org: &str) -> worker::Result<Option<Webhook>> {
        self.db
            .statement(
                "SELECT webhook_id AS webhookId, sealed FROM publora_webhooks WHERE org_id = ?1",
                &[D1Type::Text(org)],
            )?
            .first(None)
            .await
    }

    /// Keeps `webhook_id` and its `sealed` secret as `org`'s webhook, at `now`, in place of any
    /// before it.
    pub async fn save(
        &self,
        org: &str,
        webhook_id: &str,
        sealed: &str,
        now: i64,
    ) -> worker::Result<()> {
        self.db
            .statement(
                "INSERT INTO publora_webhooks (org_id, webhook_id, sealed, created_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (org_id) DO UPDATE SET webhook_id = excluded.webhook_id,
                                                    sealed = excluded.sealed,
                                                    created_at = excluded.created_at",
                &[
                    D1Type::Text(org),
                    D1Type::Text(webhook_id),
                    D1Type::Text(sealed),
                    ms(now),
                ],
            )?
            .run()
            .await?;
        Ok(())
    }

    /// Forgets `org`'s webhook; false when it had none.
    pub async fn remove(&self, org: &str) -> worker::Result<bool> {
        let result = self
            .db
            .statement(
                "DELETE FROM publora_webhooks WHERE org_id = ?1",
                &[D1Type::Text(org)],
            )?
            .run()
            .await?;
        Ok(changes(&result)? > 0)
    }
}
