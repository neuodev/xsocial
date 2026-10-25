//! A skill's SKILL.md: what it says of itself (its name, description, license and compatibility
//! note, packages/core's `About`), checked as the API checks it, and its instructions, the
//! Markdown after the frontmatter. Read from a skill's folder ([`Manifest::read`]), and written
//! for a skill made in the app ([`Manifest::write`]).
//!
//! The spec's other fields (`metadata`, `allowed-tools`) and those of Claude Code's own skills
//! (`model`, `context`, …) stay in the file, unread: Claude reads the whole SKILL.md when it
//! uses the skill.

use xsocial_core::skills::{About, about_problem};

use super::frontmatter::{Frontmatter, Value};

/// A SKILL.md, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub about: About,
    /// Its instructions: the Markdown after the frontmatter, "# Brand carousel\n\n1. …".
    pub body: String,
}

impl Manifest {
    /// Reads a SKILL.md's text, each field trimmed. Why it can't, in words for the user: its
    /// frontmatter can't be read (src/skills/frontmatter.rs), a field is not text, or the API
    /// would refuse what it says (core's `about_problem`).
    ///
    /// ```text
    /// ---
    /// name: pdf
    /// description: " Reads PDFs. "
    /// metadata:
    ///   author: acme
    /// ---
    /// # PDF
    /// ```
    ///
    /// reads as `pdf`, "Reads PDFs.", no license, no compatibility note, and the body "# PDF".
    pub fn read(text: &str) -> Result<Self, String> {
        let frontmatter = Frontmatter::read(text)?;
        let about = About {
            name: field(&frontmatter, "name")?.unwrap_or_default(),
            description: field(&frontmatter, "description")?.unwrap_or_default(),
            license: field(&frontmatter, "license")?,
            compatibility: field(&frontmatter, "compatibility")?,
        };
        if let Some(problem) = about_problem(&about) {
            return Err(format!("SKILL.md: {problem}"));
        }
        Ok(Self {
            about,
            body: frontmatter.body,
        })
    }

    /// The SKILL.md of a skill made in the app: its frontmatter, each text quoted so any
    /// character reads back as it was, then its body.
    ///
    /// ```text
    /// ---
    /// name: pdf
    /// description: "Reads \"PDFs\"."
    /// ---
    ///
    /// # PDF
    /// ```
    pub fn write(&self) -> String {
        let about = &self.about;
        let optional = [
            ("license", about.license.as_deref()),
            ("compatibility", about.compatibility.as_deref()),
        ];
        let notes = optional
            .into_iter()
            .filter_map(|(key, value)| Some(format!("{key}: {}\n", quote(value?))))
            .collect::<String>();
        let head = format!(
            "---\nname: {}\ndescription: {}\n{notes}---\n",
            about.name,
            quote(&about.description)
        );
        let body = self.body.trim();
        if body.is_empty() {
            return head;
        }
        format!("{head}\n{body}\n")
    }
}

/// A field's text, trimmed, `None` when it is not given or blank; refused when it is a list or
/// nested, as no field of a skill is.
fn field(frontmatter: &Frontmatter, key: &str) -> Result<Option<String>, String> {
    match frontmatter.get(key) {
        None => Ok(None),
        Some(Value::Text(text)) => {
            let text = text.trim();
            Ok((!text.is_empty()).then(|| text.to_string()))
        }
        Some(Value::List(_) | Value::Nested) => Err(format!("SKILL.md's `{key}` must be text")),
    }
}

/// Text in YAML's double quotes, escaped: `\` and `"` and line breaks and tabs, so a
/// description reads back as written. `Says "hi"` → `"Says \"hi\""`.
fn quote(text: &str) -> String {
    let escaped: String = text
        .chars()
        .map(|c| match c {
            '\\' => "\\\\".to_string(),
            '"' => "\\\"".to_string(),
            '\n' => "\\n".to_string(),
            '\t' => "\\t".to_string(),
            c => c.to_string(),
        })
        .collect();
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(name: &str, description: &str) -> About {
        About {
            name: name.to_string(),
            description: description.to_string(),
            license: None,
            compatibility: None,
        }
    }

    #[test]
    fn reads_what_a_skill_says_of_itself_trimmed() {
        let manifest = Manifest::read(
            "---\nname: pdf\ndescription: \" Reads PDFs. \"\nlicense: Apache-2.0\n\
             metadata:\n  author: acme\nallowed-tools: Read Grep\n---\n# PDF\n",
        )
        .unwrap();

        assert_eq!(
            manifest.about,
            About {
                license: Some("Apache-2.0".to_string()),
                ..about("pdf", "Reads PDFs.")
            }
        );
        assert_eq!(manifest.body, "# PDF\n");
    }

    #[test]
    fn refuses_what_the_api_would_refuse() {
        let problem = |text: &str| Manifest::read(text).unwrap_err();

        assert_eq!(
            problem("---\ndescription: Reads.\n---\n"),
            "SKILL.md: give the skill a name"
        );
        assert_eq!(
            problem("---\nname: pdf\n---\n"),
            "SKILL.md: describe what the skill does and when to use it"
        );
        assert!(problem("---\nname: PDF\ndescription: Reads.\n---\n").contains("lower-case"));
        assert_eq!(
            problem("---\nname: [pdf]\ndescription: Reads.\n---\n"),
            "SKILL.md's `name` must be text"
        );
    }

    #[test]
    fn writes_a_skill_md_that_reads_back_as_it_was() {
        let manifest = Manifest {
            about: About {
                compatibility: Some("Needs \\ and\ttabs".to_string()),
                ..about("pdf", "Reads \"PDFs\".\nUse # for forms: always.")
            },
            body: "\n# PDF\n\n1. Read it.\n\n".to_string(),
        };

        let written = manifest.write();

        assert!(written.starts_with("---\nname: pdf\ndescription: \"Reads \\\"PDFs\\\"."));
        assert!(written.ends_with("---\n\n# PDF\n\n1. Read it.\n"));
        let read = Manifest::read(&written).unwrap();
        assert_eq!(read.about, manifest.about);
        assert_eq!(read.body, "# PDF\n\n1. Read it.\n");
    }

    #[test]
    fn writes_no_body_when_it_has_none() {
        let manifest = Manifest {
            about: about("pdf", "Reads."),
            body: "  ".to_string(),
        };

        assert_eq!(
            manifest.write(),
            "---\nname: pdf\ndescription: \"Reads.\"\n---\n"
        );
    }
}
