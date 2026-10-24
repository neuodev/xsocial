//! The MCP tools on the org's strategy and each member's (docs/strategy.md, §7, §10): one tool per
//! `AppState` action (state/strategy.rs), as the window's commands are (commands/strategy.rs), so
//! Claude reads the strategy before it writes, checks what it wrote, and changes a strategy when
//! the user asks. A table of tools of its own, `strategy_router()`, which mcp.rs joins to the
//! app's.
//!
//! Claude changes a strategy one part at a time (`update_strategy`, `update_member_strategy`):
//! each part given replaces the one it had, so a call cannot drop the parts it did not name.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::strategy::brief::{Brief, Task};
use xsocial_core::strategy::lint::Finding;
use xsocial_core::strategy::member::MemberStrategy;
use xsocial_core::strategy::org::Strategy;
use xsocial_core::strategy::versions::{History, Versioned};

use super::{Server, message};
use crate::state::strategy::{OwnStrategyChange, StrategyChange};

/// How many versions a page holds when Claude asks for none.
const VERSIONS_PAGE: u32 = 10;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemberStrategyArgs {
    /// The member's user id, from the org's members; none for the user's own.
    #[serde(default)]
    pub member_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VersionsArgs {
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many versions, 1 to 50; 10 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BriefArgs {
    /// What is being written: "org-post" (on one of the org's channels, as "we"),
    /// "member-post" (on the user's own, as "I"), "comment" (on a lead's post) or "reply" (to a
    /// lead's comment).
    pub task: Task,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckTextArgs {
    /// The text as written, whole.
    pub text: String,
    /// What it is: "org-post", "member-post", "comment" or "reply".
    pub task: Task,
}

/// What check_text finds; none when the text follows its brief in all a program can tell.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Checked {
    pub findings: Vec<Finding>,
}

#[tool_router(router = strategy_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "The org's strategy, the one source of everything written for the org and its members, above each member's own: its positioning, audiences, messages and the proof that lets each be said (the only facts about the org you may state), pillars (what it posts about, each with a share of posts), voice (traits as what it is and is not, with examples; tone on four scales from -2 to +2), style (languages, words to prefer and avoid, emoji, hashtags, links, mentions, lengths), examples of posts done right and wrong, goals, and channel notes. `version` is null until an admin first saves it. To write, read get_brief instead: it merges this with the user's own for the task."
    )]
    async fn get_strategy(&self) -> Result<Json<Versioned<Strategy>>, String> {
        self.state.strategy().await.map(Json).map_err(message)
    }

    #[tool(
        description = "Changes the org's strategy, part by part: each part given (positioning, audiences, messaging, pillars, voice, style, examples, goals, channels, designSystem) replaces that part whole, each left out stays; give a part whole, read from get_strategy, with your change made in it. Only the org's admins may; only when the user asks for it in this chat. Refused, with why, past its limits (at most 5 pillars, their shares adding up to 100 once all are given, …). Returns the strategy as saved, its new version."
    )]
    async fn update_strategy(
        &self,
        Parameters(change): Parameters<StrategyChange>,
    ) -> Result<Json<Versioned<Strategy>>, String> {
        let saved = self.state.change_strategy(change).await.map_err(message)?;
        Ok(Json(saved))
    }

    #[tool(
        description = "A member's own strategy, on top of the org's: their role, expertise, the facts about them that may be stated, why they post, the org's pillars they speak to and their own, their voice and style, their examples, and their instructions. The user's own when no `memberId` is given; every member may read every member's."
    )]
    async fn get_member_strategy(
        &self,
        Parameters(args): Parameters<MemberStrategyArgs>,
    ) -> Result<Json<Versioned<MemberStrategy>>, String> {
        let read = match args.member_id {
            Some(member) => self.state.member_strategy(&member).await,
            None => self.state.own_strategy().await,
        };
        read.map(Json).map_err(message)
    }

    #[tool(
        description = "Changes the user's own strategy, part by part, as update_strategy does the org's: each part given (role, expertise, facts, goals, orgPillars, pillars, voice, style, examples, instructions) replaces that part whole, each left out stays; an empty role or instructions clears it. Only when the user asks for it in this chat. What the org's strategy sets stays the org's: a style setting the org made holds over theirs, and words the org avoids stay avoided. Returns the strategy as saved."
    )]
    async fn update_member_strategy(
        &self,
        Parameters(change): Parameters<OwnStrategyChange>,
    ) -> Result<Json<Versioned<MemberStrategy>>, String> {
        let saved = self
            .state
            .change_own_strategy(change)
            .await
            .map_err(message)?;
        Ok(Json(saved))
    }

    #[tool(
        description = "A page of the org's strategy's versions, the latest first, each whole with who saved it and when: what changed, and what to restore (save an older version's parts with update_strategy). Page with `cursor` set to the previous page's `next` (null after the last)."
    )]
    async fn get_strategy_versions(
        &self,
        Parameters(args): Parameters<VersionsArgs>,
    ) -> Result<Json<History<Strategy>>, String> {
        let limit = args.limit.unwrap_or(VERSIONS_PAGE);
        let page = self
            .state
            .strategy_versions(args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(
        description = "A page of the user's own strategy's versions, the latest first, as get_strategy_versions gives the org's."
    )]
    async fn get_member_strategy_versions(
        &self,
        Parameters(args): Parameters<VersionsArgs>,
    ) -> Result<Json<History<MemberStrategy>>, String> {
        let limit = args.limit.unwrap_or(VERSIONS_PAGE);
        let page = self
            .state
            .own_strategy_versions(args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(
        description = "What to follow when writing for the org or the user, for one task: the org's strategy and the user's own merged, the org's above (lists add up; a setting both made is the org's; the voice is the user's on their posts and comments, the org's on its own channels), cut to the task, with the defaults for what neither set. Read it before writing any post, comment or reply, and follow it: its facts (`messaging`'s proof, `author.facts`) are the only ones you may state; its `examples` show what to aim for and what to avoid. Then check what you wrote with check_text."
    )]
    async fn get_brief(
        &self,
        Parameters(args): Parameters<BriefArgs>,
    ) -> Result<Json<Brief>, String> {
        self.state.brief(args.task).await.map(Json).map_err(message)
    }

    #[tool(
        description = "Checks a text against its task's brief, for what a program can tell: words the strategy avoids, terms it replaces, length, hashtags, emoji, links and @-mentions, each finding saying what and where (in characters). Fix every finding before calling a text done; what needs judgement (the traits, the tone) is yours to check against get_brief."
    )]
    async fn check_text(
        &self,
        Parameters(args): Parameters<CheckTextArgs>,
    ) -> Result<Json<Checked>, String> {
        let findings = self
            .state
            .check_text(&args.text, args.task)
            .await
            .map_err(message)?;
        Ok(Json(Checked { findings }))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::state::tests::cloud_app;
    use xsocial_core::strategy::lint::Kind;
    use xsocial_core::strategy::org::Positioning;
    use xsocial_core::strategy::style::Style;

    // Claude changes the org's strategy one part at a time, the rest kept, reads the brief and
    // checks a comment against it, as the instructions tell it to before writing.
    #[tokio::test]
    async fn changes_a_part_reads_the_brief_and_checks_a_text_through_the_tools() {
        let (state, _) = cloud_app().await;
        let server = Server::new(Arc::new(state));

        server
            .update_strategy(Parameters(StrategyChange {
                positioning: Some(Positioning {
                    category: Some("payroll software".into()),
                    ..Positioning::default()
                }),
                ..StrategyChange::default()
            }))
            .await
            .unwrap();
        let Json(saved) = server
            .update_strategy(Parameters(StrategyChange {
                style: Some(Style {
                    avoid: vec!["game-changer".into()],
                    ..Style::default()
                }),
                ..StrategyChange::default()
            }))
            .await
            .unwrap();
        assert_eq!(
            saved.strategy.positioning.category.as_deref(),
            Some("payroll software"),
            "the part not given kept"
        );
        assert_eq!(saved.version.map(|version| version.number), Some(2));

        let Json(brief) = server
            .get_brief(Parameters(BriefArgs {
                task: Task::Comment,
            }))
            .await
            .unwrap();
        assert_eq!(brief.style.hashtags, Some(0), "a comment's default");
        let Json(checked) = server
            .check_text(Parameters(CheckTextArgs {
                text: "A game-changer #payroll".into(),
                task: Task::Comment,
            }))
            .await
            .unwrap();
        let kinds: Vec<Kind> = checked
            .findings
            .iter()
            .map(|finding| finding.kind)
            .collect();
        assert_eq!(kinds, [Kind::AvoidedWord, Kind::TooManyHashtags]);
    }
}
