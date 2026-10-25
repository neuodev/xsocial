//! Skills (routes.rs): what the org teaches its agent to do (packages/core, `skills`), each a
//! folder kept as one zip archive in R2 ([`archive_key`]), under the version it is, and a row in
//! D1 saying what its SKILL.md says of it. The desktop reads the SKILL.md and zips the folder;
//! the API checks what it says of itself (core's `about_problem`) and keeps the archive as
//! given. Any member adds a skill and reads every one; only whoever added it, or an admin,
//! saves a new version of it, turns it on or off, or removes it, since each member's agent runs
//! what it says. A skill holding scripts (`scripts=true`, as the desktop finds them), which
//! each member's agent may run in a sandbox, is added and saved by an admin only. Every route
//! enters the org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! ```text
//! GET    /v1/orgs/<org>/skills                   { "skills": [{ "id", "name", … }] }, by name
//! POST   /v1/orgs/<org>/skills?name=&description=&license=&compatibility=&source=&sourceUrl=
//!                         &scripts=              the archive as the body → 201
//! GET    /v1/orgs/<org>/skills/<id>              one
//! PUT    /v1/orgs/<org>/skills/<id>              { "enabled": false }
//! POST   /v1/orgs/<org>/skills/<id>/versions?name=&description=&…
//!                                                a new version, its archive as the body
//! GET    /v1/orgs/<org>/skills/<id>/versions/<version>   that version's archive
//! DELETE /v1/orgs/<org>/skills/<id>
//! ```

use serde::Deserialize;
use worker::{FixedLengthStream, Headers, HttpMetadata, Request, Response};
use xsocial_core::refs::filled;
use xsocial_core::skills::{MAX_ARCHIVE_BYTES, MAX_SKILLS, Skills, about_problem};

use crate::Call;
use crate::http::{self, Refusal, sentence};
use crate::models::members::Role;
use crate::models::skills::{About, Skill, Source, Version};
use crate::orgs::{self, Entered};
use crate::random;

/// The address every skill fetched from GitHub starts with.
const GITHUB: &str = "https://github.com/";

/// `PUT /v1/orgs/<org>/skills/<id>`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    enabled: bool,
}

/// `GET /v1/orgs/<org>/skills`: all the org's skills, by name.
pub async fn list(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let skills = Skills {
        skills: call.db.skills().all(org).await?,
    };
    Ok(http::json(200, &skills)?)
}

/// `POST /v1/orgs/<org>/skills?name=&description=&license=&compatibility=&source=&sourceUrl=`:
/// adds a skill, by the member, turned on: what its SKILL.md says of it in the query, its
/// folder zipped as the body, its size as `Content-Length`. Its archive goes to R2, then its row
/// to D1. A 400 for what no skill may say of itself (core's `about_problem`), or a GitHub source
/// with no GitHub address; a 403 for one holding scripts, unless by an admin; a 409 for a name
/// the org has already, or past 100 skills; a 411 with no size, a 413 over 20 MB.
pub async fn add(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let saved = Saved::read(request)?;
    may_save(&entered, &saved)?;
    let skills = call.db.skills();
    if skills.named(org, &saved.about.name).await?.is_some() {
        return Err(taken(&saved.about.name));
    }
    if skills.count(org).await? >= MAX_SKILLS {
        return Err(Refusal::new(
            409,
            format!("An org keeps at most {MAX_SKILLS} skills: remove one first."),
        ));
    }

    let id = random::id()?;
    let version = random::id()?;
    store(request, call, &archive_key(org, &id, &version), saved.bytes).await?;
    let added = skills
        .add(org, &id, &saved.version(&version, &entered.user), call.now)
        .await?;
    Ok(http::json(201, &added)?)
}

/// `GET /v1/orgs/<org>/skills/<id>`: one skill.
pub async fn get(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let skill = call
        .db
        .skills()
        .find(org, id)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &skill)?)
}

/// `PUT /v1/orgs/<org>/skills/<id>`: turns a skill on or off, by whoever added it or an admin
/// (a 403 for anyone else). A 404 for no such skill.
pub async fn update(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let change: Change = http::body(request).await?;
    let skills = call.db.skills();
    let skill = skills.find(org, id).await?.ok_or_else(Refusal::not_found)?;
    may_change(&entered, &skill)?;
    let changed = skills
        .enable(org, id, change.enabled, call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    Ok(http::json(200, &changed)?)
}

/// `POST /v1/orgs/<org>/skills/<id>/versions?name=&description=&…`: saves a new version of a
/// skill, by whoever added it or an admin (a 403 for anyone else), as `add` takes one: in place
/// of what it said of itself, where it came from and its archive, whose old version goes. It
/// stays on or off as it was. A 404 for no such skill; a 409 for a new name another skill has;
/// otherwise refused as `add` refuses.
pub async fn save(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let skills = call.db.skills();
    let skill = skills.find(org, id).await?.ok_or_else(Refusal::not_found)?;
    may_change(&entered, &skill)?;
    let saved = Saved::read(request)?;
    may_save(&entered, &saved)?;
    // Renamed (its SKILL.md says another name now) to a name another of the org's skills has.
    let namesake = skills.named(org, &saved.about.name).await?;
    if namesake.is_some_and(|namesake| namesake.id != skill.id) {
        return Err(taken(&saved.about.name));
    }

    let version = random::id()?;
    store(request, call, &archive_key(org, id, &version), saved.bytes).await?;
    let changed = skills
        .save(org, id, &saved.version(&version, &entered.user), call.now)
        .await?
        .ok_or_else(Refusal::not_found)?;
    call.files
        .delete(archive_key(org, id, &skill.version))
        .await?;
    Ok(http::json(200, &changed)?)
}

/// `GET /v1/orgs/<org>/skills/<id>/versions/<version>`: that version's archive, a zip. Never
/// changing, it may be kept as long as wanted. A 404 for no such skill, or a version that is no
/// longer its latest (a desktop that listed the skills just before it changed lists again).
pub async fn archive(
    org: &str,
    id: &str,
    version: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let skill = call
        .db
        .skills()
        .find(org, id)
        .await?
        .filter(|skill| skill.version == version)
        .ok_or_else(Refusal::not_found)?;
    let object = call
        .files
        .get(archive_key(org, id, version))
        .execute()
        .await?
        .ok_or_else(|| Refusal::internal(format!("skill {id}'s archive is not in R2")))?;
    let body = object
        .body()
        .ok_or_else(|| Refusal::internal(format!("skill {id}'s archive has no body")))?;
    let headers = Headers::new();
    headers.set("Content-Type", "application/zip")?;
    headers.set("Content-Length", &skill.bytes.to_string())?;
    headers.set("Cache-Control", "private, max-age=31536000, immutable")?;
    Ok(Response::from_body(body.response_body()?)?.with_headers(headers))
}

/// `DELETE /v1/orgs/<org>/skills/<id>`: forgets a skill and its archive, by whoever added it or
/// an admin (a 403 for anyone else). A 404 for no such skill.
pub async fn remove(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let skills = call.db.skills();
    let skill = skills.find(org, id).await?.ok_or_else(Refusal::not_found)?;
    may_change(&entered, &skill)?;
    if !skills.remove(org, id).await? {
        return Err(Refusal::not_found());
    }
    call.files
        .delete(archive_key(org, id, &skill.version))
        .await?;
    Ok(http::done()?)
}

// --- What the routes share -----------------------------------------------------------------

/// Where in R2 a version of a skill's archive is: `orgs/<org>/skills/<skill>/<version>`.
pub fn archive_key(org: &str, skill: &str, version: &str) -> String {
    format!("orgs/{org}/skills/{skill}/{version}")
}

/// A version of a skill as a request gives it, checked: what its SKILL.md says, where it came
/// from, whether it holds scripts, and how big its archive (the body) is.
struct Saved {
    about: About,
    source: Source,
    source_url: Option<String>,
    scripts: bool,
    bytes: u64,
}

impl Saved {
    /// Reads the version a request saves from its query and headers, `scripts` false unless
    /// `true`. A 400 for what no skill may say of itself, a GitHub source with no GitHub address,
    /// or `scripts` neither true nor false; a 411 with no size, a 413 over 20 MB.
    fn read(request: &Request) -> Result<Self, Refusal> {
        let refused = |problem: &str| Refusal::bad_request(sentence(problem));
        // Each part trimmed, and none when blank: a blank description is then refused below.
        let about = About {
            name: filled(http::query(request, "name")?).unwrap_or_default(),
            description: filled(http::query(request, "description")?).unwrap_or_default(),
            license: filled(http::query(request, "license")?),
            compatibility: filled(http::query(request, "compatibility")?),
        };
        if let Some(problem) = about_problem(&about) {
            return Err(refused(&problem));
        }
        let source: Source = http::query_as(request, "source")?.unwrap_or(Source::Upload);
        let source_url = filled(http::query(request, "sourceUrl")?);
        if let Some(problem) = source_problem(source, source_url.as_deref()) {
            return Err(refused(problem));
        }
        let scripts = match http::query(request, "scripts")?.as_deref() {
            None | Some("false") => false,
            Some("true") => true,
            Some(_) => return Err(refused("`scripts` is true or false")),
        };
        let bytes = request
            .headers()
            .get("Content-Length")?
            .and_then(|header| header.trim().parse::<u64>().ok())
            .filter(|bytes| *bytes > 0)
            .ok_or_else(|| Refusal::new(411, "Give the archive's size as its Content-Length."))?;
        if bytes > MAX_ARCHIVE_BYTES {
            return Err(Refusal::new(
                413,
                "A skill's archive is at most 20 MB, zipped.",
            ));
        }
        Ok(Self {
            about,
            source,
            source_url,
            scripts,
            bytes,
        })
    }

    /// The version to keep, its archive in R2 as `id`, saved by `member`.
    fn version<'a>(&'a self, id: &'a str, member: &'a str) -> Version<'a> {
        Version {
            id,
            member,
            about: &self.about,
            source: self.source,
            source_url: self.source_url.as_deref(),
            scripts: self.scripts,
            bytes: self.bytes as i64,
        }
    }
}

/// Puts the request's body, `bytes` long, into R2 at `key`, as a zip.
async fn store(
    request: &mut Request,
    call: &Call<'_>,
    key: &str,
    bytes: u64,
) -> Result<(), Refusal> {
    let stream = FixedLengthStream::wrap(request.stream()?, bytes);
    call.files
        .put(key, stream)
        .http_metadata(HttpMetadata {
            content_type: Some("application/zip".to_string()),
            ..HttpMetadata::default()
        })
        .execute()
        .await?;
    Ok(())
}

/// A 403 unless the member added `skill` or is an admin: each member's agent runs what a skill
/// says, so not every member may change another's.
fn may_change(entered: &Entered, skill: &Skill) -> Result<(), Refusal> {
    if entered.role == Role::Admin || entered.user == skill.created_by {
        return Ok(());
    }
    Err(Refusal::new(
        403,
        "Only whoever added a skill, or an admin, can change it.",
    ))
}

/// A 403 for a version holding scripts, unless an admin saves it: each member's agent may run
/// them, so a member can't make another's run code they never chose.
fn may_save(entered: &Entered, saved: &Saved) -> Result<(), Refusal> {
    if !saved.scripts || entered.role == Role::Admin {
        return Ok(());
    }
    Err(Refusal::new(
        403,
        "Only an admin can add or save a skill with scripts, as every member's agent may run them.",
    ))
}

/// The 409 for a name another of the org's skills has.
fn taken(name: &str) -> Refusal {
    Refusal::new(
        409,
        format!("The org has a skill called {name} already: save a new version of it instead."),
    )
}

/// Why a skill can't have come from `source` at `url`, or `None` when it can: one from GitHub
/// says its GitHub address.
///
/// | source  | url                                    | problem                          |
/// | ------- | -------------------------------------- | -------------------------------- |
/// | upload  | none                                   | `None`                           |
/// | github  | `https://github.com/acme/skills/…`     | `None`                           |
/// | github  | none, or `https://gitlab.com/…`        | "give the GitHub address it was fetched from as its sourceUrl" |
fn source_problem(source: Source, url: Option<&str>) -> Option<&'static str> {
    let from_github = url.is_some_and(|url| url.starts_with(GITHUB));
    (source == Source::Github && !from_github)
        .then_some("give the GitHub address it was fetched from as its sourceUrl")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_a_skill_from_github_for_its_github_address() {
        let github = Some("https://github.com/anthropics/skills/tree/main/skills/pptx");

        assert_eq!(source_problem(Source::Upload, None), None);
        assert_eq!(source_problem(Source::Written, None), None);
        assert_eq!(source_problem(Source::Github, github), None);
        assert!(source_problem(Source::Github, None).is_some());
        assert!(source_problem(Source::Github, Some("https://gitlab.com/acme/skills")).is_some());
    }

    #[test]
    fn keeps_each_version_of_a_skill_apart_in_r2() {
        assert_eq!(archive_key("o", "s", "v1"), "orgs/o/skills/s/v1");
    }
}
