//! How collection follows the stages (docs/warm.md, §7). A run checks every lead but the
//! abandoned ones, whatever its stage: a connected lead may not have answered the first message
//! yet, a cold one may still accept the invitation or answer one day, so engaging goes on. The
//! stage only decides who is checked first, as a run's budget never reaches every lead: it goes
//! first where an engagement moves a lead most, before the connection.
//!
//! The band is that order, which the desktop's (desktop/src-tauri/src/priority.rs) sorts by ahead
//! of its own keys (tier, last checked, importance, tags), which still order the leads inside a
//! band.

use super::stage::Stage;
use crate::priority::Tier;

/// Which leads a run checks first, by their tier and stage. Declared in the order a run checks
/// them, so Rust sorts `FirstLook < BeforeConnection < … < Cold`, and the order sorts by it
/// before its own keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CollectionBand {
    /// A lead of the `fresh` tier, whatever its stage: its first look, which tells its tier.
    FirstLook,
    /// Before the connection, where an engagement moves the lead most: new, warming, warm and
    /// invited, together.
    BeforeConnection,
    /// Connected or messaged: engaging keeps the owner in mind while the first message waits
    /// for an answer.
    Connected,
    /// A customer: engaging keeps the relationship warm.
    Converted,
    /// Cold, last, in the hope they accept the invitation or answer one day; and abandoned,
    /// which runs leave out (archived leads are never candidates).
    Cold,
}

/// Assigns a lead its band from its tier and stage: a fresh lead → first look, whatever its
/// stage; an active warm one → before the connection; a dormant messaged one → connected.
pub fn assign_collection_band(tier: Tier, stage: Stage) -> CollectionBand {
    if tier == Tier::Fresh {
        return CollectionBand::FirstLook;
    }
    match stage {
        Stage::New | Stage::Warming | Stage::Warm | Stage::Invited => {
            CollectionBand::BeforeConnection
        }
        Stage::Connected | Stage::Messaged => CollectionBand::Connected,
        Stage::Converted => CollectionBand::Converted,
        Stage::Cold | Stage::Abandoned => CollectionBand::Cold,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_a_fresh_lead_first_whatever_its_stage() {
        assert_eq!(
            assign_collection_band(Tier::Fresh, Stage::Converted),
            CollectionBand::FirstLook
        );
        assert_eq!(
            assign_collection_band(Tier::Fresh, Stage::Cold),
            CollectionBand::FirstLook
        );
    }

    #[test]
    fn checks_the_stages_before_the_connection_together_then_the_rest() {
        let bands_in_stage_order: Vec<CollectionBand> = Stage::ALL
            .iter()
            .map(|stage| assign_collection_band(Tier::Active, *stage))
            .collect();

        assert_eq!(
            bands_in_stage_order,
            [
                CollectionBand::BeforeConnection,
                CollectionBand::BeforeConnection,
                CollectionBand::BeforeConnection,
                CollectionBand::BeforeConnection,
                CollectionBand::Connected,
                CollectionBand::Connected,
                CollectionBand::Converted,
                CollectionBand::Cold,
                CollectionBand::Cold,
            ]
        );
        assert!(CollectionBand::FirstLook < CollectionBand::BeforeConnection);
        assert!(CollectionBand::Converted < CollectionBand::Cold);
    }
}
