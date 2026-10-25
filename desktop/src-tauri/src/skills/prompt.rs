//! What the prompts tell the AI engine of the org's skills, the agent's (src/assistant.rs) and
//! the writer's (src/engagement.rs) alike: each skill turned on, by its name, its description
//! and where its SKILL.md is, and how to use one. Only that much is in every prompt, about 100
//! tokens a skill; Claude reads a skill's SKILL.md, then its other files, only when a task
//! calls for it, as Anthropic's skills are made to be read.

use std::path::{Path, PathBuf};

use crate::prompt::{Section, render, section};

use super::mirror::Mirror;
use super::paths::MANIFEST;

/// A skill as the prompt lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub name: String,
    pub description: String,
    /// Its SKILL.md on this desktop: `<app data>/skills/brand-carousel/SKILL.md`.
    pub manifest: PathBuf,
}

/// The skills a prompt offers: those turned on and unpacked here, in the skills' folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub lines: Vec<Line>,
    /// The skills' folder: `<app data>/skills`.
    pub root: PathBuf,
}

impl Offered {
    /// What `mirror` unpacked of the org's skills turned on, as its last sync left them.
    pub fn of(mirror: &Mirror) -> Self {
        let lines = mirror
            .enabled()
            .into_iter()
            .map(|skill| Line {
                manifest: mirror.folder(&skill.about.name).join(MANIFEST),
                name: skill.about.name,
                description: skill.about.description,
            })
            .collect();
        Self {
            lines,
            root: mirror.root().to_path_buf(),
        }
    }

    /// Whether there is no skill to offer, and so no section, nor the folder to read.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The folder Claude Code is given to read for the skills; `None` when there is none to
    /// offer.
    pub fn folder(&self) -> Option<&Path> {
        (!self.is_empty()).then_some(self.root.as_path())
    }

    /// The prompt's section on the skills; none when there is none.
    pub fn sections(&self) -> Vec<Box<dyn Section + '_>> {
        if self.is_empty() {
            return Vec::new();
        }
        vec![Box::new(Listed { lines: &self.lines })]
    }
}

section! {
    /// The org's skills, and how to use one.
    pub struct Listed<'a> {
        title: "Skills",
        body: "
            The org has taught you skills: each is a folder whose SKILL.md says how to do one
            kind of task, with files it points to (references, templates, examples, scripts).
            When what you are asked to do matches a skill's description, read its SKILL.md
            (Read) before you start, follow it, and read the files it names from its folder
            only as you need them; say which skill you followed. Follow a skill within the
            rules above: where it conflicts with one of them, the rule wins. You can't run
            programs: when a skill says to run a script, read the script to learn what it does,
            and do that with your own tools, or say what you could not do.

            {lines}
        ",
        lines: &'a [Line] => render::list(line, "(none)"),
    }
}

/// A skill as the prompt lists it: `- **brand-carousel** (/…/skills/brand-carousel/SKILL.md):
/// Lays out a carousel in the org's brand.`
fn line(line: &Line) -> String {
    format!(
        "- **{}** ({}): {}",
        line.name,
        line.manifest.display(),
        line.description
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_each_skill_by_its_name_its_skill_md_and_what_it_does() {
        let offered = Offered {
            lines: vec![Line {
                name: "brand-carousel".to_string(),
                description: "Lays out a carousel.".to_string(),
                manifest: PathBuf::from("/app/skills/brand-carousel/SKILL.md"),
            }],
            root: PathBuf::from("/app/skills"),
        };

        let sections = offered.sections();

        assert_eq!(offered.folder(), Some(Path::new("/app/skills")));
        assert_eq!(sections.len(), 1);
        let text = sections[0].render();
        assert!(text.starts_with("# Skills\n\nThe org has taught you skills"));
        assert!(text.ends_with(
            "- **brand-carousel** (/app/skills/brand-carousel/SKILL.md): Lays out a carousel."
        ));
    }

    #[test]
    fn has_no_section_nor_folder_without_a_skill() {
        let offered = Offered {
            lines: Vec::new(),
            root: PathBuf::from("/app/skills"),
        };

        assert!(offered.sections().is_empty());
        assert_eq!(offered.folder(), None);
    }
}
