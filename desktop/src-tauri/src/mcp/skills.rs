//! The MCP tools on the org's skills: one tool per `AppState` action (state/skills.rs), as the
//! window's commands are (commands/skills.rs), so Claude can use the org's skills from
//! anywhere (Claude Desktop reads one through use_skill and read_skill_file, having no folder of
//! them), and add or change one when the user asks. A table of tools of its own,
//! `skills_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::skills::{About, Skill, Skills};

use super::{Removed, Server, message};
use crate::skills::manifest::Manifest;
use crate::state::skills::Opened;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkillArgs {
    /// The skill's name, from list_skills: "brand-carousel".
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkillFileArgs {
    /// The skill's name, from list_skills.
    pub name: String,
    /// The file's path inside the skill, as use_skill lists it: "references/colours.md".
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateSkillArgs {
    /// Its name: lower-case letters, digits and single hyphens, at most 64, "brand-carousel".
    pub name: String,
    /// What it does and when to use it, at most 1,024 characters, which decides when it is
    /// used: "Lays out a LinkedIn carousel in the org's brand. Use when asked for a carousel,
    /// slides or a document post."
    pub description: String,
    /// Its instructions, in Markdown: the steps, the rules, examples of what good looks like.
    pub instructions: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateSkillArgs {
    /// The skill's name, from list_skills.
    pub name: String,
    /// Its whole new SKILL.md: the frontmatter (`---`, `name:`, `description:`, `---`), then
    /// its instructions. Start from its current one (use_skill's `text`).
    pub text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportSkillArgs {
    /// The address of a skill's folder in a public GitHub repository, as the browser shows it:
    /// "https://github.com/anthropics/skills/tree/main/skills/pptx".
    pub address: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnableSkillArgs {
    /// The skill's name, from list_skills.
    pub name: String,
    /// true to use it, false to keep it unused.
    pub enabled: bool,
}

/// A file of a skill, as text: `{ "text": "# Colours\n…" }`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SkillText {
    pub text: String,
}

#[tool_router(router = skills_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "The org's skills, by name, on and off: each teaches you one kind of task, in a SKILL.md with the files it points to. Each has its `name`, its `description` (what it does and when to use it), `enabled` (whether you use it), `compatibility` (what it needs to run) and where it came from (`source`: upload, github or written; `sourceUrl`). Read one with use_skill."
    )]
    async fn list_skills(&self) -> Result<Json<Skills>, String> {
        let skills = self.state.skills().await.map_err(message)?;
        Ok(Json(Skills { skills }))
    }

    #[tool(
        description = "Opens one of the org's skills by its name, to follow it: its SKILL.md whole (`text`: its frontmatter, then its instructions), its other files by path (`files`, read one with read_skill_file), and `folder`, where this computer unpacked it, when it is on. Use it when a task matches the skill's description, before you start, and follow it."
    )]
    async fn use_skill(
        &self,
        Parameters(args): Parameters<SkillArgs>,
    ) -> Result<Json<Opened>, String> {
        let opened = self.state.skill(&args.name).await.map_err(message)?;
        Ok(Json(opened))
    }

    #[tool(
        description = "Reads one file of one of the org's skills, as text, by its path inside the skill (as use_skill lists them): a reference, a template, an example, a script to learn what it does. Up to 256 KB; only text."
    )]
    async fn read_skill_file(
        &self,
        Parameters(args): Parameters<SkillFileArgs>,
    ) -> Result<Json<SkillText>, String> {
        let text = self
            .state
            .read_skill_file(&args.name, &args.path)
            .await
            .map_err(message)?;
        Ok(Json(SkillText { text }))
    }

    #[tool(
        description = "Teaches you a new skill, for the whole org, when the user asks: its `name`, its `description` (what it does and when to use it, which decides when it is used: say both), and its `instructions` in Markdown. Its SKILL.md is written for it. A skill of that name already is saved anew, its other files dropped: change one with update_skill instead. Returns the skill, turned on."
    )]
    async fn create_skill(
        &self,
        Parameters(args): Parameters<CreateSkillArgs>,
    ) -> Result<Json<Skill>, String> {
        let manifest = Manifest {
            about: About {
                name: args.name.trim().to_string(),
                description: args.description.trim().to_string(),
                license: None,
                compatibility: None,
            },
            body: args.instructions,
        };
        let created = self.state.create_skill(&manifest).await.map_err(message)?;
        Ok(Json(created))
    }

    #[tool(
        description = "Rewrites one of the org's skills' SKILL.md, when the user asks: `text` is the whole new file, its frontmatter (`---`, `name:`, `description:`, `---`) then its instructions; start from its current one (use_skill) and change only what was asked. Its other files stay; a new name renames it. Only whoever added a skill, or an admin, can. Returns the skill."
    )]
    async fn update_skill(
        &self,
        Parameters(args): Parameters<UpdateSkillArgs>,
    ) -> Result<Json<Skill>, String> {
        let updated = self
            .state
            .edit_skill(&args.name, &args.text)
            .await
            .map_err(message)?;
        Ok(Json(updated))
    }

    #[tool(
        description = "Adds a skill from a folder of a public GitHub repository, by its address (\"https://github.com/anthropics/skills/tree/main/skills/pptx\"), when the user asks: its SKILL.md and every file in the folder. A skill of that name already is saved anew from it: fetch one again to update it. Returns the skill, turned on."
    )]
    async fn import_skill(
        &self,
        Parameters(args): Parameters<ImportSkillArgs>,
    ) -> Result<Json<Skill>, String> {
        let imported = self
            .state
            .import_skill(&args.address)
            .await
            .map_err(message)?;
        Ok(Json(imported))
    }

    #[tool(
        description = "Turns one of the org's skills on (you, and the proposals' writer, use it) or off (kept, unused), for the whole org, when the user asks. Only whoever added it, or an admin, can. Returns the skill."
    )]
    async fn set_skill_enabled(
        &self,
        Parameters(args): Parameters<EnableSkillArgs>,
    ) -> Result<Json<Skill>, String> {
        let changed = self
            .state
            .enable_skill(&args.name, args.enabled)
            .await
            .map_err(message)?;
        Ok(Json(changed))
    }

    #[tool(
        description = "Removes one of the org's skills, its files with it, for the whole org. Only when the user asks; only whoever added it, or an admin, can. To stop using one without losing it, turn it off (set_skill_enabled) instead."
    )]
    async fn remove_skill(
        &self,
        Parameters(args): Parameters<SkillArgs>,
    ) -> Result<Json<Removed>, String> {
        self.state.remove_skill(&args.name).await.map_err(message)?;
        Ok(Json(Removed { removed: true }))
    }
}
