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
use crate::models::tagging::{Retagged, Retagging, Subject, SubjectTag, check, resolve};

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

    /// Changes the tags of many of the org's leads or companies at once (up to 500), the tags
    /// named as the agent names them, whatever their case (models/tagging.rs, `Retagging`): set
    /// whole, or some added and some taken off, each one's others kept. Refused, naming the
    /// set's tags, for a name that is none of them. Answers how many were retagged and the ids
    /// that were none of the org's.
    ///
    ///   leads [l1, l2], Edit { add: ["champion"], remove: [] } → both Champions, others kept
    pub async fn retag(
        &self,
        subject: Subject,
        ids: &[String],
        named: &Retagging,
    ) -> Result<Retagged, Error> {
        let tags = self.subject_tags(subject).await?;
        let by_id = |names: &[String]| resolve(subject, &tags, names).map_err(Error);
        let change = match named {
            Retagging::Set(names) => Retagging::Set(by_id(names)?),
            Retagging::Edit { add, remove } => Retagging::Edit {
                add: by_id(add)?,
                remove: by_id(remove)?,
            },
        };
        let retagged = self.account.remote()?.retag(subject, ids, &change).await?;
        // The leads read for searching carry their own tags and their companies'.
        self.changed_leads();
        if subject == Subject::Company {
            (self.notify)(&[Topic::Companies]);
        }
        Ok(retagged)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::Query;
    use crate::state::companies::NewCompany;
    use crate::state::tests::cloud_app;

    // Two leads made Champions by name in one call, one of them a Buyer no more, a missing id
    // named back; then a company retagged, its lead found under its tag at once, the leads read
    // for searching being read again.
    #[tokio::test]
    async fn retags_many_leads_and_companies_by_tag_name() {
        let (app, _) = cloud_app().await;
        let added = app
            .add_leads("linkedin.com/in/jane-doe linkedin.com/in/omar-kamal")
            .await
            .unwrap();
        let ids: Vec<String> = added.leads.iter().map(|lead| lead.id.clone()).collect();
        let champion = app
            .add_subject_tag(Subject::Lead, "Champion", "Pushes for us inside.")
            .await
            .unwrap();
        let buyer = app
            .add_subject_tag(Subject::Lead, "Buyer", "Signs off on what they buy.")
            .await
            .unwrap();
        let jane = ids.first().unwrap().clone();
        app.tag_lead(&jane, std::slice::from_ref(&buyer.id))
            .await
            .unwrap();

        let mut named = ids.clone();
        named.push("gone".to_string());
        let change = Retagging::Edit {
            add: vec!["champion".to_string()],
            remove: vec!["BUYER".to_string()],
        };
        let retagged = app.retag(Subject::Lead, &named, &change).await.unwrap();

        assert_eq!(
            retagged,
            Retagged {
                tagged: 2,
                missing: vec!["gone".to_string()],
            }
        );
        for lead in app.leads().await.unwrap() {
            assert_eq!(
                lead.tag_ids,
                std::slice::from_ref(&champion.id),
                "{}",
                lead.id
            );
        }
        let unknown = Retagging::Set(vec!["Nobody".to_string()]);
        let refused = app.retag(Subject::Lead, &ids, &unknown).await.unwrap_err();
        assert!(refused.0.contains("Champion"), "{}", refused.0);

        let hiring = app
            .add_subject_tag(Subject::Company, "Hiring", "Has open roles.")
            .await
            .unwrap();
        let neuodev = NewCompany {
            page: "linkedin.com/company/neuodev".to_string(),
            name: None,
            logo_url: None,
        };
        let company = app.follow_company(&neuodev).await.unwrap().company.id;
        app.link_leads(&company, std::slice::from_ref(&jane))
            .await
            .unwrap();
        let hiring_leads = Query {
            company_tags: vec![hiring.id.clone()],
            ..Query::default()
        };
        assert_eq!(app.list_leads(&hiring_leads).await.unwrap().total, 0);
        let set = Retagging::Set(vec!["Hiring".to_string()]);
        app.retag(Subject::Company, std::slice::from_ref(&company), &set)
            .await
            .unwrap();
        let page = app.list_leads(&hiring_leads).await.unwrap();
        assert_eq!(
            page.leads
                .iter()
                .map(|lead| lead.id.as_str())
                .collect::<Vec<_>>(),
            [jane.as_str()]
        );
    }
}
