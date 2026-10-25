//! A skill fetched from a folder of a public GitHub repository, by the address the user copies
//! from their browser: `https://github.com/anthropics/skills/tree/main/skills/pptx`.
//!
//! The repository is downloaded as GitHub's zip of it at that branch, tag or commit (one
//! download, `…/archive/<ref>.zip`, which GitHub doesn't count against the 60 calls an hour its
//! API allows without signing in, often spent already by others on an office's address), and
//! only the folder's files are unpacked from it. What they hold becomes a skill as an upload does
//! (`Folder::from_files`).
//!
//! Where an address points ([`locate`]) and where a file of the zip lands in the skill
//! ([`inside`]) are pure; [`fetch`] downloads.

use std::time::Duration;

use super::archive::unpack;
use super::folder::Folder;
use crate::knowledge::USER_AGENT;
use crate::state::assets::percent_decoded;

/// How long downloading a repository may take.
const TIMEOUT: Duration = Duration::from_secs(120);

/// The largest repository downloaded for a skill, zipped: 100 MB, many times Anthropic's own
/// repository of skills (about 4 MB).
const MAX_DOWNLOAD: usize = 100 * 1024 * 1024;

/// The ref an address with none names: the repository's default branch.
const DEFAULT_REF: &str = "HEAD";

/// Where a GitHub address points: a repository, at a branch, tag or commit, and a folder in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub owner: String,
    pub repo: String,
    /// "main", "v1.2", a commit; "HEAD" (the default branch) when the address names none.
    pub reference: String,
    /// The folder's path in the repository, "skills/pptx"; "" for the whole repository.
    pub folder: String,
}

impl Location {
    /// The address kept as the skill's source, to fetch it again: the folder's page on GitHub,
    /// `https://github.com/anthropics/skills/tree/main/skills/pptx`, or the repository's,
    /// `https://github.com/acme/pdf-skill`, when it is the whole one at its default branch.
    pub fn address(&self) -> String {
        let repository = format!("https://github.com/{}/{}", self.owner, self.repo);
        if self.reference == DEFAULT_REF && self.folder.is_empty() {
            return repository;
        }
        let folder = if self.folder.is_empty() {
            String::new()
        } else {
            format!("/{}", self.folder)
        };
        format!("{repository}/tree/{}{folder}", self.reference)
    }

    /// Where GitHub's zip of the repository at the ref downloads from:
    /// `https://github.com/anthropics/skills/archive/main.zip`.
    fn archive_url(&self) -> String {
        format!(
            "https://github.com/{}/{}/archive/{}.zip",
            self.owner, self.repo, self.reference
        )
    }
}

/// Where a GitHub address points, as the browser shows a repository, a folder or a file. A ref
/// is taken as one part ("main", "v2"): a branch with a `/` in its name ("feature/x") can't be
/// told from a folder, so the folder's address at a commit is needed for one.
///
/// | address                                                      | ref    | folder         |
/// | ------------------------------------------------------------ | ------ | -------------- |
/// | `https://github.com/acme/pdf-skill`                          | HEAD   | ``             |
/// | `github.com/acme/pdf-skill.git`                              | HEAD   | ``             |
/// | `https://github.com/anthropics/skills/tree/main/skills/pptx` | main   | `skills/pptx`  |
/// | `https://github.com/anthropics/skills/blob/main/skills/pptx/SKILL.md` | main | `skills/pptx` |
/// | `https://gitlab.com/acme/x`, `https://github.com/acme`       | refused                 |
pub fn locate(address: &str) -> Result<Location, String> {
    let refused = || {
        format!(
            "{address} is no GitHub repository's address: copy the skill's folder's from GitHub, \
             like https://github.com/anthropics/skills/tree/main/skills/pptx"
        )
    };
    // An address typed without its scheme is taken as https: "github.com/acme/x".
    let trimmed = address.trim().trim_end_matches('/');
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let url = url::Url::parse(&with_scheme).map_err(|_| refused())?;
    if !matches!(url.host_str(), Some("github.com" | "www.github.com")) {
        return Err(refused());
    }
    let parts: Vec<String> = url
        .path_segments()
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .map(percent_decoded)
        .collect();
    let (owner, repo, rest) = match parts.as_slice() {
        [owner, repo, rest @ ..] => (owner, repo.trim_end_matches(".git"), rest),
        _ => return Err(refused()),
    };
    // After the repository: nothing, or `tree/<ref>/<folder…>`, or `blob/<ref>/<file…>`, whose
    // folder is the file's.
    let (reference, folder) = match rest {
        [] => (DEFAULT_REF.to_string(), Vec::new()),
        [kind, reference, path @ ..] if kind == "tree" => (reference.clone(), path.to_vec()),
        [kind, reference, path @ .., _file] if kind == "blob" => (reference.clone(), path.to_vec()),
        _ => return Err(refused()),
    };
    Ok(Location {
        owner: owner.clone(),
        repo: repo.to_string(),
        reference,
        folder: folder.join("/"),
    })
}

/// Where a file of GitHub's zip of a repository lands in the skill in `folder`: its path past
/// the zip's top folder (`<repo>-<commit>/`) and the skill's folder; `None` for one outside it.
///
/// | path in the zip                            | folder        | in the skill      |
/// | ------------------------------------------ | ------------- | ----------------- |
/// | `skills-dbd4588/skills/pdf/SKILL.md`       | `skills/pdf`  | `SKILL.md`        |
/// | `skills-dbd4588/skills/pdf/scripts/run.py` | `skills/pdf`  | `scripts/run.py`  |
/// | `skills-dbd4588/skills/pdf-forms/SKILL.md` | `skills/pdf`  | `None`            |
/// | `pdf-skill-main/SKILL.md`                  | ``            | `SKILL.md`        |
/// | `skills-dbd4588/`                          | ``            | `None`            |
pub fn inside(path: &str, folder: &str) -> Option<String> {
    let (_top, in_repository) = path.split_once('/')?;
    let in_skill = if folder.is_empty() {
        in_repository
    } else {
        // "skills/pdf" holds "skills/pdf/…", never "skills/pdf-forms/…".
        in_repository.strip_prefix(folder)?.strip_prefix('/')?
    };
    (!in_skill.is_empty()).then(|| in_skill.to_string())
}

/// The skill at a GitHub address, downloaded, and the address to keep as its source
/// ([`Location::address`]). Refused, in words for the user: an address that is no GitHub
/// folder's, a repository or ref GitHub doesn't show (private, or none), one over 100 MB zipped,
/// or files that make no skill (`Folder::from_files`).
pub async fn fetch(address: &str) -> Result<(Folder, String), String> {
    let location = locate(address)?;
    let zip = download(&location).await?;
    let files = unpack(&zip, |path| inside(path, &location.folder))?;
    if files.is_empty() {
        return Err(format!("GitHub shows no files in {}", location.address()));
    }
    Ok((Folder::from_files(files)?, location.address()))
}

/// GitHub's zip of the repository at the ref, read as it downloads, and refused once past 100
/// MB: a 404 is a repository or ref it doesn't show.
async fn download(location: &Location) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(USER_AGENT)
        .build()
        .map_err(|error| format!("GitHub can't be asked: {error}"))?;
    let mut response = client
        .get(location.archive_url())
        .send()
        .await
        .map_err(|error| format!("GitHub can't be reached: {error}"))?;
    match response.status().as_u16() {
        200..=299 => {}
        404 => {
            return Err(format!(
                "GitHub shows no {}: check the address, and that the repository is public",
                location.address()
            ));
        }
        status => {
            return Err(format!(
                "GitHub answered {status} for {}",
                location.address()
            ));
        }
    }
    let too_big = || {
        "the repository is over 100 MB zipped: download the skill's folder and upload it as a \
         zip"
        .to_string()
    };
    let mut zip = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("GitHub's download was cut short: {error}"))?
    {
        zip.extend_from_slice(&chunk);
        if zip.len() > MAX_DOWNLOAD {
            return Err(too_big());
        }
    }
    Ok(zip)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn location(reference: &str, folder: &str) -> Location {
        Location {
            owner: "anthropics".to_string(),
            repo: "skills".to_string(),
            reference: reference.to_string(),
            folder: folder.to_string(),
        }
    }

    #[test]
    fn locates_a_repository_a_folder_or_a_file() {
        assert_eq!(
            locate("https://github.com/anthropics/skills").unwrap(),
            location("HEAD", "")
        );
        assert_eq!(
            locate(" github.com/anthropics/skills.git/ ").unwrap(),
            location("HEAD", "")
        );
        assert_eq!(
            locate("https://github.com/anthropics/skills/tree/main/skills/pptx").unwrap(),
            location("main", "skills/pptx")
        );
        assert_eq!(
            locate("https://github.com/anthropics/skills/blob/v2/skills/pptx/SKILL.md").unwrap(),
            location("v2", "skills/pptx")
        );
        assert_eq!(
            locate("https://github.com/anthropics/skills/tree/main/my%20deck").unwrap(),
            location("main", "my deck")
        );
        for refused in [
            "https://gitlab.com/acme/x",
            "https://github.com/acme",
            "https://github.com/acme/x/issues/3",
            "not an address",
        ] {
            assert!(locate(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn keeps_the_folders_address_as_its_source() {
        assert_eq!(
            location("main", "skills/pptx").address(),
            "https://github.com/anthropics/skills/tree/main/skills/pptx"
        );
        assert_eq!(
            location("HEAD", "").address(),
            "https://github.com/anthropics/skills"
        );
        assert_eq!(
            location("v2", "").address(),
            "https://github.com/anthropics/skills/tree/v2"
        );
        assert_eq!(
            location("main", "skills/pptx").archive_url(),
            "https://github.com/anthropics/skills/archive/main.zip"
        );
    }

    #[test]
    fn takes_from_the_zip_only_the_skills_folder() {
        let pdf = |path: &str| inside(path, "skills/pdf");

        assert_eq!(
            pdf("skills-dbd4588/skills/pdf/SKILL.md").as_deref(),
            Some("SKILL.md")
        );
        assert_eq!(
            pdf("skills-dbd4588/skills/pdf/scripts/run.py").as_deref(),
            Some("scripts/run.py")
        );
        assert_eq!(pdf("skills-dbd4588/skills/pdf-forms/SKILL.md"), None);
        assert_eq!(pdf("skills-dbd4588/skills/pdf"), None);
        assert_eq!(pdf("skills-dbd4588/README.md"), None);
        assert_eq!(
            inside("pdf-skill-main/SKILL.md", "").as_deref(),
            Some("SKILL.md")
        );
        assert_eq!(inside("pdf-skill-main/", ""), None);
    }

    // Fetches Anthropic's own PDF skill from GitHub, so it reaches the internet: run it by hand,
    // `cargo test -p xsocial --lib fetches_a_real_skill -- --ignored`.
    #[tokio::test]
    #[ignore = "reaches GitHub"]
    async fn fetches_a_real_skill() {
        let (folder, source) = fetch("https://github.com/anthropics/skills/tree/main/skills/pdf")
            .await
            .unwrap();

        assert_eq!(folder.about().name, "pdf");
        assert_eq!(
            source,
            "https://github.com/anthropics/skills/tree/main/skills/pdf"
        );
        assert!(
            folder
                .files
                .iter()
                .any(|file| file.path.starts_with("scripts/"))
        );
    }
}
