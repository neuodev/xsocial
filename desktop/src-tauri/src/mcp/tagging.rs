//! The MCP tools on the org's lead tags and company tags, and on what each lead and company is
//! tagged with: one tool per `AppState` action (state/tagging.rs), as the window's commands are
//! (commands/tagging.rs). Claude names tags, as with activities' (`set_activity_tags`), and the
//! names are read into ids here. A table of tools of its own, `tagging_router()`, which mcp.rs
//! joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Removed, Server, message};
use crate::models::companies::Company;
use crate::models::leads::Lead;
use crate::models::tagging::{Subject, SubjectTag};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetArgs {
    /// Whose tags: "lead" or "company".
    pub subject: Subject,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTagArgs {
    /// Whose tags: "lead" or "company".
    pub subject: Subject,
    /// Its name, up to 40 characters, unique in its set whatever its case: "Decision maker".
    pub name: String,
    /// What a lead or company must be to get it: "Signs off on what their team buys."
    pub description: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateTagArgs {
    /// Whose tags: "lead" or "company".
    pub subject: Subject,
    /// The tag's id, from list_subject_tags.
    pub id: String,
    /// Its name from now on.
    pub name: String,
    /// What it means from now on.
    pub description: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagArgs {
    /// Whose tags: "lead" or "company".
    pub subject: Subject,
    /// The tag's id, from list_subject_tags.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagLeadArgs {
    /// The lead's id, from list_leads or find_lead.
    pub lead_id: String,
    /// The names of every lead tag it has from now on (list_subject_tags); [] for none.
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagCompanyArgs {
    /// The company's id, from list_companies or find_company.
    pub company_id: String,
    /// The names of every company tag it has from now on (list_subject_tags); [] for none.
    pub tags: Vec<String>,
}

/// A set's tags.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SubjectTagList {
    pub tags: Vec<SubjectTag>,
}

#[tool_router(router = tagging_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "The org's lead tags (`subject` \"lead\") or company tags (\"company\"), apart from the activities' tags (list_tags): each a name and what a lead or company must be to get it (`description`), in the order added. Leads and companies carry theirs as `tagIds`."
    )]
    async fn list_subject_tags(
        &self,
        Parameters(args): Parameters<SetArgs>,
    ) -> Result<Json<SubjectTagList>, String> {
        let tags = self
            .state
            .subject_tags(args.subject)
            .await
            .map_err(message)?;
        Ok(Json(SubjectTagList { tags }))
    }

    #[tool(
        description = "Adds a lead tag (`subject` \"lead\") or company tag (\"company\"): a `name` (up to 40 characters, unique in its set) and a `description` of what a lead or company must be to get it. Only when the user asks. Returns the tag."
    )]
    async fn add_subject_tag(
        &self,
        Parameters(args): Parameters<NewTagArgs>,
    ) -> Result<Json<SubjectTag>, String> {
        let tag = self
            .state
            .add_subject_tag(args.subject, &args.name, &args.description)
            .await
            .map_err(message)?;
        Ok(Json(tag))
    }

    #[tool(
        description = "Renames and redescribes a lead tag or company tag, both given whole. Only when the user asks. Returns the tag."
    )]
    async fn update_subject_tag(
        &self,
        Parameters(args): Parameters<UpdateTagArgs>,
    ) -> Result<Json<SubjectTag>, String> {
        let tag = self
            .state
            .update_subject_tag(args.subject, &args.id, &args.name, &args.description)
            .await
            .map_err(message)?;
        Ok(Json(tag))
    }

    #[tool(
        description = "Removes a lead tag or company tag, taking it off every lead or company it was on. Only when the user asks to delete it."
    )]
    async fn remove_subject_tag(
        &self,
        Parameters(args): Parameters<TagArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self
            .state
            .remove_subject_tag(args.subject, &args.id)
            .await
            .map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "Sets a lead's tags to exactly the lead tags named (list_subject_tags with \"lead\"), replacing those it has (its `tagIds`); [] takes them all off. To add one, name it with those it has. Tag by each tag's description; when the user asks. Returns the lead."
    )]
    async fn set_lead_tags(
        &self,
        Parameters(args): Parameters<TagLeadArgs>,
    ) -> Result<Json<Lead>, String> {
        let ids = self
            .state
            .subject_tag_ids(Subject::Lead, &args.tags)
            .await
            .map_err(message)?;
        let lead = self
            .state
            .tag_lead(&args.lead_id, &ids)
            .await
            .map_err(message)?;
        Ok(Json(lead))
    }

    #[tool(
        description = "Sets a company's tags to exactly the company tags named (list_subject_tags with \"company\"), replacing those it has (its `tagIds`); [] takes them all off. Tag by each tag's description; when the user asks. Returns the company."
    )]
    async fn set_company_tags(
        &self,
        Parameters(args): Parameters<TagCompanyArgs>,
    ) -> Result<Json<Company>, String> {
        let ids = self
            .state
            .subject_tag_ids(Subject::Company, &args.tags)
            .await
            .map_err(message)?;
        let company = self
            .state
            .tag_company(&args.company_id, &ids)
            .await
            .map_err(message)?;
        Ok(Json(company))
    }
}
