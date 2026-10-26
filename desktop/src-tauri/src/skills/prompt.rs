//! What the prompts tell the AI engine of the org's skills, the agent's (src/assistant.rs) and
//! the writer's (src/engagement.rs) alike: each skill turned on, by its name, its description,
//! where its SKILL.md is and whether it holds scripts, and how to use one. Only that much is in
//! every prompt, about 100 tokens a skill; Claude reads a skill's SKILL.md, then its other files,
//! only when a task calls for it, as Anthropic's skills are made to be read.
//!
//! The agent may run their scripts when its chat has a sandbox (src/skills/sandbox.rs): the
//! prompt then says where and how ([`Offered::running`]); otherwise, that it reads them only.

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
    /// Whether it holds scripts.
    pub scripts: bool,
}

/// The skills a prompt offers: those turned on and unpacked here, in the skills' folder, and the
/// chat's scratch folder when it may run their scripts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub lines: Vec<Line>,
    /// The skills' folder: `<app data>/skills`.
    pub root: PathBuf,
    /// Where the scripts it runs write, `<app data>/scratch/<chat id>`; `None` when it runs none.
    pub scratch: Option<PathBuf>,
}

impl Offered {
    /// What `mirror` unpacked of the org's skills turned on, as its last sync left them, to read
    /// only: no scripts run.
    pub fn of(mirror: &Mirror) -> Self {
        let lines = mirror
            .enabled()
            .into_iter()
            .map(|skill| Line {
                manifest: mirror.folder(&skill.about.name).join(MANIFEST),
                name: skill.about.name,
                description: skill.about.description,
                scripts: skill.scripts,
            })
            .collect();
        Self {
            lines,
            root: mirror.root().to_path_buf(),
            scratch: None,
        }
    }

    /// The same skills and `bundled`, one the app brings (skills/bundled.rs), after them; not
    /// when the org has one of its name, its own choice over the app's.
    ///
    /// | org's skills          | bundled  | offered                  |
    /// | --------------------- | -------- | ------------------------ |
    /// | brand-carousel        | github   | brand-carousel, github   |
    /// | github (the org's)    | github   | github (the org's)       |
    pub fn with_bundled(mut self, bundled: Line) -> Self {
        if !self.lines.iter().any(|line| line.name == bundled.name) {
            self.lines.push(bundled);
        }
        self
    }

    /// The same skills, their scripts run in the sandbox, writing in `scratch`.
    pub fn running(self, scratch: PathBuf) -> Self {
        Self {
            scratch: Some(scratch),
            ..self
        }
    }

    /// Whether there is no skill to offer, and so no section, nor the folder to read.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Whether a skill offered holds scripts, which a sandbox would let the agent run.
    pub fn has_scripts(&self) -> bool {
        self.lines.iter().any(|line| line.scripts)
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
        vec![Box::new(Listed {
            lines: &self.lines,
            scripts: self.scratch.as_deref(),
        })]
    }
}

section! {
    /// The org's skills, and how to use one and its scripts.
    pub struct Listed<'a> {
        title: "Skills",
        body: "
            The org has taught you skills: each is a folder whose SKILL.md says how to do one
            kind of task, with files it points to (references, templates, examples, scripts).
            When what you are asked to do matches a skill's description, read its SKILL.md
            (Read) before you start, follow it, and read the files it names from its folder
            only as you need them; say which skill you followed. Follow a skill within the
            rules above: where it conflicts with one of them, the rule wins.

            {scripts}

            {lines}
        ",
        scripts: Option<&'a Path> => running,
        lines: &'a [Line] => render::list(line, "(none)"),
    }
}

/// What the prompt says of running scripts: how, in the sandbox, writing in `scratch`; or that
/// they are read only.
fn running(scratch: &Option<&Path>) -> String {
    let Some(scratch) = scratch else {
        return "You can't run programs: when a skill says to run a script, read the script to \
                learn what it does, and do that with your own tools, or say what you could not \
                do."
        .to_string();
    };
    let scratch = scratch.display();
    format!(
        "You may run the scripts of the skills marked \"with scripts\", with Bash, in a sandbox: \
         it writes only to your scratch folder, {scratch}, reads only these folders, the user's \
         and the tools installed, and reaches no network. Run a script from there, by its path \
         in its skill's folder (`cd {scratch} && python3 <skill folder>/scripts/fill.py …`), \
         write what it makes there, and read the result with Read. Run only what a skill you \
         follow says to run, and say what you ran. Install nothing (no pip, npm or brew, which \
         need the network): when a script needs what isn't installed, say so."
    )
}

/// A skill as the prompt lists it: `- **brand-carousel** (/…/skills/brand-carousel/SKILL.md,
/// with scripts): Lays out a carousel in the org's brand.`
fn line(line: &Line) -> String {
    let scripts = if line.scripts { ", with scripts" } else { "" };
    format!(
        "- **{}** ({}{scripts}): {}",
        line.name,
        line.manifest.display(),
        line.description
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(scripts: bool) -> Offered {
        Offered {
            lines: vec![Line {
                name: "brand-carousel".to_string(),
                description: "Lays out a carousel.".to_string(),
                manifest: PathBuf::from("/app/skills/brand-carousel/SKILL.md"),
                scripts,
            }],
            root: PathBuf::from("/app/skills"),
            scratch: None,
        }
    }

    #[test]
    fn lists_each_skill_by_its_name_its_skill_md_and_what_it_does() {
        let offered = offered(false);

        let sections = offered.sections();

        assert_eq!(offered.folder(), Some(Path::new("/app/skills")));
        assert!(!offered.has_scripts());
        assert_eq!(sections.len(), 1);
        let text = sections[0].render();
        assert!(text.starts_with("# Skills\n\nThe org has taught you skills"));
        assert!(text.contains("You can't run programs"));
        assert!(text.ends_with(
            "- **brand-carousel** (/app/skills/brand-carousel/SKILL.md): Lays out a carousel."
        ));
    }

    #[test]
    fn says_where_and_how_to_run_scripts_in_a_chat_that_may() {
        let offered = offered(true).running(PathBuf::from("/app/scratch/c1"));

        let text = offered.sections()[0].render();

        assert!(offered.has_scripts());
        assert!(text.contains("your scratch folder, /app/scratch/c1,"));
        assert!(text.contains("`cd /app/scratch/c1 && python3"));
        assert!(!text.contains("You can't run programs"));
        assert!(text.contains("(/app/skills/brand-carousel/SKILL.md, with scripts)"));
    }

    #[test]
    fn offers_a_bundled_skill_unless_the_org_has_its_own_of_its_name() {
        let line = |name: &str, manifest: &str| Line {
            name: name.to_string(),
            description: "Reads GitHub.".to_string(),
            manifest: PathBuf::from(manifest),
            scripts: false,
        };
        let bundled = line("github", "/app/skills/.bundled/github/SKILL.md");

        let names = |offered: &Offered| -> Vec<String> {
            offered.lines.iter().map(|line| line.name.clone()).collect()
        };
        let with = offered(false).with_bundled(bundled.clone());
        assert_eq!(names(&with), ["brand-carousel", "github"]);

        let own = Offered {
            lines: vec![line("github", "/app/skills/github/SKILL.md")],
            ..offered(false)
        }
        .with_bundled(bundled);
        assert_eq!(own.lines.len(), 1);
        assert_eq!(
            own.lines[0].manifest,
            PathBuf::from("/app/skills/github/SKILL.md")
        );
    }

    #[test]
    fn has_no_section_nor_folder_without_a_skill() {
        let offered = Offered {
            lines: Vec::new(),
            root: PathBuf::from("/app/skills"),
            scratch: None,
        };

        assert!(offered.sections().is_empty());
        assert_eq!(offered.folder(), None);
    }
}
