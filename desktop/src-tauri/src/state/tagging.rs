//! The actions on the org's lead tags and company tags, and on what each lead and company is
//! tagged with: each lives once, here, on `AppState`; the window's commands
//! (commands/tagging.rs) and the MCP tools (mcp/tagging.rs) are thin wrappers over them.
//!
//! Any change here forgets the leads read for searching (`changed_leads`), as each lead carries
//! its own tags and its companies' (`Lead::company_tag_ids`), which the Leads screen filters by;
//! a change to a company's tags, or to a company tag, also tells the window the companies did.

use super::{AppState, Error, Topic};
use crate::models::companies::Company;
use crate::models::leads::Lead;
use crate::models::tagging::{Subject, SubjectTag, check, resolve};

impl AppState {
    /// The org's tags of `subject`, in the order they were added.
    pub async fn subject_tags(&self, subject: Subject) -> Result<Vec<SubjectTag>, Error> {
        self.account.remote()?.subject_tags(subject).await
    }

    /// Adds a tag of `subject`: a name (up to 40 characters, unique in the set whatever its
    /// case) and what a lead or company must be to get it. Refused, with why, for either badly
    /// given, or a name taken.
    pub async fn add_subject_tag(
        &self,
        subject: Subject,
        name: &str,
        description: &str,
    ) -> Result<SubjectTag, Error> {
        checked(subject, name, description)?;
        let added = self
            .account
            .remote()?
            .add_subject_tag(subject, name, description)
            .await?
            .map_err(Error)?;
        self.changed_tags(subject);
        Ok(added)
    }

    /// Renames and redescribes the tag `id` of `subject`. Refused, with why, for either badly
    /// given, a name taken, or no such tag.
    pub async fn update_subject_tag(
        &self,
        subject: Subject,
        id: &str,
        name: &str,
        description: &str,
    ) -> Result<SubjectTag, Error> {
        checked(subject, name, description)?;
        let changed = self
            .account
            .remote()?
            .update_subject_tag(subject, id, name, description)
            .await?
            .ok_or_else(|| Error(format!("no such {} tag", subject.as_str())))?;
        self.changed_tags(subject);
        Ok(changed)
    }

    /// Removes the tag `id` of `subject`, taking it off every lead or company it was on; whether
    /// there was one.
    pub async fn remove_subject_tag(&self, subject: Subject, id: &str) -> Result<bool, Error> {
        let removed = self
            .account
            .remote()?
            .remove_subject_tag(subject, id)
            .await?;
        if removed {
            self.changed_tags(subject);
        }
        Ok(removed)
    }

    /// Sets the lead `id`'s tags to exactly `tag_ids`, the org's lead tags; [] takes them all
    /// off. Answers the lead.
    pub async fn tag_lead(&self, id: &str, tag_ids: &[String]) -> Result<Lead, Error> {
        let tagged = self
            .account
            .remote()?
            .tag_lead(id, tag_ids)
            .await?
            .ok_or_else(|| Error("no such lead".to_string()))?;
        self.changed_leads();
        Ok(tagged)
    }

    /// Sets the company `id`'s tags to exactly `tag_ids`, the org's company tags; [] takes them
    /// all off. Answers the company.
    pub async fn tag_company(&self, id: &str, tag_ids: &[String]) -> Result<Company, Error> {
        let tagged = self
            .account
            .remote()?
            .tag_company(id, tag_ids)
            .await?
            .ok_or_else(|| Error("no such company".to_string()))?;
        // Its leads carry its tags (`Lead::company_tag_ids`): read again for searching.
        self.changed_leads();
        (self.notify)(&[Topic::Companies]);
        Ok(tagged)
    }

    /// The ids of the org's tags of `subject` named `names` (whatever their case), for the agent,
    /// which names tags; or why not, naming the set's tags.
    pub async fn subject_tag_ids(
        &self,
        subject: Subject,
        names: &[String],
    ) -> Result<Vec<String>, Error> {
        let tags = self.subject_tags(subject).await?;
        resolve(subject, &tags, names).map_err(Error)
    }

    /// Tells the window a set changed: the tags, and what shows them (the companies, for a
    /// company tag). Either set changes the leads read for searching, which carry their own tags
    /// and their companies', so they are read again.
    fn changed_tags(&self, subject: Subject) {
        self.changed_leads();
        match subject {
            Subject::Lead => (self.notify)(&[Topic::Tags]),
            Subject::Company => (self.notify)(&[Topic::Tags, Topic::Companies]),
        }
    }
}

/// Why a tag's name and description won't do, before asking the API (packages/core,
/// tagging::check): "a tag needs a name".
fn checked(subject: Subject, name: &str, description: &str) -> Result<(), Error> {
    match check(subject, name, description) {
        Some(problem) => Err(Error(problem)),
        None => Ok(()),
    }
}
