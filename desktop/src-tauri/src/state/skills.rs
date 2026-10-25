//! The actions on the org's skills (src/skills/): what the org teaches its agent to do, each a
//! folder with a SKILL.md. Each lives once, here, on `AppState`; the window's commands
//! (commands/skills.rs) and the MCP tools (mcp/skills.rs) are thin wrappers over them. A skill
//! is named by its name, unique in the org ("brand-carousel"), as Claude knows it.
//!
//! A skill arrives as a file (a zip, a `.skill`, a SKILL.md: picked, or dropped as its bytes),
//! from a GitHub folder's address, or written in the app; each becomes a folder
//! (`skills::folder::Folder`), zipped and saved on the API: a new skill, or a new version of the
//! org's skill of that name. Reading one opens its archive at its latest version, or the copy
//! this desktop unpacked for Claude (`skills::mirror`).

use std::path::Path;

use schemars::JsonSchema;
use serde::Serialize;
use xsocial_core::skills::{MAX_ARCHIVE_BYTES, Skill, Source};

use super::{AppState, Error, Topic};
use crate::remote::Remote;
use crate::remote::skills::Saving;
use crate::skills::archive::{self, unzip};
use crate::skills::folder::Folder;
use crate::skills::github;
use crate::skills::manifest::Manifest;
use crate::skills::paths::path_problem;

/// The largest file of a skill read as text at once: 256 KB, a long reference. Claude reads a
/// longer one from the skill's folder, page by page.
const MAX_READ: usize = 256 * 1024;

/// A skill opened: what it is, its SKILL.md, and its other files, by path, for Claude to read
/// one at a time (`read_skill_file`).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub skill: Skill,
    /// Its SKILL.md, whole: its frontmatter, then its instructions.
    pub text: String,
    pub files: Vec<SkillFile>,
    /// Where this desktop unpacked it, for Claude Code to read and run its files from;
    /// `None` while it is off, or not unpacked yet.
    pub folder: Option<String>,
}

/// One of a skill's files, without its bytes.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkillFile {
    /// Its path inside the skill: "scripts/layout.py".
    pub path: String,
    pub bytes: u64,
    /// Whether it may run as a program (a script).
    pub executable: bool,
}

impl AppState {
    /// All the org's skills, by name, on and off.
    pub async fn skills(&self) -> Result<Vec<Skill>, Error> {
        self.account.remote()?.skills().await
    }

    /// The org's skill `name`, opened at its latest version.
    pub async fn skill(&self, name: &str) -> Result<Opened, Error> {
        let remote = self.account.remote()?;
        let skill = named(&remote, name).await?;
        let folder = folder_of(&remote, &skill).await?;
        let unpacked = self.skills.folder(name);
        Ok(Opened {
            text: folder.manifest_text(),
            files: folder
                .files
                .iter()
                .map(|file| SkillFile {
                    path: file.path.clone(),
                    bytes: file.bytes.len() as u64,
                    executable: file.executable,
                })
                .collect(),
            folder: (skill.enabled && unpacked.is_dir()).then(|| unpacked.display().to_string()),
            skill,
        })
    }

    /// The text of the file at `path` inside the org's skill `name`, from this desktop's copy
    /// when it has one, else from its archive. Refused for a path that leaves the skill, a file
    /// it doesn't hold, one that is not text, or one over 256 KB.
    pub async fn read_skill_file(&self, name: &str, path: &str) -> Result<String, Error> {
        if let Some(problem) = path_problem(path) {
            return Err(Error(problem));
        }
        let bytes = match self.skills.file(name, path) {
            Some(bytes) => bytes,
            None => {
                let remote = self.account.remote()?;
                let skill = named(&remote, name).await?;
                folder_of(&remote, &skill)
                    .await?
                    .files
                    .into_iter()
                    .find(|file| file.path == path)
                    .map(|file| file.bytes)
                    .ok_or_else(|| Error(format!("{name} holds no {path}")))?
            }
        };
        if bytes.len() > MAX_READ {
            return Err(Error(format!(
                "{path} is over 256 KB: read it from the skill's folder, a part at a time"
            )));
        }
        String::from_utf8(bytes).map_err(|_| Error(format!("{path} is not text")))
    }

    /// Adds the skill in the file at `path` (picked): a zip, a `.skill` or a SKILL.md; a new
    /// version of the org's skill of its name, if it has one.
    pub async fn add_skill_file(&self, path: &Path) -> Result<Skill, Error> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .ok_or_else(|| Error(format!("{} isn't a file", path.display())))?;
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|error| Error(format!("{name} can't be read: {error}")))?;
        self.add_skill_bytes(&name, bytes).await
    }

    /// Adds the skill in a file the window sends as bytes (dropped), named `name`, as
    /// [`AppState::add_skill_file`] does.
    pub async fn add_skill_bytes(&self, name: &str, bytes: Vec<u8>) -> Result<Skill, Error> {
        let folder = archive::upload(name, bytes).map_err(|problem| refused(name, &problem))?;
        self.save_skill(folder, Source::Upload, None).await
    }

    /// Fetches the skill in the folder of a public GitHub repository at `address` and adds it,
    /// or saves it as a new version of the org's skill of its name (fetched again).
    pub async fn import_skill(&self, address: &str) -> Result<Skill, Error> {
        let (folder, source) = github::fetch(address)
            .await
            .map_err(|problem| refused(address, &problem))?;
        self.save_skill(folder, Source::Github, Some(&source)).await
    }

    /// Adds a skill of one file, its SKILL.md written as `text` (in the app, or by Claude); a new
    /// version of the org's skill of its name, if it has one, its other files dropped.
    pub async fn write_skill(&self, text: &str) -> Result<Skill, Error> {
        let folder =
            Folder::lone(text.as_bytes().to_vec()).map_err(|problem| refused("it", &problem))?;
        self.save_skill(folder, Source::Written, None).await
    }

    /// Adds a skill made of what it says of itself and its instructions, its SKILL.md written
    /// for it (src/skills/manifest.rs), as [`AppState::write_skill`] does.
    pub async fn create_skill(&self, manifest: &Manifest) -> Result<Skill, Error> {
        self.write_skill(&manifest.write()).await
    }

    /// Rewrites the SKILL.md of the org's skill `name` as `text`, its other files as they are: a
    /// new version, renamed if `text` names it otherwise. Where it came from stays.
    pub async fn edit_skill(&self, name: &str, text: &str) -> Result<Skill, Error> {
        let remote = self.account.remote()?;
        let skill = named(&remote, name).await?;
        let folder = folder_of(&remote, &skill)
            .await?
            .rewritten(text)
            .map_err(|problem| refused(name, &problem))?;
        let saved = save(
            &remote,
            &folder,
            Some(&skill),
            skill.source,
            skill.source_url.as_deref(),
        )
        .await?;
        (self.notify)(&[Topic::Skills]);
        Ok(saved)
    }

    /// Turns the org's skill `name` on or off: off, the agent and the writer no longer use it,
    /// and it stays, to turn on again.
    pub async fn enable_skill(&self, name: &str, enabled: bool) -> Result<Skill, Error> {
        let remote = self.account.remote()?;
        let skill = named(&remote, name).await?;
        let changed = remote
            .enable_skill(&skill.id, enabled)
            .await?
            .ok_or_else(|| no_such_skill(name))?;
        (self.notify)(&[Topic::Skills]);
        Ok(changed)
    }

    /// Forgets the org's skill `name`, its files with it.
    pub async fn remove_skill(&self, name: &str) -> Result<(), Error> {
        let remote = self.account.remote()?;
        let skill = named(&remote, name).await?;
        if !remote.remove_skill(&skill.id).await? {
            return Err(no_such_skill(name));
        }
        (self.notify)(&[Topic::Skills]);
        Ok(())
    }

    // Saves `folder` from `source`: a new version of the org's skill of its name, if it has
    // one, else a new skill.
    async fn save_skill(
        &self,
        folder: Folder,
        source: Source,
        source_url: Option<&str>,
    ) -> Result<Skill, Error> {
        let remote = self.account.remote()?;
        let namesake = remote
            .skills()
            .await?
            .into_iter()
            .find(|skill| skill.about.name == folder.about().name);
        let saved = save(&remote, &folder, namesake.as_ref(), source, source_url).await?;
        (self.notify)(&[Topic::Skills]);
        Ok(saved)
    }
}

/// Saves `folder` zipped: as a new version of `replacing`, or as a new skill. Refused past the
/// 20 MB the API keeps, zipped.
async fn save(
    remote: &Remote,
    folder: &Folder,
    replacing: Option<&Skill>,
    source: Source,
    source_url: Option<&str>,
) -> Result<Skill, Error> {
    let archive = archive::zip(folder).map_err(Error)?;
    if archive.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err(Error(format!(
            "{} is over 20 MB zipped: a skill holds at most that",
            folder.about().name
        )));
    }
    let saving = Saving {
        about: folder.about(),
        source,
        source_url,
        scripts: folder.has_scripts(),
        archive,
    };
    match replacing {
        Some(skill) => remote.save_skill(&skill.id, saving).await,
        None => remote.add_skill(saving).await,
    }
}

/// The org's skill `name`; refused when it has none.
async fn named(remote: &Remote, name: &str) -> Result<Skill, Error> {
    remote
        .skills()
        .await?
        .into_iter()
        .find(|skill| skill.about.name == name)
        .ok_or_else(|| no_such_skill(name))
}

/// The folder of `skill` at its latest version, from its archive.
async fn folder_of(remote: &Remote, skill: &Skill) -> Result<Folder, Error> {
    let name = &skill.about.name;
    let archive = remote
        .skill_archive(&skill.id, &skill.version)
        .await?
        .ok_or_else(|| Error(format!("{name} changed meanwhile: try again")))?;
    unzip(&archive).map_err(|problem| refused(name, &problem))
}

/// Why what came as `what` makes no skill: "pptx.zip makes no skill: it holds no SKILL.md".
fn refused(what: &str, problem: &str) -> Error {
    Error(format!("{what} makes no skill: {problem}"))
}

fn no_such_skill(name: &str) -> Error {
    Error(format!("The org has no skill called {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::folder::File;
    use crate::skills::prompt::Offered;
    use crate::state::tests::cloud_app;
    use xsocial_core::skills::About;

    const SKILL: &str = "---\nname: pdf\ndescription: Reads PDFs.\n---\n# PDF\n\nSee forms.md.\n";

    /// A zip of the folder `pdf/` holding a SKILL.md and a reference, as a user's would be.
    fn zipped() -> Vec<u8> {
        let folder = Folder::from_files(vec![
            File::text("SKILL.md", SKILL),
            File::text("forms.md", "# Forms"),
        ])
        .unwrap();
        archive::zip(&folder).unwrap()
    }

    // A skill dropped as a zip is opened with its files, unpacked for Claude once synced, its
    // reference read from there; its SKILL.md rewritten renames it, keeping the reference; off,
    // it is no longer offered; dropped again under its name, it is a new version; removed, it
    // is gone.
    #[tokio::test]
    async fn adds_opens_edits_and_removes_a_skill() {
        let (app, _) = cloud_app().await;
        let remote = app.account.remote().unwrap();

        let added = app.add_skill_bytes("pdf.zip", zipped()).await.unwrap();
        assert_eq!(added.about.name, "pdf");
        assert_eq!(added.source, Source::Upload);
        let opened = app.skill("pdf").await.unwrap();
        assert_eq!(opened.text, SKILL);
        let paths: Vec<&str> = opened.files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["SKILL.md", "forms.md"]);
        assert_eq!(opened.folder, None, "not unpacked yet");

        app.skills.sync(&remote).await.unwrap();
        let offered = Offered::of(&app.skills);
        assert_eq!(offered.lines.len(), 1);
        assert!(offered.lines[0].manifest.ends_with("pdf/SKILL.md"));
        assert_eq!(
            app.read_skill_file("pdf", "forms.md").await.unwrap(),
            "# Forms"
        );
        assert!(app.read_skill_file("pdf", "../pdf/SKILL.md").await.is_err());
        assert!(app.skill("pdf").await.unwrap().folder.is_some());

        let edited = "---\nname: pdf-forms\ndescription: Fills PDF forms.\n---\n# Forms\n";
        let renamed = app.edit_skill("pdf", edited).await.unwrap();
        assert_eq!(renamed.id, added.id);
        assert_eq!(renamed.about.name, "pdf-forms");
        assert_eq!(
            app.read_skill_file("pdf-forms", "forms.md").await.unwrap(),
            "# Forms"
        );
        app.skills.sync(&remote).await.unwrap();
        assert!(!app.skills.folder("pdf").exists(), "its old folder is gone");

        app.enable_skill("pdf-forms", false).await.unwrap();
        app.skills.sync(&remote).await.unwrap();
        assert!(Offered::of(&app.skills).is_empty());

        let again = app
            .write_skill("---\nname: pdf-forms\ndescription: Fills forms.\n---\n")
            .await
            .unwrap();
        assert_eq!(again.id, added.id, "a new version of the skill of its name");
        assert_eq!(again.source, Source::Written);
        assert!(!again.enabled, "it stays off");

        app.remove_skill("pdf-forms").await.unwrap();
        assert!(app.skills().await.unwrap().is_empty());
        assert!(app.skill("pdf-forms").await.is_err());
    }

    // A skill whose folder holds a script is saved as one with scripts, by the admin; a member's
    // is refused, and theirs without scripts is not.
    #[tokio::test]
    async fn lets_only_an_admin_add_a_skill_with_scripts() {
        let test = crate::remote::tests::Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", crate::cloud::Role::Member).await;
        let (as_jane, _) = crate::state::tests::app_of(jane);
        let (as_omar, _) = crate::state::tests::app_of(omar);
        let scripted = Folder::from_files(vec![
            File::text("SKILL.md", SKILL),
            File::text("scripts/fill.py", "print(1)"),
        ])
        .unwrap();
        let zip = archive::zip(&scripted).unwrap();

        let refused = as_omar.add_skill_bytes("pdf.zip", zip.clone()).await;
        assert!(refused.unwrap_err().0.contains("admin"));
        let plain = as_omar
            .add_skill_bytes("notes.zip", zipped())
            .await
            .unwrap();
        assert!(!plain.scripts);

        let added = as_jane.add_skill_bytes("pdf.zip", zip).await.unwrap();
        assert!(added.scripts);
        let opened = as_omar.skill("pdf").await.unwrap();
        assert!(
            opened
                .files
                .iter()
                .any(|file| file.path == "scripts/fill.py")
        );
    }

    #[tokio::test]
    async fn writes_a_skill_from_what_it_says_and_refuses_what_makes_none() {
        let (app, _) = cloud_app().await;

        let manifest = Manifest {
            about: About {
                name: "carousel".to_string(),
                description: "Lays out a carousel.".to_string(),
                license: None,
                compatibility: None,
            },
            body: "1. Pick the pillar.".to_string(),
        };
        let created = app.create_skill(&manifest).await.unwrap();
        assert_eq!(created.about, manifest.about);
        assert_eq!(app.skill("carousel").await.unwrap().text, manifest.write());

        let problem = |error: Error| error.0;
        assert!(
            problem(
                app.add_skill_bytes("notes.pdf", b"%PDF".to_vec())
                    .await
                    .unwrap_err()
            )
            .starts_with("notes.pdf makes no skill")
        );
        assert!(
            problem(app.write_skill("# no frontmatter").await.unwrap_err())
                .contains("must start with its frontmatter")
        );
        assert_eq!(
            problem(app.enable_skill("missing", true).await.unwrap_err()),
            "The org has no skill called missing"
        );
    }
}
