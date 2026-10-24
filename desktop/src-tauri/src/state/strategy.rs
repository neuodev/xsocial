//! The actions on the org's strategy and each member's (docs/strategy.md): read and saved through
//! the API (remote/strategy.rs), merged into the brief of a writing task and texts checked
//! against it here, by core's rules (`xsocial_core::strategy`). Each lives once, here, on
//! `AppState`; the window's commands (commands/strategy.rs) and the MCP tools (mcp/strategy.rs)
//! are thin wrappers over them.
//!
//! The window saves a strategy whole, from its form; Claude changes one part at a time
//! ([`StrategyChange`], [`OwnStrategyChange`]), so a tool call cannot drop the parts it did not
//! mean to touch.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::strategy::brief::{Brief, Task, brief};
use xsocial_core::strategy::examples::Example;
use xsocial_core::strategy::lint::{Finding, lint};
use xsocial_core::strategy::member::{Aim, Fact, MemberStrategy, Pick};
use xsocial_core::strategy::org::{Audience, ChannelNote, Goal, Messaging, Positioning, Strategy};
use xsocial_core::strategy::pillars::Pillar;
use xsocial_core::strategy::style::Style;
use xsocial_core::strategy::versions::{Draft, History, Versioned};
use xsocial_core::strategy::voice::Voice;

use super::{AppState, Error};

/// The most versions a page holds.
pub const MAX_VERSIONS_PAGE: u32 = 50;

/// A change to the org's strategy, part by part: each part given replaces the one it had, each
/// left out stays. In JSON, a new tone and nothing else:
/// `{ "voice": { "traits": [ … ], "tone": { "serious": 1 }, "situations": [] } }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StrategyChange {
    #[serde(default)]
    pub positioning: Option<Positioning>,
    #[serde(default)]
    pub audiences: Option<Vec<Audience>>,
    #[serde(default)]
    pub messaging: Option<Messaging>,
    #[serde(default)]
    pub pillars: Option<Vec<Pillar>>,
    #[serde(default)]
    pub voice: Option<Voice>,
    #[serde(default)]
    pub style: Option<Style>,
    #[serde(default)]
    pub examples: Option<Vec<Example>>,
    #[serde(default)]
    pub goals: Option<Vec<Goal>>,
    #[serde(default)]
    pub channels: Option<Vec<ChannelNote>>,
    #[serde(default)]
    pub design_system: Option<Vec<String>>,
}

impl StrategyChange {
    /// `strategy` with this change's parts in place of its own.
    pub fn apply(self, strategy: Strategy) -> Strategy {
        Strategy {
            positioning: self.positioning.unwrap_or(strategy.positioning),
            audiences: self.audiences.unwrap_or(strategy.audiences),
            messaging: self.messaging.unwrap_or(strategy.messaging),
            pillars: self.pillars.unwrap_or(strategy.pillars),
            voice: self.voice.unwrap_or(strategy.voice),
            style: self.style.unwrap_or(strategy.style),
            examples: self.examples.unwrap_or(strategy.examples),
            goals: self.goals.unwrap_or(strategy.goals),
            channels: self.channels.unwrap_or(strategy.channels),
            design_system: self.design_system.unwrap_or(strategy.design_system),
        }
    }
}

/// A change to the member's own strategy, part by part, as [`StrategyChange`]; an empty `role`
/// or `instructions` clears it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnStrategyChange {
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub expertise: Option<Vec<String>>,
    #[serde(default)]
    pub facts: Option<Vec<Fact>>,
    #[serde(default)]
    pub goals: Option<Vec<Aim>>,
    #[serde(default)]
    pub org_pillars: Option<Vec<Pick>>,
    #[serde(default)]
    pub pillars: Option<Vec<Pillar>>,
    #[serde(default)]
    pub voice: Option<Voice>,
    #[serde(default)]
    pub style: Option<Style>,
    #[serde(default)]
    pub examples: Option<Vec<Example>>,
    #[serde(default)]
    pub instructions: Option<String>,
}

impl OwnStrategyChange {
    /// `strategy` with this change's parts in place of its own.
    pub fn apply(self, strategy: MemberStrategy) -> MemberStrategy {
        MemberStrategy {
            role: text(self.role, strategy.role),
            expertise: self.expertise.unwrap_or(strategy.expertise),
            facts: self.facts.unwrap_or(strategy.facts),
            goals: self.goals.unwrap_or(strategy.goals),
            org_pillars: self.org_pillars.unwrap_or(strategy.org_pillars),
            pillars: self.pillars.unwrap_or(strategy.pillars),
            voice: self.voice.unwrap_or(strategy.voice),
            style: self.style.unwrap_or(strategy.style),
            examples: self.examples.unwrap_or(strategy.examples),
            instructions: text(self.instructions, strategy.instructions),
        }
    }
}

/// A text a change gives, or the one it had: not given → `had`; " " → none; " Lead. " →
/// "Lead.".
fn text(given: Option<String>, had: Option<String>) -> Option<String> {
    let Some(given) = given else {
        return had;
    };
    let given = given.trim();
    (!given.is_empty()).then(|| given.to_string())
}

impl AppState {
    /// The org's strategy, as last saved.
    pub async fn strategy(&self) -> Result<Versioned<Strategy>, Error> {
        self.account.remote()?.strategy().await
    }

    /// Saves `strategy` as the org's, whole (admins only): its next version, unless unchanged.
    pub async fn save_strategy(&self, strategy: &Strategy) -> Result<Versioned<Strategy>, Error> {
        let saved = self.account.remote()?.save_strategy(strategy).await?;
        (self.notify)();
        Ok(saved)
    }

    /// Changes the parts of the org's strategy `change` gives (admins only), the rest as it was.
    pub async fn change_strategy(
        &self,
        change: StrategyChange,
    ) -> Result<Versioned<Strategy>, Error> {
        let current = self.strategy().await?.strategy;
        self.save_strategy(&change.apply(current)).await
    }

    /// Up to `limit` (at most [`MAX_VERSIONS_PAGE`]) of the org's strategy's versions, the latest
    /// first, from the version `from` on (the previous page's `next`).
    pub async fn strategy_versions(
        &self,
        from: Option<&str>,
        limit: u32,
    ) -> Result<History<Strategy>, Error> {
        let limit = limit.clamp(1, MAX_VERSIONS_PAGE);
        self.account.remote()?.strategy_versions(from, limit).await
    }

    /// The member's own strategy, as last saved.
    pub async fn own_strategy(&self) -> Result<Versioned<MemberStrategy>, Error> {
        self.account.remote()?.own_strategy().await
    }

    /// Saves `strategy` as the member's own, whole: its next version, unless unchanged.
    pub async fn save_own_strategy(
        &self,
        strategy: &MemberStrategy,
    ) -> Result<Versioned<MemberStrategy>, Error> {
        let saved = self.account.remote()?.save_own_strategy(strategy).await?;
        (self.notify)();
        Ok(saved)
    }

    /// Changes the parts of the member's own strategy `change` gives, the rest as it was.
    pub async fn change_own_strategy(
        &self,
        change: OwnStrategyChange,
    ) -> Result<Versioned<MemberStrategy>, Error> {
        let current = self.own_strategy().await?.strategy;
        self.save_own_strategy(&change.apply(current)).await
    }

    /// Up to `limit` of the member's own strategy's versions, the latest first, from `from` on.
    pub async fn own_strategy_versions(
        &self,
        from: Option<&str>,
        limit: u32,
    ) -> Result<History<MemberStrategy>, Error> {
        let limit = limit.clamp(1, MAX_VERSIONS_PAGE);
        self.account
            .remote()?
            .own_strategy_versions(from, limit)
            .await
    }

    /// What the admins are editing of the org's strategy (admins only); `None` when nothing is.
    pub async fn strategy_draft(&self) -> Result<Option<Draft<Strategy>>, Error> {
        self.account.remote()?.strategy_draft().await
    }

    /// Saves `strategy` as what is being edited of the org's, whole, as the form autosaves it
    /// (admins only). Publishing it is [`AppState::save_strategy`].
    pub async fn save_strategy_draft(
        &self,
        strategy: &Strategy,
    ) -> Result<Option<Draft<Strategy>>, Error> {
        let saved = self.account.remote()?.save_strategy_draft(strategy).await?;
        (self.notify)();
        Ok(saved)
    }

    /// Drops what was being edited of the org's strategy, back to its latest version.
    pub async fn discard_strategy_draft(&self) -> Result<(), Error> {
        self.account.remote()?.discard_strategy_draft().await?;
        (self.notify)();
        Ok(())
    }

    /// What the member is editing of their own strategy; `None` when nothing is.
    pub async fn own_strategy_draft(&self) -> Result<Option<Draft<MemberStrategy>>, Error> {
        self.account.remote()?.own_strategy_draft().await
    }

    /// Saves `strategy` as what the member is editing of their own, whole, as the form
    /// autosaves it. Publishing it is [`AppState::save_own_strategy`].
    pub async fn save_own_strategy_draft(
        &self,
        strategy: &MemberStrategy,
    ) -> Result<Option<Draft<MemberStrategy>>, Error> {
        let saved = self
            .account
            .remote()?
            .save_own_strategy_draft(strategy)
            .await?;
        (self.notify)();
        Ok(saved)
    }

    /// Drops what the member was editing of their own strategy, back to its latest version.
    pub async fn discard_own_strategy_draft(&self) -> Result<(), Error> {
        self.account.remote()?.discard_own_strategy_draft().await?;
        (self.notify)();
        Ok(())
    }

    /// The strategy of the org's member `member` (a user id, from the org's members).
    pub async fn member_strategy(&self, member: &str) -> Result<Versioned<MemberStrategy>, Error> {
        self.account
            .remote()?
            .member_strategy(member)
            .await?
            .ok_or_else(|| Error("No member of this org has that id.".to_string()))
    }

    /// What writing `task` for the member reads (docs/strategy.md, §6): the org's strategy and
    /// their own, merged with the org's above, cut to the task.
    pub async fn brief(&self, task: Task) -> Result<Brief, Error> {
        let remote = self.account.remote()?;
        let (org, own) = tokio::join!(remote.strategy(), remote.own_strategy());
        Ok(brief(&org?.strategy, &own?.strategy, task))
    }

    /// What `text`, written for `task`, misses of its brief that a program can tell: avoided
    /// words, length, hashtags, emoji, links, mentions (docs/strategy.md, §8).
    pub async fn check_text(&self, text: &str, task: Task) -> Result<Vec<Finding>, Error> {
        Ok(lint(text, &self.brief(task).await?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::cloud_app;
    use xsocial_core::strategy::lint::Kind;
    use xsocial_core::strategy::voice::Tone;

    #[test]
    fn changes_only_the_parts_given() {
        let mut strategy = Strategy::default();
        strategy.style.avoid = vec!["game-changer".to_string()];
        let change = StrategyChange {
            voice: Some(Voice {
                tone: Tone {
                    serious: Some(1),
                    ..Tone::default()
                },
                ..Voice::default()
            }),
            ..StrategyChange::default()
        };

        let changed = change.apply(strategy);

        assert_eq!(changed.voice.tone.serious, Some(1));
        assert_eq!(changed.style.avoid, ["game-changer"], "the rest as it was");
    }

    #[test]
    fn clears_a_members_text_given_empty_and_keeps_one_not_given() {
        let own = MemberStrategy {
            role: Some("Head of Payroll Compliance".to_string()),
            instructions: Some("Write as me.".to_string()),
            ..MemberStrategy::default()
        };
        let change = OwnStrategyChange {
            instructions: Some("  ".to_string()),
            ..OwnStrategyChange::default()
        };

        let changed = change.apply(own);

        assert_eq!(changed.instructions, None);
        assert_eq!(changed.role.as_deref(), Some("Head of Payroll Compliance"));
    }

    // The org's strategy and the member's own merge into the brief a text is checked against.
    #[tokio::test]
    async fn checks_a_text_against_the_orgs_strategy_and_the_members() {
        let (app, refreshes) = cloud_app().await;
        let avoiding = |word: &str| Style {
            avoid: vec![word.to_string()],
            ..Style::default()
        };
        app.change_strategy(StrategyChange {
            style: Some(avoiding("game-changer")),
            ..StrategyChange::default()
        })
        .await
        .unwrap();
        app.change_own_strategy(OwnStrategyChange {
            style: Some(avoiding("ninja")),
            ..OwnStrategyChange::default()
        })
        .await
        .unwrap();

        let findings = app
            .check_text("A game-changer for every payroll ninja", Task::MemberPost)
            .await
            .unwrap();

        let kinds: Vec<Kind> = findings.iter().map(|finding| finding.kind).collect();
        assert_eq!(kinds, [Kind::AvoidedWord, Kind::AvoidedWord]);
        assert_eq!(*refreshes.lock().unwrap(), 2, "each save tells the window");
        let brief = app.brief(Task::OrgPost).await.unwrap();
        assert_eq!(
            brief.style.avoid,
            ["game-changer"],
            "the org's alone on its channel"
        );
    }
}
