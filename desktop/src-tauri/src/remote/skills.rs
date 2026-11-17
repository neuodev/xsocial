//! The org's skills on the API (api/src/skills.rs): what the org teaches its agent to do, each a
//! folder kept as one zip, by version. Any member adds one and reads every one; only whoever
//! added it, or an admin, saves a new version, turns it on or off, or removes it (the API's 403
//! otherwise). The answers are packages/core's (`skills`); this desktop unpacks the archives
//! (src/skills/mirror.rs) for Claude Code to read.

use serde_json::json;
use xsocial_core::skills::{About, Skill, Skills, Source};

use crate::cloud::{FileUpload, Refused, segment};
use crate::remote::{Remote, query};
use crate::state::Error;

/// A version of a skill to save: what its SKILL.md says, where it came from, and its folder
/// zipped (src/skills/archive.rs).
pub struct Saving<'a> {
    pub about: &'a About,
    pub source: Source,
    /// The GitHub address it was fetched from, for a `github` source.
    pub source_url: Option<&'a str>,
    /// Whether its folder holds scripts (`Folder::has_scripts`): the API takes one that does from
    /// an admin only.
    pub scripts: bool,
    pub archive: Vec<u8>,
}

impl Remote {
    /// All the org's skills, by name, on or off.
    pub async fn skills(&self) -> Result<Vec<Skill>, Error> {
        let listed: Skills = self.get("/skills").await?;
        Ok(listed.skills)
    }

    /// Adds a skill to the org, on, at its first version; the skill. Refused (409) for a name
    /// the org has already.
    pub async fn add_skill(&self, saving: Saving<'_>) -> Result<Skill, Error> {
        self.send_skill("/skills", saving).await
    }

    /// Saves a new version of the org's skill `id`, in place of the one it had; the skill.
    pub async fn save_skill(&self, id: &str, saving: Saving<'_>) -> Result<Skill, Error> {
        self.send_skill(&format!("/skills/{}/versions", segment(id)), saving)
            .await
    }

    /// Turns the org's skill `id` on or off; `None` when it has none.
    pub async fn enable_skill(&self, id: &str, enabled: bool) -> Result<Option<Skill>, Error> {
        let body = json!({ "enabled": enabled });
        self.put_or_missing(&format!("/skills/{}", segment(id)), body)
            .await
    }

    /// The archive of the org's skill `id` at `version`, a zip; `None` when the skill is gone,
    /// or that version is no longer its latest (it was saved again since it was listed).
    pub async fn skill_archive(&self, id: &str, version: &str) -> Result<Option<Vec<u8>>, Error> {
        let path = self.path(&format!(
            "/skills/{}/versions/{}",
            segment(id),
            segment(version)
        ));
        let fetched = self.account.cloud().file(&path, &self.token, None).await;
        match fetched {
            Err(Refused::NotFound(_)) => Ok(None),
            fetched => self.account.checked(fetched).map(|file| Some(file.bytes)),
        }
    }

    /// Forgets the org's skill `id` and its archive; false when it had none.
    pub async fn remove_skill(&self, id: &str) -> Result<bool, Error> {
        self.removed(&format!("/skills/{}", segment(id))).await
    }

    // Posts a version of a skill to `path`: what its SKILL.md says in the query, its archive as
    // the body.
    async fn send_skill(&self, path: &str, saving: Saving<'_>) -> Result<Skill, Error> {
        let about = saving.about;
        let path = self.path(&query(
            path,
            &[
                ("name", Some(about.name.clone())),
                ("description", Some(about.description.clone())),
                ("license", about.license.clone()),
                ("compatibility", about.compatibility.clone()),
                ("source", Some(saving.source.as_str().to_string())),
                ("sourceUrl", saving.source_url.map(str::to_string)),
                ("scripts", Some(saving.scripts.to_string())),
            ],
        ));
        let archive = FileUpload {
            method: reqwest::Method::POST,
            path: &path,
            mime: "application/zip",
            bytes: saving.archive,
            on_sent: None,
        };
        let sent = self.account.cloud().upload(&self.token, archive).await;
        self.account.checked(sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::Role;
    use crate::remote::tests::Test;

    fn about(name: &str, description: &str) -> About {
        About {
            name: name.to_string(),
            description: description.to_string(),
            license: None,
            compatibility: Some("Requires Python 3".to_string()),
        }
    }

    fn saving<'a>(about: &'a About, archive: &[u8]) -> Saving<'a> {
        Saving {
            about,
            source: Source::Upload,
            source_url: None,
            scripts: false,
            archive: archive.to_vec(),
        }
    }

    // A member adds a skill, its description in Arabic; the admin reads its archive, saves a new
    // version from GitHub, after which the old one is gone, turns it off and removes it.
    #[tokio::test]
    async fn adds_reads_saves_and_removes_the_orgs_skills() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_omar = omar.remote().unwrap();
        let as_jane = jane.remote().unwrap();

        let first = about("carousel", "يصمم شرائح لينكدإن");
        let added = as_omar
            .add_skill(saving(&first, b"first zip"))
            .await
            .unwrap();
        assert_eq!(added.about, first);
        assert!(added.enabled);
        assert_eq!(
            as_jane.skills().await.unwrap(),
            std::slice::from_ref(&added)
        );
        assert_eq!(
            as_jane
                .skill_archive(&added.id, &added.version)
                .await
                .unwrap(),
            Some(b"first zip".to_vec())
        );

        let second = about("carousel", "Lays out a carousel.");
        let github = Saving {
            source: Source::Github,
            source_url: Some("https://github.com/acme/skills/tree/main/carousel"),
            ..saving(&second, b"second zip")
        };
        let saved = as_jane.save_skill(&added.id, github).await.unwrap();
        assert_eq!(saved.about.description, "Lays out a carousel.");
        assert_eq!(saved.source, Source::Github);
        assert_eq!(
            as_jane
                .skill_archive(&added.id, &added.version)
                .await
                .unwrap(),
            None,
            "the old version is gone"
        );

        let off = as_jane.enable_skill(&added.id, false).await.unwrap();
        assert_eq!(off.map(|skill| skill.enabled), Some(false));
        assert!(
            as_omar.add_skill(saving(&second, b"again")).await.is_err(),
            "the name is taken"
        );
        assert!(as_jane.remove_skill(&added.id).await.unwrap());
        assert!(!as_jane.remove_skill(&added.id).await.unwrap());
        assert_eq!(as_jane.enable_skill(&added.id, true).await.unwrap(), None);
        assert!(as_jane.skills().await.unwrap().is_empty());
    }
}
