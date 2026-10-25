//! The actions on the org's strategy and each member's (docs/strategy.md): read and saved through
//! the API (remote/strategy.rs), merged into the brief of a writing task and texts checked
//! against it here, by core's rules (`xsocial_core::strategy`). Each lives once, here, on
//! `AppState`; the window's commands (commands/strategy.rs) and the MCP tools (mcp/strategy.rs)
//! are thin wrappers over them.
//!
//! The window saves a strategy whole, from its form; Claude changes one part or one item at a time
//! ([`StrategyChange`], [`OwnStrategyChange`], drafting.rs), so a tool call cannot drop the parts
//! it did not mean to touch. Both, the org's and a member's alike, change a strategy's one draft,
//! publishing it only as a step of its own.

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

use super::drafting::{self, MemberItem, MemberList, OrgItem, OrgList};
use super::{AppState, Error, Topic};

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
        (self.notify)(&[Topic::Strategy]);
        Ok(saved)
    }

    /// Updates the org's one draft with the parts `change` gives, whole (admins only), the rest
    /// as it was: what the agent does for a part like voice or style. Never publishes: that is
    /// its own step, an admin's ([`AppState::publish_strategy`], Publish in the window). The
    /// draft as saved; `None` when it now matches the latest version, so nothing is left to
    /// publish.
    pub async fn update_strategy_draft(
        &self,
        change: StrategyChange,
    ) -> Result<Option<Draft<Strategy>>, Error> {
        let current = self.drafting().await?;
        self.save_strategy_draft(&change.apply(current)).await
    }

    /// Sets one item in the org's draft (admins only, drafting.rs): a text, or a list's item at
    /// `at`, or added. Refused, with why, for an `at` past the list's end. The draft as saved.
    pub async fn set_strategy_item(
        &self,
        item: OrgItem,
        at: Option<usize>,
    ) -> Result<Option<Draft<Strategy>>, Error> {
        let current = self.drafting().await?;
        let set = drafting::set_org(current, item, at).map_err(Error)?;
        self.save_strategy_draft(&set).await
    }

    /// Removes the item at `at` in `list` from the org's draft (admins only, drafting.rs).
    /// Refused, with why, for an `at` past the list's end. The draft as saved.
    pub async fn remove_strategy_item(
        &self,
        list: OrgList,
        at: usize,
    ) -> Result<Option<Draft<Strategy>>, Error> {
        let current = self.drafting().await?;
        let removed = drafting::remove_org(current, list, at).map_err(Error)?;
        self.save_strategy_draft(&removed).await
    }

    /// What a change to the org's strategy goes on: its one draft, an admin's or the agent's,
    /// so every change adds to it; else, with none, the latest version, which the change then
    /// starts the draft from.
    async fn drafting(&self) -> Result<Strategy, Error> {
        match self.strategy_draft().await? {
            Some(draft) => Ok(draft.strategy),
            None => Ok(self.strategy().await?.strategy),
        }
    }

    /// Publishes what is being edited of the org's strategy (admins only): its next version,
    /// held to the strategy's limits, which a draft is not, and the draft dropped. Refused when
    /// nothing is being edited.
    pub async fn publish_strategy(&self) -> Result<Versioned<Strategy>, Error> {
        let Some(draft) = self.strategy_draft().await? else {
            return Err(Error(
                "Nothing is drafted to publish: draft the strategy first.".into(),
            ));
        };
        self.save_strategy(&draft.strategy).await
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

    /// Deletes the org's strategy's older version `id` (admins only), the others keeping their
    /// numbers. Refused, with why, for the current one, and for no version of the org's.
    pub async fn delete_strategy_version(&self, id: &str) -> Result<(), Error> {
        let deleted = self.account.remote()?.delete_strategy_version(id).await?;
        self.deleted_version(deleted)
    }

    /// Deletes the member's own strategy's older version `id`, as the org's above.
    pub async fn delete_own_strategy_version(&self, id: &str) -> Result<(), Error> {
        let deleted = self
            .account
            .remote()?
            .delete_own_strategy_version(id)
            .await?;
        self.deleted_version(deleted)
    }

    /// A version's deletion told to the window; one there was none of, an error saying so.
    fn deleted_version(&self, deleted: bool) -> Result<(), Error> {
        if !deleted {
            return Err(Error("No version of this strategy has that id.".into()));
        }
        (self.notify)(&[Topic::Strategy]);
        Ok(())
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
        (self.notify)(&[Topic::Strategy]);
        Ok(saved)
    }

    /// Updates the member's one draft of their own strategy with the parts `change` gives, the
    /// rest as it was, as [`AppState::update_strategy_draft`] does the org's: never publishing
    /// ([`AppState::publish_own_strategy`], Publish in the window). The draft as saved; `None`
    /// when it now matches their latest version.
    pub async fn update_own_strategy_draft(
        &self,
        change: OwnStrategyChange,
    ) -> Result<Option<Draft<MemberStrategy>>, Error> {
        let current = self.own_drafting().await?;
        self.save_own_strategy_draft(&change.apply(current)).await
    }

    /// Sets one item in the member's own draft (drafting.rs): a text, or a list's item at `at`,
    /// or added. Refused, with why, for an `at` past the list's end. The draft as saved.
    pub async fn set_own_strategy_item(
        &self,
        item: MemberItem,
        at: Option<usize>,
    ) -> Result<Option<Draft<MemberStrategy>>, Error> {
        let current = self.own_drafting().await?;
        let set = drafting::set_member(current, item, at).map_err(Error)?;
        self.save_own_strategy_draft(&set).await
    }

    /// Removes the item at `at` in `list` from the member's own draft (drafting.rs). Refused,
    /// with why, for an `at` past the list's end. The draft as saved.
    pub async fn remove_own_strategy_item(
        &self,
        list: MemberList,
        at: usize,
    ) -> Result<Option<Draft<MemberStrategy>>, Error> {
        let current = self.own_drafting().await?;
        let removed = drafting::remove_member(current, list, at).map_err(Error)?;
        self.save_own_strategy_draft(&removed).await
    }

    /// What a change to the member's own strategy goes on: their one draft, else their latest
    /// version, which the change then starts the draft from.
    async fn own_drafting(&self) -> Result<MemberStrategy, Error> {
        match self.own_strategy_draft().await? {
            Some(draft) => Ok(draft.strategy),
            None => Ok(self.own_strategy().await?.strategy),
        }
    }

    /// Publishes the member's own draft: their next version, held to the strategy's limits, and
    /// the draft dropped. Refused when nothing is drafted.
    pub async fn publish_own_strategy(&self) -> Result<Versioned<MemberStrategy>, Error> {
        let Some(draft) = self.own_strategy_draft().await? else {
            return Err(Error(
                "Nothing is drafted to publish: draft your strategy first.".into(),
            ));
        };
        self.save_own_strategy(&draft.strategy).await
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
        (self.notify)(&[Topic::Strategy]);
        Ok(saved)
    }

    /// Drops what was being edited of the org's strategy, back to its latest version.
    pub async fn discard_strategy_draft(&self) -> Result<(), Error> {
        self.account.remote()?.discard_strategy_draft().await?;
        (self.notify)(&[Topic::Strategy]);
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
        (self.notify)(&[Topic::Strategy]);
        Ok(saved)
    }

    /// Drops what the member was editing of their own strategy, back to its latest version.
    pub async fn discard_own_strategy_draft(&self) -> Result<(), Error> {
        self.account.remote()?.discard_own_strategy_draft().await?;
        (self.notify)(&[Topic::Strategy]);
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

    // The org's strategy and the member's own, each drafted and then published, merge into the
    // brief a text is checked against.
    #[tokio::test]
    async fn checks_a_text_against_the_orgs_strategy_and_the_members() {
        let (app, refreshes) = cloud_app().await;
        let avoiding = |word: &str| Style {
            avoid: vec![word.to_string()],
            ..Style::default()
        };
        app.update_strategy_draft(StrategyChange {
            style: Some(avoiding("game-changer")),
            ..StrategyChange::default()
        })
        .await
        .unwrap();
        app.publish_strategy().await.unwrap();
        app.update_own_strategy_draft(OwnStrategyChange {
            style: Some(avoiding("ninja")),
            ..OwnStrategyChange::default()
        })
        .await
        .unwrap();
        app.publish_own_strategy().await.unwrap();

        let findings = app
            .check_text("A game-changer for every payroll ninja", Task::MemberPost)
            .await
            .unwrap();

        let kinds: Vec<Kind> = findings.iter().map(|finding| finding.kind).collect();
        assert_eq!(kinds, [Kind::AvoidedWord, Kind::AvoidedWord]);
        assert_eq!(
            *refreshes.lock().unwrap(),
            4,
            "each save tells the window: each draft, and its publishing"
        );
        let brief = app.brief(Task::OrgPost).await.unwrap();
        assert_eq!(
            brief.style.avoid,
            ["game-changer"],
            "the org's alone on its channel"
        );
    }
}
