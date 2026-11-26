//! What only a member can say of a lead (docs/warm.md, §1): Xsocial does not see LinkedIn's
//! messages yet, nor who became a customer.

use crate::text_enum;

/// What a member said of a lead, one of each at most, removed to take it back. Stored on the API
/// (`marks.mark`) and sent as kebab-case text: "messaged", "converted".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// They sent the lead the first message. It counts only once the two are connected: before
    /// that, the stage follows the connection.
    Messaged,
    /// The lead became a customer, which ends the cycle whatever else holds.
    Converted,
}

text_enum!(Mark {
    Messaged => "messaged",
    Converted => "converted",
});
