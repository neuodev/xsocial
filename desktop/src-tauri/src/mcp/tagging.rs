//! The MCP tools on the org's lead tags and company tags, and on what each lead and company is
//! tagged with: one tool per `AppState` action (state/tagging.rs), as the window's commands are
//! (commands/tagging.rs). Claude names tags, as with activities' (`set_activity_tags`), and the
//! names are read into ids by the state. Leads and companies are retagged many at once, as a
//! change (`tag_leads`: `add`, `remove` or `set`), so tagging 300 leads is one call. A table of
//! tools of its own, `tagging_router()`, which mcp.rs joins to the app's.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Removed, Server, message};
use crate::models::tagging::{Retagged, Subject, SubjectTag, retagging};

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
pub struct TagLeadsArgs {
    /// The leads' ids, from list_leads or find_lead: 1 to 500.
    pub lead_ids: Vec<String>,
    /// The names of every lead tag each has from now on, in place of its own; [] takes them all
    /// off. Never with `add` or `remove`.
    pub set: Option<Vec<String>>,
    /// The names of the lead tags to put on each; those it has are kept.
    #[serde(default)]
    pub add: Vec<String>,
    /// The names of the lead tags to take off each; those it has besides are kept.
    #[serde(default)]
    pub remove: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagCompaniesArgs {
    /// The companies' ids, from list_companies or find_company: 1 to 500.
    pub company_ids: Vec<String>,
    /// The names of every company tag each has from now on, in place of its own; [] takes them
    /// all off. Never with `add` or `remove`.
    pub set: Option<Vec<String>>,
    /// The names of the company tags to put on each; those it has are kept.
    #[serde(default)]
    pub add: Vec<String>,
    /// The names of the company tags to take off each; those it has besides are kept.
    #[serde(default)]
    pub remove: Vec<String>,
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
        description = "Changes the lead tags (list_subject_tags with \"lead\", by name) of up to 500 leads at once, in one call: `add` puts tags on each and `remove` takes them off, each lead's other tags kept; or `set` gives each exactly the tags named, in place of its own ([] takes them all off), never with `add` or `remove`. Tag every lead a tag fits in one call, never one lead at a time; for one lead, name it alone. Tag by each tag's description; when the user asks. Returns how many leads were retagged (`tagged`) and the ids that are none of the org's leads (`missing`)."
    )]
    async fn tag_leads(
        &self,
        Parameters(args): Parameters<TagLeadsArgs>,
    ) -> Result<Json<Retagged>, String> {
        let change = retagging(args.set, args.add, args.remove)?;
        let retagged = self
            .state
            .retag(Subject::Lead, &args.lead_ids, &change)
            .await
            .map_err(message)?;
        Ok(Json(retagged))
    }

    #[tool(
        description = "Changes the company tags (list_subject_tags with \"company\", by name) of up to 500 companies at once, in one call: `add` puts tags on each and `remove` takes them off, each company's other tags kept; or `set` gives each exactly the tags named, in place of its own ([] takes them all off), never with `add` or `remove`. Tag every company a tag fits in one call, never one at a time. Tag by each tag's description; when the user asks. Returns how many companies were retagged (`tagged`) and the ids that are none of the org's companies (`missing`)."
    )]
    async fn tag_companies(
        &self,
        Parameters(args): Parameters<TagCompaniesArgs>,
    ) -> Result<Json<Retagged>, String> {
        let change = retagging(args.set, args.add, args.remove)?;
        let retagged = self
            .state
            .retag(Subject::Company, &args.company_ids, &change)
            .await
            .map_err(message)?;
        Ok(Json(retagged))
    }
}
