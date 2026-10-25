//! A skill's folder, held in memory: its files by their paths inside it, and its SKILL.md read.
//! However a skill arrives (a zip, a lone SKILL.md, a GitHub folder's files, written in the app),
//! it becomes a [`Folder`] the same way ([`Folder::from_files`]): found by its SKILL.md, its
//! paths checked, what systems leave beside files dropped, within the limits a desktop unpacks.

use xsocial_core::skills::About;

use super::manifest::Manifest;
use super::paths::{MANIFEST, is_clutter, is_script, path_problem};

/// The most files a skill holds: ten times Anthropic's largest (its Office skills, with their
/// XML schemas, hold about a hundred).
pub const MAX_FILES: usize = 1000;

/// The most bytes a skill's files hold, unpacked: 50 MB. A zip of 20 MB (the most the API keeps,
/// core's `MAX_ARCHIVE_BYTES`) of text unpacks to more, but no skill needs it, and a zip made to
/// unpack to gigabytes stops here.
pub const MAX_BYTES: u64 = 50 * 1024 * 1024;

/// One of a skill's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Its path inside the skill, parts split by `/`: "scripts/layout.py".
    pub path: String,
    pub bytes: Vec<u8>,
    /// Whether it may be run as a program, as a script (`#!/usr/bin/env python3`) is marked in
    /// the zip it came in.
    pub executable: bool,
}

impl File {
    /// A file of text, not to be run: a SKILL.md, a reference.
    pub fn text(path: &str, text: &str) -> Self {
        Self {
            path: path.to_string(),
            bytes: text.as_bytes().to_vec(),
            executable: false,
        }
    }
}

/// A skill's folder: its SKILL.md read, and all its files, by path, that one among them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub manifest: Manifest,
    pub files: Vec<File>,
}

impl Folder {
    /// The skill among `files`, their paths from wherever they were taken: at the top of them,
    /// or in a folder of theirs, as a zip of a folder holds it.
    ///
    /// | paths                                              | the skill's files               |
    /// | -------------------------------------------------- | ------------------------------- |
    /// | `SKILL.md`, `scripts/run.py`                       | the same                        |
    /// | `pdf/SKILL.md`, `pdf/scripts/run.py`, `README.md`  | `SKILL.md`, `scripts/run.py`    |
    /// | `pdf/SKILL.md`, `pdf/examples/x/SKILL.md`          | `SKILL.md`, `examples/x/SKILL.md` |
    /// | `a/SKILL.md`, `b/SKILL.md`                         | refused: two skills             |
    /// | `README.md`                                        | refused: no SKILL.md            |
    ///
    /// Its SKILL.md is the one nearest the top; the files outside its folder are left out, and
    /// what systems leave beside files (`__MACOSX/`, `.DS_Store`). Refused, in words for the
    /// user: no SKILL.md, two at the same depth, a path that leaves the skill, a path twice,
    /// over 1,000 files or 50 MB, or a SKILL.md that can't be read (src/skills/manifest.rs).
    pub fn from_files(files: Vec<File>) -> Result<Self, String> {
        let root = root(&files)?;
        let mut kept = Vec::new();
        for file in files {
            let Some(path) = file.path.strip_prefix(&root) else {
                continue;
            };
            if is_clutter(path) {
                continue;
            }
            if let Some(problem) = path_problem(path) {
                return Err(problem);
            }
            kept.push(File {
                path: path.to_string(),
                ..file
            });
        }
        kept.sort_by(|a, b| a.path.cmp(&b.path));
        within_limits(&kept)?;

        let manifest = kept
            .iter()
            .find(|file| file.path == MANIFEST)
            .ok_or("it holds no SKILL.md")?;
        let text = std::str::from_utf8(&manifest.bytes)
            .map_err(|_| "its SKILL.md is not text (UTF-8)".to_string())?;
        Ok(Self {
            manifest: Manifest::read(text)?,
            files: kept,
        })
    }

    /// A skill of one file, its SKILL.md: one uploaded alone.
    pub fn lone(bytes: Vec<u8>) -> Result<Self, String> {
        Self::from_files(vec![File {
            path: MANIFEST.to_string(),
            bytes,
            executable: false,
        }])
    }

    /// The skill with its SKILL.md rewritten as `text`, its other files as they were: one edited
    /// in the app. Refused as [`Folder::from_files`] refuses (a SKILL.md that can't be read).
    pub fn rewritten(self, text: &str) -> Result<Self, String> {
        let others = self.files.into_iter().filter(|file| file.path != MANIFEST);
        Self::from_files(
            std::iter::once(File::text(MANIFEST, text))
                .chain(others)
                .collect(),
        )
    }

    /// The SKILL.md as text, as `from_files` found it.
    pub fn manifest_text(&self) -> String {
        self.files
            .iter()
            .find(|file| file.path == MANIFEST)
            .map(|file| String::from_utf8_lossy(&file.bytes).into_owned())
            .unwrap_or_default()
    }

    /// What the skill says of itself.
    pub fn about(&self) -> &About {
        &self.manifest.about
    }

    /// Whether it holds a script (`paths::is_script`), which the agent may run: a skill that
    /// does is saved by an admin only.
    pub fn has_scripts(&self) -> bool {
        self.files
            .iter()
            .any(|file| is_script(&file.path, file.executable))
    }
}

/// Where the skill's folder is among `files`: `""` at the top, or its folder's path with a
/// trailing `/` ("pdf/"), by the SKILL.md nearest the top.
fn root(files: &[File]) -> Result<String, String> {
    // Each SKILL.md's depth, by the `/`s in its path: "SKILL.md" 0, "pdf/SKILL.md" 1.
    let manifests: Vec<(usize, &str)> = files
        .iter()
        .map(|file| file.path.as_str())
        .filter(|path| !is_clutter(path))
        .filter(|path| *path == MANIFEST || path.ends_with(&format!("/{MANIFEST}")))
        .map(|path| (path.matches('/').count(), path))
        .collect();
    let top = manifests
        .iter()
        .map(|(depth, _)| *depth)
        .min()
        .ok_or("it holds no SKILL.md: a skill is a folder with a SKILL.md at its top")?;
    // The folders of the SKILL.md files nearest the top, each once: one SKILL.md given twice is
    // one folder, refused later as a path twice (`within_limits`).
    let mut nearest: Vec<&str> = manifests
        .iter()
        .filter(|(depth, _)| *depth == top)
        .map(|(_, path)| path.strip_suffix(MANIFEST).unwrap_or(path))
        .collect();
    nearest.sort_unstable();
    nearest.dedup();
    match nearest.as_slice() {
        [root] => Ok(root.to_string()),
        several => Err(format!(
            "it holds {} skills ({}): add one at a time",
            several.len(),
            several.join(", ")
        )),
    }
}

/// Why these files are too many or too big for a skill, or hold a path twice; `Ok` when they are
/// not.
fn within_limits(files: &[File]) -> Result<(), String> {
    if files.len() > MAX_FILES {
        return Err(format!(
            "it holds {} files: a skill holds at most {MAX_FILES}",
            files.len()
        ));
    }
    let bytes: u64 = files.iter().map(|file| file.bytes.len() as u64).sum();
    if bytes > MAX_BYTES {
        return Err("its files hold over 50 MB: a skill holds at most that".to_string());
    }
    // Sorted already, so a path given twice is two files side by side.
    if let Some(pair) = files.windows(2).find(|pair| pair[0].path == pair[1].path) {
        return Err(format!("it holds {} twice", pair[0].path));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = "---\nname: pdf\ndescription: Reads PDFs.\n---\n# PDF\n";

    fn paths(folder: &Folder) -> Vec<&str> {
        folder.files.iter().map(|file| file.path.as_str()).collect()
    }

    #[test]
    fn takes_a_skill_at_the_top_of_its_files() {
        let folder = Folder::from_files(vec![
            File::text("scripts/run.py", "print(1)"),
            File::text("SKILL.md", SKILL),
        ])
        .unwrap();

        assert_eq!(folder.about().name, "pdf");
        assert_eq!(paths(&folder), ["SKILL.md", "scripts/run.py"]);
        assert!(folder.has_scripts());
        assert!(
            !Folder::lone(SKILL.as_bytes().to_vec())
                .unwrap()
                .has_scripts()
        );
    }

    #[test]
    fn takes_a_skill_from_the_folder_its_files_are_in() {
        let folder = Folder::from_files(vec![
            File::text("README.md", "A repository"),
            File::text("pdf/SKILL.md", SKILL),
            File::text("pdf/examples/form/SKILL.md", SKILL),
            File::text("pdf/.DS_Store", ""),
            File::text("__MACOSX/pdf/._SKILL.md", ""),
        ])
        .unwrap();

        assert_eq!(paths(&folder), ["SKILL.md", "examples/form/SKILL.md"]);
    }

    #[test]
    fn takes_a_skill_md_alone() {
        let folder = Folder::lone(SKILL.as_bytes().to_vec()).unwrap();

        assert_eq!(paths(&folder), ["SKILL.md"]);
        assert_eq!(folder.manifest.body, "# PDF\n");
    }

    #[test]
    fn rewrites_its_skill_md_and_keeps_its_other_files() {
        let folder = Folder::from_files(vec![
            File::text("SKILL.md", SKILL),
            File::text("scripts/run.py", "print(1)"),
        ])
        .unwrap();
        let edited = "---\nname: pdf-forms\ndescription: Fills forms.\n---\n# Forms\n";

        let rewritten = folder.clone().rewritten(edited).unwrap();

        assert_eq!(rewritten.about().name, "pdf-forms");
        assert_eq!(rewritten.manifest_text(), edited);
        assert_eq!(paths(&rewritten), ["SKILL.md", "scripts/run.py"]);
        assert!(folder.rewritten("# no frontmatter").is_err());
    }

    #[test]
    fn refuses_files_that_are_no_one_skill() {
        let problem = |files: Vec<File>| Folder::from_files(files).unwrap_err();

        assert!(problem(vec![File::text("README.md", "")]).starts_with("it holds no SKILL.md"));
        assert_eq!(
            problem(vec![
                File::text("a/SKILL.md", SKILL),
                File::text("b/SKILL.md", SKILL)
            ]),
            "it holds 2 skills (a/, b/): add one at a time"
        );
        assert!(
            problem(vec![
                File::text("SKILL.md", SKILL),
                File::text("a/../../x", "")
            ])
            .contains("no path inside")
        );
        assert_eq!(
            problem(vec![
                File::text("SKILL.md", SKILL),
                File::text("SKILL.md", SKILL)
            ]),
            "it holds SKILL.md twice"
        );
        assert_eq!(
            problem(vec![File {
                path: "SKILL.md".to_string(),
                bytes: vec![0xff, 0xfe],
                executable: false,
            }]),
            "its SKILL.md is not text (UTF-8)"
        );
        assert!(problem(vec![File::text("SKILL.md", "# PDF")]).starts_with("SKILL.md must start"));
    }

    #[test]
    fn refuses_a_skill_past_its_limits() {
        let many: Vec<File> = std::iter::once(File::text("SKILL.md", SKILL))
            .chain((0..MAX_FILES).map(|n| File::text(&format!("f{n}"), "")))
            .collect();
        let huge = vec![
            File::text("SKILL.md", SKILL),
            File {
                path: "big.bin".to_string(),
                bytes: vec![0; MAX_BYTES as usize],
                executable: false,
            },
        ];

        assert!(
            Folder::from_files(many)
                .unwrap_err()
                .contains("at most 1000")
        );
        assert!(Folder::from_files(huge).unwrap_err().contains("50 MB"));
    }
}
