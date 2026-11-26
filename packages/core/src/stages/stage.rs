//! The stages a lead moves through, from new to converted (docs/warm.md, §2).

use crate::text_enum;

/// Where a lead stands in the cycle for its owner (`leads.owner_id`), decided by
/// [`super::staged::decide_stage`] from what the owner did, what the lead did back and how the two are
/// connected on LinkedIn. Stored on the API (`stages.stage`) and sent as kebab-case text: "new",
/// "warming", "warm", …
///
/// Each stage's doc ends with what Xsocial recommends to the owner. Xsocial never connects or
/// sends a message itself: the member does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    /// The owner never engaged with the lead: engage with their next post.
    New,
    /// The owner engaged, and the lead is not warm yet: keep engaging.
    Warming,
    /// The lead answered enough of late, by the rule's `warm` numbers: connect now, if their
    /// page says not connected.
    Warm,
    /// The owner's invitation to connect is pending: keep engaging lightly, and withdraw it once
    /// it has waited the rule's `invite_days`.
    Invited,
    /// The lead's page says they are a 1st-degree connection of the owner: send the first
    /// message.
    Connected,
    /// Connected, and a member marked the first message sent: follow up in LinkedIn's messages.
    Messaged,
    /// A member marked the lead a customer: keep engaging now and then, to keep it warm.
    Converted,
    /// The owner spent effort and the lead never answered, or the invitation stayed unanswered:
    /// keep engaging, last of all, in the hope they accept or answer one day. A new signal from
    /// the lead warms it again, with no one acting.
    Cold,
    /// The lead is archived (`leads.archived_at`): nothing, until it is unarchived.
    Abandoned,
}

text_enum!(Stage {
    New => "new",
    Warming => "warming",
    Warm => "warm",
    Invited => "invited",
    Connected => "connected",
    Messaged => "messaged",
    Converted => "converted",
    Cold => "cold",
    Abandoned => "abandoned",
});

impl Stage {
    /// Every stage, in the cycle's order, the two that leave it (cold, abandoned) last: the
    /// order the Leads screen's filter and the preview's counts list them in.
    pub const ALL: [Stage; 9] = [
        Stage::New,
        Stage::Warming,
        Stage::Warm,
        Stage::Invited,
        Stage::Connected,
        Stage::Messaged,
        Stage::Converted,
        Stage::Cold,
        Stage::Abandoned,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_each_stage_as_its_kebab_case_text() {
        let stage_texts: Vec<&str> = Stage::ALL.iter().map(|stage| stage.as_str()).collect();

        assert_eq!(
            stage_texts,
            [
                "new",
                "warming",
                "warm",
                "invited",
                "connected",
                "messaged",
                "converted",
                "cold",
                "abandoned"
            ]
        );
    }
}
