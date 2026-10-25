//! Skills: what the org teaches its agent to do, in the format of Anthropic's Agent Skills
//! (agentskills.io/specification). A skill is a folder: a `SKILL.md` whose frontmatter gives its
//! name and description, its instructions below that, and any files they point to (scripts,
//! references, templates).
//!
//! ```text
//! brand-carousel/
//!     SKILL.md               ---\nname: brand-carousel\ndescription: Lays out …\n---\n# Steps …
//!     references/colours.md
//!     scripts/layout.py
//! ```
//!
//! The API keeps the org's skills, each folder as one zip archive in R2 (api/src/skills.rs), and
//! what its `SKILL.md` says of it in D1; each member's desktop unpacks them for Claude to read
//! and run (desktop/src-tauri/src/skills.rs). The shapes the API answers ([`Skill`]) and the
//! limits of what a skill says of itself ([`about_problem`]), checked by the API on every save
//! and by the desktop when it reads a `SKILL.md`, so neither keeps one the other would refuse.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::text_enum;

/// The longest name, in characters, as the spec allows: "pdf-processing".
pub const MAX_NAME: usize = 64;

/// The longest description, in characters, as the spec allows: what the skill does and when to
/// use it, which every prompt lists.
pub const MAX_DESCRIPTION: usize = 1024;

/// The longest compatibility note, in characters, as the spec allows: "Requires Python 3.14+".
pub const MAX_COMPATIBILITY: usize = 500;

/// The longest license, in characters: the spec only asks it be short, a license's name or a
/// bundled file's ("Proprietary. LICENSE.txt has complete terms").
pub const MAX_LICENSE: usize = 200;

/// The largest archive a skill is kept as: 20 MB zipped, ten times Anthropic's largest skills
/// (their Office ones, schemas and all, are under 2 MB), and little enough that a Worker reads
/// it in one request.
pub const MAX_ARCHIVE_BYTES: u64 = 20 * 1024 * 1024;

/// The most skills an org keeps: every prompt lists each one's name and description (about 100
/// tokens), so 100 skills cost about 10,000 tokens of every chat and proposal.
pub const MAX_SKILLS: usize = 100;

/// Where a skill came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A zip, a `.skill` or a lone `SKILL.md` the user picked or dropped.
    Upload,
    /// A folder of a GitHub repository, fetched by the desktop from its address.
    Github,
    /// Written in the app, by the user or the agent.
    Written,
}

text_enum!(Source {
    Upload => "upload",
    Github => "github",
    Written => "written",
});

/// What a skill says of itself in its `SKILL.md`'s frontmatter, as kept: each part trimmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct About {
    /// Lower-case letters, digits and single hyphens: "brand-carousel". Unique in the org.
    pub name: String,
    /// What it does and when to use it, which Claude reads to decide whether to use it: "Lays
    /// out a LinkedIn carousel in the org's brand. Use when asked for a carousel or slides."
    pub description: String,
    /// The license it is under, when it says.
    pub license: Option<String>,
    /// What it needs to run, when it says: "Requires Python 3 and pandas".
    pub compatibility: Option<String>,
}

/// One of the org's skills, its files apart (in its archive). In JSON:
///
/// ```json
/// { "id": "…", "name": "brand-carousel", "description": "Lays out a carousel …",
///   "license": null, "compatibility": "Requires Python 3", "source": "github",
///   "sourceUrl": "https://github.com/acme/skills/tree/main/brand-carousel", "enabled": true,
///   "scripts": true, "version": "…", "bytes": 48213, "createdBy": "<user>", "updatedBy": "<user>",
///   "createdAt": 1792000000000, "updatedAt": 1792000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub id: String,
    #[serde(flatten)]
    pub about: About,
    pub source: Source,
    /// The GitHub address it was fetched from, when it came from one.
    pub source_url: Option<String>,
    /// Whether the agent and the writer use it: one may be turned off without losing it.
    pub enabled: bool,
    /// Whether it holds scripts, which the agent may run in a sandbox: a skill that does is
    /// added and saved only by an admin, as each member's agent runs them.
    pub scripts: bool,
    /// Its archive's id, new with every save: a desktop that unpacked this version has it.
    pub version: String,
    /// How big its archive is, zipped.
    pub bytes: i64,
    /// The member who added it, and the one who saved its latest version.
    pub created_by: String,
    pub updated_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// The org's skills, by name. Never paged: there are at most [`MAX_SKILLS`], and every prompt
/// lists them all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Skills {
    pub skills: Vec<Skill>,
}

/// Why a skill can't be called `name`, in words for the user, or `None` when it can. The spec's
/// rules, kept to ASCII, as a name is also the folder the desktop unpacks it into.
///
/// | name             | problem                                                      |
/// | ---------------- | ------------------------------------------------------------ |
/// | `pdf-processing` | `None`                                                       |
/// | ``               | `give the skill a name`                                      |
/// | 65 letters       | `a skill's name is at most 64 characters`                    |
/// | `PDF`, `pdf_x`   | `a skill's name is lower-case letters, digits and hyphens …` |
/// | `-pdf`, `pdf-`   | `a skill's name doesn't start or end with a hyphen`          |
/// | `pdf--x`         | `a skill's name has no two hyphens in a row`                 |
pub fn name_problem(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("give the skill a name".to_string());
    }
    if name.chars().count() > MAX_NAME {
        return Some(format!("a skill's name is at most {MAX_NAME} characters"));
    }
    // Only these characters, so it is the same name in a URL, a folder and a prompt.
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if !name.chars().all(allowed) {
        return Some(format!(
            "a skill's name is lower-case letters, digits and hyphens, like pdf-processing: \
             \"{name}\" is not"
        ));
    }
    if name.starts_with('-') || name.ends_with('-') {
        return Some("a skill's name doesn't start or end with a hyphen".to_string());
    }
    if name.contains("--") {
        return Some("a skill's name has no two hyphens in a row".to_string());
    }
    None
}

/// Why a skill can't say this of itself, in words for the user, or `None` when it can: its name
/// ([`name_problem`]), then a description of 1 to 1,024 characters, a license of at most 200 and
/// a compatibility note of at most 500, each counted in characters, as given (trimmed already).
///
/// | about                                | problem                                          |
/// | ------------------------------------ | ------------------------------------------------ |
/// | `pdf`, "Reads PDFs."                 | `None`                                           |
/// | `PDF`, "Reads PDFs."                 | the name's                                       |
/// | `pdf`, ""                            | `describe what the skill does and when to use it` |
/// | `pdf`, 1,025 letters                 | `a skill's description is at most 1024 characters` |
/// | `pdf`, "Reads PDFs.", a 201-letter license | `a skill's license is at most 200 characters` |
pub fn about_problem(about: &About) -> Option<String> {
    if let Some(problem) = name_problem(&about.name) {
        return Some(problem);
    }
    if about.description.is_empty() {
        return Some("describe what the skill does and when to use it".to_string());
    }
    let too_long = |text: Option<&str>, max: usize, what: &str| {
        text.filter(|text| text.chars().count() > max)
            .map(|_| format!("a skill's {what} is at most {max} characters"))
    };
    too_long(Some(&about.description), MAX_DESCRIPTION, "description")
        .or_else(|| too_long(about.license.as_deref(), MAX_LICENSE, "license"))
        .or_else(|| {
            too_long(
                about.compatibility.as_deref(),
                MAX_COMPATIBILITY,
                "compatibility note",
            )
        })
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
    fn takes_the_names_the_spec_allows() {
        for name in ["pdf-processing", "a", "web2-post", &"x".repeat(64)] {
            assert_eq!(name_problem(name), None, "{name}");
        }
    }

    #[test]
    fn refuses_the_names_the_spec_refuses() {
        let problem = |name: &str| name_problem(name).unwrap_or_default();

        assert_eq!(problem(""), "give the skill a name");
        assert_eq!(
            problem(&"x".repeat(65)),
            "a skill's name is at most 64 characters"
        );
        for name in ["PDF", "pdf_x", "pdf x", "café"] {
            assert!(
                problem(name).starts_with("a skill's name is lower-case"),
                "{name}"
            );
        }
        for name in ["-pdf", "pdf-"] {
            assert_eq!(
                problem(name),
                "a skill's name doesn't start or end with a hyphen"
            );
        }
        assert_eq!(
            problem("pdf--x"),
            "a skill's name has no two hyphens in a row"
        );
    }

    #[test]
    fn keeps_a_description_to_1024_characters_and_the_notes_to_theirs() {
        let problem = |about: &About| about_problem(about).unwrap_or_default();

        assert_eq!(about_problem(&about("pdf", "Reads PDFs.")), None);
        // Characters, not bytes: 1,024 "é" are 2,048 bytes, and allowed.
        assert_eq!(about_problem(&about("pdf", &"é".repeat(1024))), None);
        assert!(problem(&about("PDF", "Reads PDFs.")).starts_with("a skill's name"));
        assert_eq!(
            problem(&about("pdf", "")),
            "describe what the skill does and when to use it"
        );
        assert_eq!(
            problem(&about("pdf", &"x".repeat(1025))),
            "a skill's description is at most 1024 characters"
        );
        let licensed = About {
            license: Some("x".repeat(201)),
            ..about("pdf", "Reads PDFs.")
        };
        assert_eq!(
            problem(&licensed),
            "a skill's license is at most 200 characters"
        );
        let needy = About {
            compatibility: Some("x".repeat(501)),
            ..about("pdf", "Reads PDFs.")
        };
        assert_eq!(
            problem(&needy),
            "a skill's compatibility note is at most 500 characters"
        );
    }

    #[test]
    fn writes_a_skill_flat_in_camel_case() {
        let skill = Skill {
            id: "s1".to_string(),
            about: about("pdf", "Reads PDFs."),
            source: Source::Github,
            source_url: Some("https://github.com/acme/skills/tree/main/pdf".to_string()),
            enabled: true,
            scripts: false,
            version: "v1".to_string(),
            bytes: 10,
            created_by: "u1".to_string(),
            updated_by: "u1".to_string(),
            created_at: 1,
            updated_at: 2,
        };

        let json = serde_json::to_value(&skill).unwrap();

        assert_eq!(json["name"], "pdf");
        assert_eq!(json["source"], "github");
        assert_eq!(
            json["sourceUrl"],
            "https://github.com/acme/skills/tree/main/pdf"
        );
        assert_eq!(serde_json::from_value::<Skill>(json).unwrap(), skill);
    }
}
