//! The MCP tools on the org's strategy and each member's (docs/strategy.md, §7, §10): one tool per
//! `AppState` action (state/strategy.rs), as the window's commands are (commands/strategy.rs), so
//! Claude reads the strategy before it writes, checks what it wrote, and changes a strategy when
//! the user asks. A table of tools of its own, `strategy_router()`, which mcp.rs joins to the
//! app's.
//!
//! The org's and the user's own are changed alike, each named for whose it is (`…_org_strategy…`,
//! `…_member_strategy…`), in its one draft, read first (`get_org_strategy_draft`,
//! `get_member_strategy_draft`): an item at a time (`set_…_item`, `remove_…_item`,
//! state/drafting.rs), or a whole part (`update_…_draft`), each part given replacing the one it
//! had, so a call cannot drop the parts it did not name. Neither is published as it changes:
//! publishing is its own step (`publish_org_strategy`, `publish_member_strategy`, or Publish in
//! the window), taken only when the user asks.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::strategy::brief::{Brief, Task};
use xsocial_core::strategy::lint::Finding;
use xsocial_core::strategy::member::MemberStrategy;
use xsocial_core::strategy::org::Strategy;
use xsocial_core::strategy::versions::{Draft, History, Versioned};

use super::{Server, message};
use crate::state::drafting::{MemberItem, MemberList, OrgItem, OrgList};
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
pub struct VersionArgs {
    /// The version's id, its `version.id` as the versions list it.
    pub version_id: String,
}

/// What deleting a version answers: the version deleted.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeletedVersion {
    pub deleted: String,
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

/// A strategy's one draft, the org's (`S` a `Strategy`) or the user's own (a `MemberStrategy`),
/// whole, as it stands (read, or as an edit saved it), to publish; null when there is none, or
/// it now matches the published strategy, so there is nothing to publish. In JSON:
/// `{ "draft": { "strategy": { … }, "basedOn": "0d6b…", "updatedBy": "<user>", "updatedAt": … } }`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Drafted<S> {
    pub draft: Option<Draft<S>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetOrgItemArgs {
    /// The item, by its kind: { "kind": "category", "value": "AI hiring agent" }, or
    /// { "kind": "goal", "value": { "what": "demo requests", "measure": "40 a quarter" } }.
    pub item: OrgItem,
    /// For a list's item, its place in the draft's list, from 0, to replace the one there;
    /// none to add it at the end (an audience or pillar whose id is there replaces that one).
    /// Not for a text.
    #[serde(default)]
    pub at: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveOrgItemArgs {
    /// The list: "alternatives", "differentiators", "audiences", "messages", "pillars",
    /// "examples", "goals" or "channels".
    pub list: OrgList,
    /// The item's place in the draft's list, from 0.
    pub at: usize,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetMemberItemArgs {
    /// The item, by its kind: { "kind": "role", "value": "Head of Payroll Compliance" }, or
    /// { "kind": "org-pillar", "value": { "id": "fear", "share": 50 } }.
    pub item: MemberItem,
    /// For a list's item, its place in the draft's list, from 0, to replace the one there;
    /// none to add it at the end (one already there, by its id or itself, is replaced instead).
    /// Not for a text.
    #[serde(default)]
    pub at: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveMemberItemArgs {
    /// The list: "expertise", "facts", "goals", "org-pillars", "pillars" or "examples".
    pub list: MemberList,
    /// The item's place in the draft's list, from 0.
    pub at: usize,
}

#[tool_router(router = strategy_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "The org's strategy as published, the one source of everything written for the org and its members, above each member's own: its positioning, audiences, messages and the proof that lets each be said (the only facts about the org you may state), pillars (what it posts about, each with a share of posts), voice (traits as what it is and is not, with examples; tone on four scales from -2 to +2), style (languages, words to prefer and avoid, emoji, hashtags, links, mentions, lengths), examples of posts done right and wrong, goals, and channel notes. `version` is null until an admin first publishes it. To write, read get_brief instead: it merges this with the user's own for the task."
    )]
    async fn get_org_strategy(&self) -> Result<Json<Versioned<Strategy>>, String> {
        self.state.strategy().await.map(Json).map_err(message)
    }

    #[tool(
        description = "The org's strategy's one draft, as it stands: what the admins and you have changed and not yet published, shown in the Strategy page. Null when there is none. Read it before changing the org's strategy, and change what it holds: every change goes on this one draft (update_org_strategy_draft, set_org_strategy_item, remove_org_strategy_item), never a new one. Admins only."
    )]
    async fn get_org_strategy_draft(&self) -> Result<Json<Drafted<Strategy>>, String> {
        let draft = self.state.strategy_draft().await.map_err(message)?;
        Ok(Json(Drafted { draft }))
    }

    #[tool(
        description = "Updates the org's strategy's one draft with whole parts, without publishing: each part given (positioning, audiences, messaging, pillars, voice, style, examples, goals, channels, designSystem) replaces that part whole in the draft, each left out stays. For one item (the category, an audience, a goal) use set_org_strategy_item instead. Give a part whole, read from get_org_strategy_draft (else get_org_strategy when there is no draft yet), with your change made in it. The draft starts from what is published when there is none. Only the org's admins may; only when the user asks for it in this chat. A draft is not held to the strategy's limits: publishing is (at most 5 pillars, their shares adding up to 100 once all are given, …). Returns the draft as saved; null when it now matches what is published."
    )]
    async fn update_org_strategy_draft(
        &self,
        Parameters(change): Parameters<StrategyChange>,
    ) -> Result<Json<Drafted<Strategy>>, String> {
        let draft = self
            .state
            .update_strategy_draft(change)
            .await
            .map_err(message)?;
        Ok(Json(Drafted { draft }))
    }

    #[tool(
        description = "Sets one item in the org's strategy's one draft, without publishing, the rest as it was: the positioning's one-liner or category, or the value proposition (\"one-liner\", \"category\", \"value-proposition\": a text, empty to clear); or one alternative, differentiator, audience, message (with its proof), pillar, example, goal or channel note (\"alternative\", \"differentiator\", \"audience\", \"message\", \"pillar\", \"example\", \"goal\", \"channel\": the item whole, as get_org_strategy_draft shows it). A list's item replaces the one at `at` (its place in the draft's list, from 0), or is added at the end without one; an audience or pillar whose id is in the draft replaces that one. Only the org's admins may; only when the user asks. Refused, with why, for an `at` past the list's end. Returns the draft as saved."
    )]
    async fn set_org_strategy_item(
        &self,
        Parameters(args): Parameters<SetOrgItemArgs>,
    ) -> Result<Json<Drafted<Strategy>>, String> {
        let draft = self
            .state
            .set_strategy_item(args.item, args.at)
            .await
            .map_err(message)?;
        Ok(Json(Drafted { draft }))
    }

    #[tool(
        description = "Removes one item from a list of the org's strategy's one draft, without publishing: the item at `at` (its place, from 0, as get_org_strategy_draft lists it) in alternatives, differentiators, audiences, messages, pillars, examples, goals or channels. Only the org's admins may; only when the user asks. Refused, with why, for an `at` past the list's end. Returns the draft as saved."
    )]
    async fn remove_org_strategy_item(
        &self,
        Parameters(args): Parameters<RemoveOrgItemArgs>,
    ) -> Result<Json<Drafted<Strategy>>, String> {
        let draft = self
            .state
            .remove_strategy_item(args.list, args.at)
            .await
            .map_err(message)?;
        Ok(Json(Drafted { draft }))
    }

    #[tool(
        description = "Drops the org's strategy's draft, every change in it unpublished, back to what is published: as Discard does in the Strategy page. Only when the user asks for it in this chat; only the org's admins may. Returns the draft now: null."
    )]
    async fn discard_org_strategy_draft(&self) -> Result<Json<Drafted<Strategy>>, String> {
        self.state.discard_strategy_draft().await.map_err(message)?;
        Ok(Json(Drafted { draft: None }))
    }

    #[tool(
        description = "Publishes the org's strategy's draft as its next version, the one every writer follows, and drops the draft. Its own step: only when the user explicitly asks to publish it in this chat, never as part of changing it. Only the org's admins may. Refused, with why, when nothing is drafted, or past the strategy's limits (fix the draft with set_org_strategy_item or update_org_strategy_draft, then publish). Returns the strategy as published, its new version."
    )]
    async fn publish_org_strategy(&self) -> Result<Json<Versioned<Strategy>>, String> {
        let published = self.state.publish_strategy().await.map_err(message)?;
        Ok(Json(published))
    }

    #[tool(
        description = "A page of the org's strategy's published versions, the latest first, each whole with who published it and when: what changed, and what to restore (put an older version's parts in the draft with update_org_strategy_draft, then publish when the user asks). Page with `cursor` set to the previous page's `next` (null after the last)."
    )]
    async fn get_org_strategy_versions(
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
        description = "Deletes an older version of the org's strategy, for good, as its History does: the others keep their numbers. Never the current one, the strategy itself (refused, with why: publish another first). Only when the user asks for it in this chat; only the org's admins may. `versionId` is its `version.id` from get_org_strategy_versions."
    )]
    async fn delete_org_strategy_version(
        &self,
        Parameters(args): Parameters<VersionArgs>,
    ) -> Result<Json<DeletedVersion>, String> {
        self.state
            .delete_strategy_version(&args.version_id)
            .await
            .map_err(message)?;
        Ok(Json(DeletedVersion {
            deleted: args.version_id,
        }))
    }

    #[tool(
        description = "A member's own strategy as published, on top of the org's: their role, expertise, the facts about them that may be stated, why they post, the org's pillars they speak to and their own, their voice and style, their examples, and their instructions. The user's own when no `memberId` is given; every member may read every member's."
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
        description = "The user's own strategy's one draft, as it stands: what they and you have changed and not yet published, shown in the Strategy page under their name. Null when there is none. Read it before changing their strategy, and change what it holds: every change goes on this one draft (update_member_strategy_draft, set_member_strategy_item, remove_member_strategy_item), never a new one."
    )]
    async fn get_member_strategy_draft(&self) -> Result<Json<Drafted<MemberStrategy>>, String> {
        let draft = self.state.own_strategy_draft().await.map_err(message)?;
        Ok(Json(Drafted { draft }))
    }

    #[tool(
        description = "Updates the user's own strategy's one draft with whole parts, without publishing, as update_org_strategy_draft does the org's: each part given (role, expertise, facts, goals, orgPillars, pillars, voice, style, examples, instructions) replaces that part whole in the draft, each left out stays; an empty role or instructions clears it. For one item (their role, a fact, an org pillar they speak to) use set_member_strategy_item instead. Give a part whole, read from get_member_strategy_draft (else get_member_strategy when there is no draft yet), with your change made in it. Only when the user asks for it in this chat. What the org's strategy sets stays the org's: a style setting the org made holds over theirs, and words the org avoids stay avoided. Returns the draft as saved; null when it now matches what is published."
    )]
    async fn update_member_strategy_draft(
        &self,
        Parameters(change): Parameters<OwnStrategyChange>,
    ) -> Result<Json<Drafted<MemberStrategy>>, String> {
        let draft = self
            .state
            .update_own_strategy_draft(change)
            .await
            .map_err(message)?;
        Ok(Json(Drafted { draft }))
    }

    #[tool(
        description = "Sets one item in the user's own strategy's one draft, without publishing, the rest as it was: their role or instructions (\"role\", \"instructions\": a text, empty to clear); or one area of expertise (\"expertise\": a text), fact (\"fact\": { text, source }), goal (\"goal\": \"thought-leadership\", \"hiring\", \"sales\" or \"community\"), org pillar they speak to (\"org-pillar\": { id, share }), pillar of their own (\"pillar\") or example (\"example\"), whole, as get_member_strategy_draft shows it. A list's item replaces the one at `at` (its place in the draft's list, from 0), or is added at the end without one; one already there (an org pillar or pillar by its id, a goal or area of expertise by itself) is replaced instead of added twice. Only when the user asks. Refused, with why, for an `at` past the list's end. Returns the draft as saved."
    )]
    async fn set_member_strategy_item(
        &self,
        Parameters(args): Parameters<SetMemberItemArgs>,
    ) -> Result<Json<Drafted<MemberStrategy>>, String> {
        let draft = self
            .state
            .set_own_strategy_item(args.item, args.at)
            .await
            .map_err(message)?;
        Ok(Json(Drafted { draft }))
    }

    #[tool(
        description = "Removes one item from a list of the user's own strategy's one draft, without publishing: the item at `at` (its place, from 0, as get_member_strategy_draft lists it) in expertise, facts, goals, org-pillars, pillars or examples. Only when the user asks. Refused, with why, for an `at` past the list's end. Returns the draft as saved."
    )]
    async fn remove_member_strategy_item(
        &self,
        Parameters(args): Parameters<RemoveMemberItemArgs>,
    ) -> Result<Json<Drafted<MemberStrategy>>, String> {
        let draft = self
            .state
            .remove_own_strategy_item(args.list, args.at)
            .await
            .map_err(message)?;
        Ok(Json(Drafted { draft }))
    }

    #[tool(
        description = "Drops the user's own strategy's draft, every change in it unpublished, back to what is published: as Discard does in the Strategy page. Only when the user asks for it in this chat. Returns the draft now: null."
    )]
    async fn discard_member_strategy_draft(&self) -> Result<Json<Drafted<MemberStrategy>>, String> {
        self.state
            .discard_own_strategy_draft()
            .await
            .map_err(message)?;
        Ok(Json(Drafted { draft: None }))
    }

    #[tool(
        description = "Publishes the user's own strategy's draft as its next version, the one written for them follows, and drops the draft. Its own step: only when the user explicitly asks to publish it in this chat, never as part of changing it. Refused, with why, when nothing is drafted, or past the strategy's limits (fix the draft with set_member_strategy_item or update_member_strategy_draft, then publish). Returns the strategy as published, its new version."
    )]
    async fn publish_member_strategy(&self) -> Result<Json<Versioned<MemberStrategy>>, String> {
        let published = self.state.publish_own_strategy().await.map_err(message)?;
        Ok(Json(published))
    }

    #[tool(
        description = "A page of the user's own strategy's published versions, the latest first, as get_org_strategy_versions gives the org's."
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
        description = "Deletes an older version of the user's own strategy, for good, as delete_org_strategy_version does the org's: never the current one. Only when the user asks for it in this chat. `versionId` is its `version.id` from get_member_strategy_versions."
    )]
    async fn delete_member_strategy_version(
        &self,
        Parameters(args): Parameters<VersionArgs>,
    ) -> Result<Json<DeletedVersion>, String> {
        self.state
            .delete_own_strategy_version(&args.version_id)
            .await
            .map_err(message)?;
        Ok(Json(DeletedVersion {
            deleted: args.version_id,
        }))
    }

    #[tool(
        description = "What to follow when writing for the org or the user, for one task: the org's strategy and the user's own, as published, merged, the org's above (lists add up; a setting both made is the org's; the voice is the user's on their posts and comments, the org's on its own channels), cut to the task, with the defaults for what neither set. Read it before writing any post, comment or reply, and follow it: its facts (`messaging`'s proof, `author.facts`) are the only ones you may state; its `examples` show what to aim for and what to avoid. Then check what you wrote with check_text."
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
    use xsocial_core::strategy::member::Aim;
    use xsocial_core::strategy::org::Goal;
    use xsocial_core::strategy::style::Style;

    // Claude changes the org's one draft, a part and then items at a time, each change kept,
    // nothing published until it publishes as a step of its own; then reads the brief and checks
    // a comment against it, as the instructions tell it to before writing.
    #[tokio::test]
    async fn edits_one_draft_publishes_apart_reads_the_brief_and_checks_a_text() {
        let (state, _) = cloud_app().await;
        let server = Server::new(Arc::new(state));
        let goal = |what: &str| Goal {
            what: what.into(),
            measure: None,
        };

        server
            .update_org_strategy_draft(Parameters(StrategyChange {
                style: Some(Style {
                    avoid: vec!["game-changer".into()],
                    ..Style::default()
                }),
                ..StrategyChange::default()
            }))
            .await
            .unwrap();
        for item in [
            OrgItem::Category("payroll software".into()),
            OrgItem::Goal(goal("demo requests")),
            OrgItem::Goal(goal("newsletter sign-ups")),
        ] {
            server
                .set_org_strategy_item(Parameters(SetOrgItemArgs { item, at: None }))
                .await
                .unwrap();
        }
        server
            .remove_org_strategy_item(Parameters(RemoveOrgItemArgs {
                list: OrgList::Goals,
                at: 0,
            }))
            .await
            .unwrap();

        let Json(read) = server.get_org_strategy_draft().await.unwrap();
        let draft = read.draft.expect("one draft, every change in it");
        assert_eq!(
            draft.strategy.positioning.category.as_deref(),
            Some("payroll software")
        );
        assert_eq!(
            draft.strategy.style.avoid,
            ["game-changer"],
            "the part kept"
        );
        assert_eq!(draft.strategy.goals, [goal("newsletter sign-ups")]);
        let Json(published) = server.get_org_strategy().await.unwrap();
        assert_eq!(
            published.version, None,
            "changing the draft publishes nothing"
        );
        assert!(
            server
                .remove_org_strategy_item(Parameters(RemoveOrgItemArgs {
                    list: OrgList::Goals,
                    at: 5,
                }))
                .await
                .is_err(),
            "no goal at 5"
        );

        let Json(published) = server.publish_org_strategy().await.unwrap();
        assert_eq!(published.version.map(|version| version.number), Some(1));
        assert_eq!(
            published.strategy.style.avoid,
            ["game-changer"],
            "the draft, published"
        );
        assert!(
            server.publish_org_strategy().await.is_err(),
            "nothing left drafted to publish"
        );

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

    // The user's own strategy is changed as the org's is: a part and items in its one draft,
    // nothing published until it publishes apart; a draft discarded leaves what is published.
    #[tokio::test]
    async fn edits_the_members_one_draft_and_publishes_it_apart() {
        let (state, _) = cloud_app().await;
        let server = Server::new(Arc::new(state));

        server
            .update_member_strategy_draft(Parameters(OwnStrategyChange {
                role: Some("Head of Payroll Compliance".into()),
                ..OwnStrategyChange::default()
            }))
            .await
            .unwrap();
        for item in [
            MemberItem::Expertise("payroll law".into()),
            MemberItem::Goal(Aim::Hiring),
            MemberItem::Goal(Aim::Sales),
        ] {
            server
                .set_member_strategy_item(Parameters(SetMemberItemArgs { item, at: None }))
                .await
                .unwrap();
        }
        server
            .remove_member_strategy_item(Parameters(RemoveMemberItemArgs {
                list: MemberList::Goals,
                at: 0,
            }))
            .await
            .unwrap();

        let Json(read) = server.get_member_strategy_draft().await.unwrap();
        let draft = read.draft.expect("one draft, every change in it");
        assert_eq!(
            draft.strategy.role.as_deref(),
            Some("Head of Payroll Compliance")
        );
        assert_eq!(draft.strategy.expertise, ["payroll law"]);
        assert_eq!(draft.strategy.goals, [Aim::Sales]);
        let Json(own) = server
            .get_member_strategy(Parameters(MemberStrategyArgs { member_id: None }))
            .await
            .unwrap();
        assert_eq!(own.version, None, "changing the draft publishes nothing");

        let Json(published) = server.publish_member_strategy().await.unwrap();
        assert_eq!(
            published.version.as_ref().map(|version| version.number),
            Some(1)
        );
        assert_eq!(
            published.strategy.goals,
            [Aim::Sales],
            "the draft, published"
        );

        server
            .set_member_strategy_item(Parameters(SetMemberItemArgs {
                item: MemberItem::Role("Payroll lead".into()),
                at: None,
            }))
            .await
            .unwrap();
        let Json(discarded) = server.discard_member_strategy_draft().await.unwrap();
        assert!(discarded.draft.is_none());
        assert!(
            server.publish_member_strategy().await.is_err(),
            "nothing left drafted to publish"
        );
        let Json(own) = server
            .get_member_strategy(Parameters(MemberStrategyArgs { member_id: None }))
            .await
            .unwrap();
        assert_eq!(
            own.strategy.role.as_deref(),
            Some("Head of Payroll Compliance"),
            "the published one, untouched"
        );

        // A second version published, the first, older now, is deleted; the current one is not.
        server
            .set_member_strategy_item(Parameters(SetMemberItemArgs {
                item: MemberItem::Role("Payroll lead".into()),
                at: None,
            }))
            .await
            .unwrap();
        let Json(second) = server.publish_member_strategy().await.unwrap();
        let id = |versioned: &Versioned<MemberStrategy>| VersionArgs {
            version_id: versioned.version.clone().expect("published").id,
        };
        assert!(
            server
                .delete_member_strategy_version(Parameters(id(&second)))
                .await
                .is_err(),
            "the current one"
        );
        server
            .delete_member_strategy_version(Parameters(id(&published)))
            .await
            .unwrap();
        let Json(history) = server
            .get_member_strategy_versions(Parameters(VersionsArgs {
                cursor: None,
                limit: None,
            }))
            .await
            .unwrap();
        let numbers: Vec<u32> = history
            .versions
            .iter()
            .filter_map(|versioned| versioned.version.as_ref())
            .map(|version| version.number)
            .collect();
        assert_eq!(
            numbers,
            [2],
            "the first gone, the second keeping its number"
        );
    }
}
