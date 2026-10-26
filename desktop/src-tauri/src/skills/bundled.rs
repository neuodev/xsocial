//! The skills the app brings itself, beside the org's: each a SKILL.md written in this repository
//! (`desktop/src-tauri/skills/<name>/SKILL.md`) and compiled in, so every copy of the app has it
//! without the org adding it. One for now:
//!
//! | skill    | offered when                      | teaches                                     |
//! | -------- | --------------------------------- | ------------------------------------------- |
//! | `github` | the org lists GitHub repositories | reading them with `query_github`'s GraphQL  |
//!
//! Each is written where the agent reads the org's skills, in a folder the mirror never touches
//! (its name starts with a dot, which no skill's does: mirror.rs, `unpacked`):
//!
//! ```text
//! <app data>/skills/.bundled/github/SKILL.md
//! ```
//!
//! An org skill of the same name is the org's choice over the app's: the bundled one is then
//! not offered.

use std::fs;
use std::io;
use std::path::Path;

use super::manifest::Manifest;
use super::prompt::Line;

/// The folder bundled skills are written in, inside the skills' folder.
const FOLDER: &str = ".bundled";

/// A skill the app brings: its name, and its SKILL.md as compiled in.
pub struct Bundled {
    pub name: &'static str,
    pub text: &'static str,
}

/// The `github` skill: how to read the org's repositories (src/github.rs offers it).
pub const GITHUB: Bundled = Bundled {
    name: "github",
    text: include_str!("../../skills/github/SKILL.md"),
};

impl Bundled {
    /// Writes its SKILL.md under the skills' folder `root`, when it isn't there as it is now
    /// (an older app's, or none), and answers it as the prompt lists it.
    pub fn install(&self, root: &Path) -> io::Result<Line> {
        let manifest = Manifest::read(self.text)
            .map_err(|problem| io::Error::other(format!("the {} skill: {problem}", self.name)))?;
        let folder = root.join(FOLDER).join(self.name);
        let path = folder.join("SKILL.md");
        if fs::read_to_string(&path).ok().as_deref() != Some(self.text) {
            fs::create_dir_all(&folder)?;
            fs::write(&path, self.text)?;
        }
        Ok(Line {
            name: manifest.about.name,
            description: manifest.about.description,
            manifest: path,
            scripts: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brings_a_github_skill_named_as_its_skill_md_says() {
        let manifest = Manifest::read(GITHUB.text).unwrap();

        assert_eq!(manifest.about.name, GITHUB.name);
        assert!(manifest.about.description.contains("query_github"));
    }

    #[test]
    fn writes_it_where_the_mirror_never_deletes_and_lists_it() {
        let root = std::env::temp_dir().join(format!("xsocial-bundled-{}", std::process::id()));

        let line = GITHUB.install(&root).unwrap();
        let again = GITHUB.install(&root).unwrap();

        assert_eq!(line.name, "github");
        assert_eq!(line.manifest, root.join(".bundled/github/SKILL.md"));
        assert_eq!(fs::read_to_string(&line.manifest).unwrap(), GITHUB.text);
        assert_eq!(again, line, "written once, listed the same");
        assert!(!line.scripts);
        fs::remove_dir_all(root).unwrap();
    }
}
