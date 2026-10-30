//! A repository's layers (`repository_layers`, 0046_layers.sql), in their order, each read into
//! core's `layers::Layer`, the shape the desktop reads too (the rules: packages/core, `layers`).
//! Kept whole: [`Layers::replace`] puts a new list in place of the old in one batch.

use worker::D1Type;
use xsocial_core::layers::Layer;

use super::{Db, number};

pub struct Layers<'a> {
    pub(super) db: &'a Db,
}

impl Layers<'_> {
    /// `org`'s repository `repository`'s layers, in their order: Schema, Models, … UI.
    pub async fn list(&self, org: &str, repository: &str) -> worker::Result<Vec<Layer>> {
        self.db
            .statement(
                "SELECT name, description FROM repository_layers
                 WHERE org_id = ?1 AND repository_id = ?2
                 ORDER BY position",
                &[D1Type::Text(org), D1Type::Text(repository)],
            )?
            .all()
            .await?
            .results()
    }

    /// Puts `layers` (checked and trimmed by the caller, core's `check_layers`) in place of
    /// `org`'s repository `repository`'s, in their order: one batch, all of it or none, so the
    /// list is never seen half saved. The route has checked the repository is the org's.
    ///
    ///   [Schema, Models, UI] → positions 0, 1, 2; [] → no layers
    pub async fn replace(
        &self,
        org: &str,
        repository: &str,
        layers: &[Layer],
    ) -> worker::Result<()> {
        // The old list goes first, so a name moving place never meets itself.
        let mut statements = vec![self.db.statement(
            "DELETE FROM repository_layers WHERE org_id = ?1 AND repository_id = ?2",
            &[D1Type::Text(org), D1Type::Text(repository)],
        )?];

        // Then each layer at its place: Schema at 0, Models at 1, …
        for (position, layer) in layers.iter().enumerate() {
            let position = i64::try_from(position)
                .map_err(|_| worker::Error::RustError("too many layers".to_string()))?;
            statements.push(self.db.statement(
                "INSERT INTO repository_layers (org_id, repository_id, position, name, description)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                &[
                    D1Type::Text(org),
                    D1Type::Text(repository),
                    number(position),
                    D1Type::Text(&layer.name),
                    D1Type::Text(&layer.description),
                ],
            )?);
        }
        self.db.batch(statements).await
    }
}
