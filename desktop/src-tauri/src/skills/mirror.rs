//! The org's skills on this desktop: each one turned on, unpacked at the version the API keeps,
//! into a folder of its own, which Claude Code is given to read (src/agent.rs, `--add-dir`):
//!
//! ```text
//! <app data>/skills/
//!     brand-carousel/SKILL.md     a skill, at the version `.versions.json` names
//!     brand-carousel/scripts/layout.py
//!     .versions.json              {"brand-carousel": "<version>"}
//!     .partial/                   where a skill unpacks before it takes its place
//! ```
//!
//! [`Mirror::sync`] brings it in step with the API before Claude runs (a chat, a proposal): what
//! is new or saved again is downloaded and unpacked, what was turned off or removed is deleted.
//! Each skill unpacks beside the others first, then takes its folder's place, so Claude never
//! reads one half written. Which skills to download ([`stale`]) and delete ([`gone`]) is pure.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use futures_util::future::try_join_all;
use xsocial_core::skills::Skill;

use super::archive::unzip;
use super::folder::Folder;
use super::paths::path_problem;
use crate::remote::Remote;
use crate::state::Error;

/// The skills' folder's name in the app's data folder: `<app data>/skills`.
pub const FOLDER: &str = "skills";

/// The file naming the version each skill's folder holds, and the folder skills unpack in
/// first; their names start with a dot, which no skill's does (core's `name_problem`).
const VERSIONS: &str = ".versions.json";
const PARTIAL: &str = ".partial";

/// How many skills' archives a sync downloads at once: 4 changed skills cost one round trip's
/// wait, not four, while a few archives at most are held in memory.
const ARCHIVES_AT_ONCE: usize = 4;

/// The org's skills, unpacked on this desktop.
pub struct Mirror {
    root: PathBuf,
    /// Where each chat's scripts write (src/skills/sandbox.rs): `<app data>/scratch`, a folder
    /// per chat in it.
    scratch: PathBuf,
    /// The org's skills, on and off, as the API last listed them ([`Mirror::sync`]).
    listed: Mutex<Vec<Skill>>,
    /// Held while syncing, so two runs of Claude starting at once (a chat, a proposal) unpack
    /// each skill once, not over each other.
    syncing: tokio::sync::Mutex<()>,
}

impl Mirror {
    /// The skills' folder at `root`, made if missing, their scripts writing under `scratch`.
    pub fn open(root: PathBuf, scratch: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            scratch,
            listed: Mutex::new(Vec::new()),
            syncing: tokio::sync::Mutex::new(()),
        })
    }

    /// The scratch folder of the chat `chat_id`, made if missing, where the scripts it runs
    /// write: `<app data>/scratch/<chat id>`. Kept for the chat's next messages, which may read
    /// what the last ones wrote.
    pub fn scratch(&self, chat_id: &str) -> io::Result<PathBuf> {
        // A chat's id is a UUID; anything else (a path) is refused rather than joined.
        if path_problem(chat_id).is_some() || chat_id.contains('/') {
            return Err(io::Error::other(format!("{chat_id} is no chat's id")));
        }
        let folder = self.scratch.join(chat_id);
        fs::create_dir_all(&folder)?;
        Ok(folder)
    }

    /// The skills' folder, which Claude Code may read.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder skill `name` unpacks into: `<app data>/skills/brand-carousel`.
    pub fn folder(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// The skills turned on and unpacked here, by name, as the last sync left them: what the
    /// prompts list.
    pub fn enabled(&self) -> Vec<Skill> {
        self.listed()
            .into_iter()
            .filter(|skill| skill.enabled && self.folder(&skill.about.name).is_dir())
            .collect()
    }

    /// The bytes of the file at `path` inside skill `name`, as unpacked here; `None` when it is
    /// not unpacked (off, or not synced yet), has no such file, or `path` leaves its folder.
    pub fn file(&self, name: &str, path: &str) -> Option<Vec<u8>> {
        if path_problem(path).is_some() || path_problem(name).is_some() {
            return None;
        }
        let file = path
            .split('/')
            .fold(self.folder(name), |file, part| file.join(part));
        fs::read(file).ok()
    }

    /// Brings the folder in step with the org's skills on the API: each one turned on whose
    /// version isn't unpacked here is downloaded and unpacked, each folder no longer one of them
    /// deleted, and the list kept for the prompts. A skill whose archive can't be unpacked is
    /// left out (its folder deleted) rather than failing every chat and proposal; one saved
    /// again since it was listed is unpacked at the next sync.
    pub async fn sync(&self, remote: &Remote) -> Result<(), Error> {
        let _syncing = self.syncing.lock().await;
        let skills = remote.skills().await?;
        let mut versions = self.versions();

        // The archives of the skills not unpacked here at their version, downloaded
        // ARCHIVES_AT_ONCE at a time, then unpacked one by one.
        let stale = stale(&skills, &versions, |name| self.folder(name).is_dir());
        for group in stale.chunks(ARCHIVES_AT_ONCE) {
            let archives = try_join_all(
                group
                    .iter()
                    .map(|skill| remote.skill_archive(&skill.id, &skill.version)),
            )
            .await?;
            for (skill, archive) in group.iter().zip(archives) {
                let Some(archive) = archive else {
                    continue;
                };
                let name = &skill.about.name;
                match unzip(&archive) {
                    Ok(folder) => {
                        self.install(name, &folder)
                            .map_err(|error| disk(name, error))?;
                        versions.insert(name.clone(), skill.version.clone());
                    }
                    Err(_) => {
                        self.uninstall(name).map_err(|error| disk(name, error))?;
                        versions.remove(name);
                    }
                }
            }
        }
        for name in gone(&self.unpacked()?, &skills) {
            self.uninstall(&name).map_err(|error| disk(&name, error))?;
            versions.remove(&name);
        }

        self.keep_versions(&versions)?;
        *self.listed.lock().unwrap_or_else(PoisonError::into_inner) = skills;
        Ok(())
    }

    /// The org's skills as the last sync listed them.
    fn listed(&self) -> Vec<Skill> {
        self.listed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    // Unpacks `folder` into `.partial/<name>`, then puts it in the place of skill `name`'s
    // folder, each file executable (on macOS and Linux) as it was in its archive.
    fn install(&self, name: &str, folder: &Folder) -> io::Result<()> {
        let partial = self.root.join(PARTIAL).join(name);
        if partial.exists() {
            fs::remove_dir_all(&partial)?;
        }
        for file in &folder.files {
            // "scripts/layout.py" → .partial/<name>/scripts/layout.py; the path was checked
            // when the folder was read (`Folder::from_files`).
            let path = file
                .path
                .split('/')
                .fold(partial.clone(), |path, part| path.join(part));
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, &file.bytes)?;
            #[cfg(unix)]
            if file.executable {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
            }
        }
        self.uninstall(name)?;
        fs::rename(&partial, self.folder(name))
    }

    // Deletes skill `name`'s folder, if there is one.
    fn uninstall(&self, name: &str) -> io::Result<()> {
        let folder = self.folder(name);
        if folder.exists() {
            fs::remove_dir_all(folder)?;
        }
        Ok(())
    }

    /// The names of the skills unpacked here: the folders in it, but those starting with a dot.
    fn unpacked(&self) -> Result<Vec<String>, Error> {
        let entries = fs::read_dir(&self.root).map_err(|error| disk("the skills", error))?;
        Ok(entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.'))
            .collect())
    }

    /// The version each skill's folder holds, as `.versions.json` keeps them; none when it is
    /// missing or can't be read, so every skill unpacks again.
    fn versions(&self) -> HashMap<String, String> {
        fs::read(self.root.join(VERSIONS))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn keep_versions(&self, versions: &HashMap<String, String>) -> Result<(), Error> {
        let json = serde_json::to_vec_pretty(versions)
            .map_err(|error| Error(format!("the skills' versions: {error}")))?;
        fs::write(self.root.join(VERSIONS), json).map_err(|error| disk("the skills", error))
    }
}

/// Why skill `name`'s folder can't be written, in words for the user.
fn disk(name: &str, error: io::Error) -> Error {
    Error(format!(
        "{name} can't be unpacked on this computer: {error}"
    ))
}

/// The skills to download and unpack: each one turned on whose folder isn't here, or holds
/// another version than its latest.
///
/// | skill      | on  | `versions` | folder here | stale |
/// | ---------- | --- | ---------- | ----------- | ----- |
/// | pdf @ v2   | yes | pdf: v2    | yes         | no    |
/// | pdf @ v2   | yes | pdf: v1    | yes         | yes   |
/// | pdf @ v2   | yes | pdf: v2    | no          | yes   |
/// | pdf @ v2   | no  | none       | no          | no    |
pub fn stale<'a>(
    skills: &'a [Skill],
    versions: &HashMap<String, String>,
    here: impl Fn(&str) -> bool,
) -> Vec<&'a Skill> {
    skills
        .iter()
        .filter(|skill| skill.enabled)
        .filter(|skill| {
            let name = &skill.about.name;
            versions.get(name) != Some(&skill.version) || !here(name)
        })
        .collect()
}

/// The skills unpacked here to delete: each no longer among the org's skills turned on (turned
/// off, removed, or renamed, its folder under its old name).
pub fn gone(unpacked: &[String], skills: &[Skill]) -> Vec<String> {
    unpacked
        .iter()
        .filter(|name| {
            !skills
                .iter()
                .any(|skill| skill.enabled && &skill.about.name == *name)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::folder::File;
    use xsocial_core::skills::{About, Source};

    fn skill(name: &str, version: &str, enabled: bool) -> Skill {
        Skill {
            id: format!("id-{name}"),
            about: About {
                name: name.to_string(),
                description: "Does it.".to_string(),
                license: None,
                compatibility: None,
            },
            source: Source::Upload,
            source_url: None,
            enabled,
            scripts: false,
            version: version.to_string(),
            bytes: 10,
            created_by: "u".to_string(),
            updated_by: "u".to_string(),
            created_at: 1,
            updated_at: 1,
        }
    }

    fn names(skills: &[&Skill]) -> Vec<String> {
        skills
            .iter()
            .map(|skill| skill.about.name.clone())
            .collect()
    }

    #[test]
    fn downloads_each_skill_on_not_unpacked_at_its_version() {
        let skills = [
            skill("same", "v2", true),
            skill("saved-again", "v2", true),
            skill("new", "v1", true),
            skill("deleted-here", "v1", true),
            skill("off", "v1", false),
        ];
        let versions = HashMap::from([
            ("same".to_string(), "v2".to_string()),
            ("saved-again".to_string(), "v1".to_string()),
            ("deleted-here".to_string(), "v1".to_string()),
        ]);

        let stale = stale(&skills, &versions, |name| name != "deleted-here");

        assert_eq!(names(&stale), ["saved-again", "new", "deleted-here"]);
    }

    #[test]
    fn deletes_each_skill_no_longer_on() {
        let skills = [skill("kept", "v1", true), skill("off", "v1", false)];
        let unpacked = ["kept", "off", "removed"].map(str::to_string);

        assert_eq!(gone(&unpacked, &skills), ["off", "removed"]);
    }

    #[test]
    fn unpacks_a_skill_in_place_of_its_older_version() {
        let app = std::env::temp_dir().join(format!("xsocial-skills-{}", crate::db::new_id()));
        let root = app.join("skills");
        let mirror = Mirror::open(root.clone(), app.join("scratch")).unwrap();
        let skill_md = "---\nname: pdf\ndescription: Reads.\n---\n";
        let older = Folder::from_files(vec![
            File::text("SKILL.md", skill_md),
            File::text("old.md", "gone with its version"),
        ])
        .unwrap();
        let newer = Folder::from_files(vec![
            File::text("SKILL.md", skill_md),
            File {
                path: "scripts/run.sh".to_string(),
                bytes: b"#!/bin/sh\necho hi\n".to_vec(),
                executable: true,
            },
        ])
        .unwrap();

        mirror.install("pdf", &older).unwrap();
        mirror.install("pdf", &newer).unwrap();

        assert_eq!(
            mirror.file("pdf", "SKILL.md"),
            Some(skill_md.as_bytes().to_vec())
        );
        assert_eq!(mirror.file("pdf", "old.md"), None);
        assert_eq!(
            mirror.file("pdf", "../pdf/SKILL.md"),
            None,
            "never outside its folder"
        );
        assert_eq!(mirror.unpacked().unwrap(), ["pdf"], "nor .partial");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(root.join("pdf/scripts/run.sh"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        mirror.uninstall("pdf").unwrap();
        assert!(mirror.unpacked().unwrap().is_empty());
        let scratch = mirror.scratch("c1").unwrap();
        assert_eq!(scratch, app.join("scratch").join("c1"));
        assert!(scratch.is_dir());
        assert!(
            mirror.scratch("../c1").is_err(),
            "never outside the scratch folders"
        );
        fs::remove_dir_all(app).unwrap();
    }
}
