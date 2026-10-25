//! The paths of a skill's files, relative to its folder, as an archive or a repository gives
//! them: `SKILL.md`, `references/colours.md`, `scripts/layout.py`. Each is checked before its
//! file is kept ([`path_problem`]), as the desktop unpacks a skill's files into a folder of its
//! own, where none may land outside it or be a name a system refuses; and what a system leaves
//! beside files is dropped ([`is_clutter`]).

/// The file every skill has at the top of its folder.
pub const MANIFEST: &str = "SKILL.md";

/// The longest path, in bytes, and the longest of its parts: what every system takes.
const MAX_PATH: usize = 1024;
const MAX_PART: usize = 255;

/// The names Windows keeps for its devices, which no file there may have, whatever its
/// extension: `con`, `nul.txt`.
const DEVICES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// What systems and tools leave beside a folder's files, never part of a skill: macOS's
/// `__MACOSX/` and `.DS_Store` in the zips it makes, Windows' `Thumbs.db` and `desktop.ini`,
/// a repository's `.git/`.
const CLUTTER: [&str; 5] = ["__MACOSX", ".DS_Store", "Thumbs.db", "desktop.ini", ".git"];

/// Why a skill can't hold a file at `path`, in words for the user, or `None` when it can: a path
/// relative to the skill's folder, of parts split by `/`, none empty, `.` or `..`, none with a
/// `\`, a `:`, a control character, a trailing dot or space, or a device's name, within the
/// lengths every system takes.
///
/// | path                        | problem                                   |
/// | --------------------------- | ----------------------------------------- |
/// | `references/colours.md`     | `None`                                    |
/// | `/etc/passwd`, `a//b`, `a/` | "… is no path inside the skill"           |
/// | `../outside.md`, `a/./b`    | "… is no path inside the skill"           |
/// | `C:/x`, `a\b`               | "… has a character no file name may have" |
/// | `notes.`, `con.txt`         | "… is a name Windows refuses"             |
pub fn path_problem(path: &str) -> Option<String> {
    if path.len() > MAX_PATH {
        return Some(format!("a skill's file path is at most {MAX_PATH} bytes"));
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts
        .iter()
        .any(|part| part.is_empty() || *part == "." || *part == "..")
    {
        return Some(format!("{path} is no path inside the skill"));
    }
    parts.iter().find_map(|part| part_problem(path, part))
}

/// Why one part of `path` can't be a file's or folder's name, or `None` when it can.
fn part_problem(path: &str, part: &str) -> Option<String> {
    if part.len() > MAX_PART {
        return Some(format!("a name in {path} is over {MAX_PART} bytes"));
    }
    let refused =
        |c: char| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*');
    if part.chars().any(refused) {
        return Some(format!("{path} has a character no file name may have"));
    }
    // "con.txt" is the device "con" to Windows: the name up to its first dot.
    let stem = part.split('.').next().unwrap_or(part).to_ascii_lowercase();
    if part.ends_with(['.', ' ']) || DEVICES.contains(&stem.as_str()) {
        return Some(format!("{path} is a name Windows refuses"));
    }
    None
}

/// Whether the file at `path` is what a system or tool left beside the skill's files, to drop:
/// any part of it is one of [`CLUTTER`], or a macOS `._` file (a file's attributes, apart).
///
/// | path                            | clutter |
/// | ------------------------------- | ------- |
/// | `__MACOSX/pdf/._SKILL.md`       | yes     |
/// | `pdf/.DS_Store`, `.git/HEAD`    | yes     |
/// | `scripts/._run.py`              | yes     |
/// | `pdf/SKILL.md`, `.env.example`  | no      |
pub fn is_clutter(path: &str) -> bool {
    path.split('/')
        .any(|part| CLUTTER.contains(&part) || part.starts_with("._"))
}

/// The extensions of the programs a skill's scripts are written in, whatever their folder:
/// Python, the shells, JavaScript and TypeScript, Ruby, Perl, PowerShell, Windows' batches, and
/// Windows' programs themselves.
const SCRIPTS: [&str; 14] = [
    "py", "sh", "bash", "zsh", "js", "mjs", "cjs", "ts", "rb", "pl", "ps1", "bat", "cmd", "exe",
];

/// Whether the file at `path` (marked `executable` or not in its zip) is a script, which the
/// agent may run: marked executable, in a `scripts/` folder (the spec's), or written in a
/// language of [`SCRIPTS`]. What makes a skill one only an admin saves (api/src/skills.rs).
///
/// | path                     | executable | script |
/// | ------------------------ | ---------- | ------ |
/// | `scripts/fill.py`        | no         | yes    |
/// | `tools/layout.JS`        | no         | yes    |
/// | `bin/convert`            | yes        | yes    |
/// | `scripts/README.md`      | no         | yes    |
/// | `references/forms.md`    | no         | no     |
pub fn is_script(path: &str, executable: bool) -> bool {
    let in_scripts = path.split('/').next() == Some("scripts") && path.contains('/');
    let extension = path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let written = extension.is_some_and(|extension| SCRIPTS.contains(&extension.as_str()));
    executable || in_scripts || written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_a_script_by_its_mark_its_folder_or_its_language() {
        assert!(is_script("scripts/fill.py", false));
        assert!(is_script("tools/layout.JS", false));
        assert!(is_script("bin/convert", true));
        assert!(
            is_script("scripts/README.md", false),
            "the spec's folder for them"
        );
        for plain in [
            "SKILL.md",
            "references/forms.md",
            "scripts",
            "assets/logo.png",
        ] {
            assert!(!is_script(plain, false), "{plain}");
        }
    }

    #[test]
    fn takes_paths_inside_the_skill() {
        for path in [
            "SKILL.md",
            "references/colours.md",
            "scripts/layout.py",
            ".env.example",
            "assets/logo v2.png",
            "café/menu.md",
        ] {
            assert_eq!(path_problem(path), None, "{path}");
        }
    }

    #[test]
    fn refuses_paths_that_leave_the_skill() {
        for path in [
            "/etc/passwd",
            "a//b",
            "a/",
            "",
            "../outside.md",
            "a/../../b",
            "./a",
        ] {
            assert!(
                path_problem(path)
                    .is_some_and(|problem| problem.ends_with("no path inside the skill")),
                "{path}"
            );
        }
    }

    #[test]
    fn refuses_names_a_system_refuses() {
        for path in ["C:/x", "a\\b", "a\u{0}b", "what?.md", "a|b"] {
            assert!(
                path_problem(path).is_some_and(|problem| problem.contains("no file name may have")),
                "{path}"
            );
        }
        for path in ["notes.", "notes ", "con", "docs/NUL.txt", "lpt1.md"] {
            assert!(
                path_problem(path).is_some_and(|problem| problem.contains("Windows refuses")),
                "{path}"
            );
        }
        assert!(path_problem(&"a".repeat(256)).is_some());
        assert!(path_problem(&"a/".repeat(600)).is_some());
        assert_eq!(
            path_problem("console.md"),
            None,
            "only the device's own name"
        );
    }

    #[test]
    fn drops_what_systems_leave_beside_the_files() {
        for path in [
            "__MACOSX/pdf/._SKILL.md",
            "pdf/.DS_Store",
            ".git/HEAD",
            "scripts/._run.py",
            "Thumbs.db",
        ] {
            assert!(is_clutter(path), "{path}");
        }
        for path in ["pdf/SKILL.md", ".env.example", "git/notes.md"] {
            assert!(!is_clutter(path), "{path}");
        }
    }
}
