//! The skill routes (src/skills.rs), called over HTTP on the real build (packages/testing): the
//! org's skills, each added with what its SKILL.md says and its folder zipped as the body, read
//! back by version, saved anew, turned off and removed, each change only by whoever added it or
//! an admin.
//!
//! The API keeps an archive as given, so the tests send any bytes as one: the desktop zips it.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Person, Test, text};

/// An archive of `size` bytes, each its place's last eight bits: 0, 1, …, 255, 0, 1, …
fn archive(size: usize) -> Vec<u8> {
    (0..size).map(|at| (at % 256) as u8).collect()
}

/// The query a skill is saved with: what its SKILL.md says, URL-encoded, as `name=pdf&
/// description=Reads%20PDFs.`.
fn saving(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{key}={}", encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `text` as it goes in a query: letters, digits and `-._~` as they are, every other byte as
/// `%XX`. "Reads PDFs." → "Reads%20PDFs.".
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// The names of the skills `answer` lists, in order.
fn names(answer: &Value) -> Vec<String> {
    answer["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|skill| text(&skill["name"]))
        .collect()
}

/// Jane, an admin, adds a skill; Omar, a member, lists it and reads its archive; Jane saves a
/// new version of it, renamed and from GitHub, whose archive replaces the old one's; she turns
/// it off, and removes it, its archive with it.
fn adds_reads_saves_and_removes_skills(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let skills = format!("/v1/orgs/{org}/skills");

    let added = test.by(&jane).upload(
        &format!(
            "{skills}?{}",
            saving(&[
                ("name", " brand-carousel "),
                ("description", " Lays out a carousel. Use for slides. "),
                ("compatibility", "Requires Python 3"),
            ])
        ),
        "application/zip",
        archive(1000),
    );
    assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
    assert_eq!(added.body["name"], "brand-carousel");
    assert_eq!(
        added.body["description"],
        "Lays out a carousel. Use for slides."
    );
    assert_eq!(added.body["license"], Value::Null);
    assert_eq!(added.body["compatibility"], "Requires Python 3");
    assert_eq!(added.body["source"], "upload");
    assert_eq!(added.body["enabled"], true);
    assert_eq!(added.body["bytes"], 1000);
    assert_eq!(added.body["createdBy"], json!(jane.id));
    let id = text(&added.body["id"]);
    let first = text(&added.body["version"]);
    let skill = format!("{skills}/{id}");

    let listed = test.by(&omar).get(&skills);
    assert_eq!(listed.status, StatusCode::OK);
    assert_eq!(names(&listed.body), ["brand-carousel"]);
    assert_eq!(test.by(&omar).get(&skill).body["version"], json!(first));
    let read = test
        .by(&omar)
        .download(&format!("{skill}/versions/{first}"), None);
    assert_eq!(read.status, StatusCode::OK);
    assert_eq!(read.body, archive(1000));
    assert_eq!(read.header("Content-Type"), Some("application/zip"));

    let saved = test.by(&jane).upload(
        &format!(
            "{skill}/versions?{}",
            saving(&[
                ("name", "carousel"),
                ("description", "Lays out a carousel."),
                ("license", "Apache-2.0"),
                ("source", "github"),
                (
                    "sourceUrl",
                    "https://github.com/acme/skills/tree/main/carousel"
                ),
            ])
        ),
        "application/zip",
        archive(300),
    );
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    assert_eq!(saved.body["id"], json!(id));
    assert_eq!(saved.body["name"], "carousel");
    assert_eq!(saved.body["license"], "Apache-2.0");
    assert_eq!(saved.body["compatibility"], Value::Null);
    assert_eq!(saved.body["source"], "github");
    assert_eq!(saved.body["bytes"], 300);
    let second = text(&saved.body["version"]);
    assert_ne!(second, first);
    assert_eq!(
        test.by(&omar)
            .download(&format!("{skill}/versions/{first}"), None)
            .status,
        StatusCode::NOT_FOUND,
        "the old version is gone"
    );
    assert_eq!(
        test.by(&omar)
            .download(&format!("{skill}/versions/{second}"), None)
            .body,
        archive(300)
    );

    let off = test.by(&jane).put(&skill, json!({ "enabled": false }));
    assert_eq!(off.status, StatusCode::OK, "{off:?}");
    assert_eq!(off.body["enabled"], false);
    let again = test.by(&jane).upload(
        &format!(
            "{skill}/versions?{}",
            saving(&[("name", "carousel"), ("description", "Lays out one.")])
        ),
        "application/zip",
        archive(10),
    );
    assert_eq!(again.body["enabled"], false, "a new version stays off");
    let third = text(&again.body["version"]);

    assert_eq!(test.by(&jane).delete(&skill).status, StatusCode::NO_CONTENT);
    assert_eq!(test.by(&omar).get(&skill).status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&omar)
            .download(&format!("{skill}/versions/{third}"), None)
            .status,
        StatusCode::NOT_FOUND
    );
    assert!(names(&test.by(&omar).get(&skills).body).is_empty());
}

/// Any member adds a skill; only whoever added it, or an admin, changes or removes it. One
/// outside the org sees none of it.
fn lets_whoever_added_a_skill_or_an_admin_change_it(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let lina = test.person("lina");
    let outsider = test.person("sami");
    let org = test.by(&jane).org("Acme");
    for (person, name) in [(&omar, "omar"), (&lina, "lina")] {
        let code = test.by(&jane).invite(&org, &test.email(name), "member");
        assert_eq!(test.by(person).join(&code).status, StatusCode::OK);
    }
    let skills = format!("/v1/orgs/{org}/skills");
    let add = |by: &Person, name: &str| {
        let answer = test.by(by).upload(
            &format!(
                "{skills}?{}",
                saving(&[("name", name), ("description", "Does it.")])
            ),
            "application/zip",
            archive(10),
        );
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        format!("{skills}/{}", text(&answer.body["id"]))
    };
    let janes = add(&jane, "janes");
    let omars = add(&omar, "omars");
    let version = |by: &Person, skill: &str| {
        test.by(by)
            .upload(
                &format!(
                    "{skill}/versions?{}",
                    saving(&[("name", "x"), ("description", "Does it.")])
                ),
                "application/zip",
                archive(10),
            )
            .status
    };

    assert_eq!(version(&omar, &janes), StatusCode::FORBIDDEN);
    assert_eq!(
        test.by(&omar)
            .put(&janes, json!({ "enabled": false }))
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(test.by(&omar).delete(&janes).status, StatusCode::FORBIDDEN);
    assert_eq!(
        test.by(&lina)
            .put(&omars, json!({ "enabled": false }))
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&omar)
            .put(&omars, json!({ "enabled": false }))
            .status,
        StatusCode::OK
    );
    assert_eq!(
        test.by(&jane)
            .put(&omars, json!({ "enabled": true }))
            .status,
        StatusCode::OK,
        "an admin changes anyone's"
    );
    assert_eq!(version(&jane, &omars), StatusCode::OK);

    assert_eq!(
        test.by(&outsider).get(&skills).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(test.by(&outsider).get(&janes).status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&outsider).delete(&janes).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(test.by(&jane).delete(&omars).status, StatusCode::NO_CONTENT);
}

/// What no skill may say of itself, a name the org has already, a GitHub source with no GitHub
/// address, and an empty or oversized archive are each refused.
fn refuses_what_is_no_skill(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let skills = format!("/v1/orgs/{org}/skills");
    let add = |pairs: &[(&str, &str)], size: usize| {
        test.by(&jane).upload(
            &format!("{skills}?{}", saving(pairs)),
            "application/zip",
            archive(size),
        )
    };
    let described = |name| vec![("name", name), ("description", "Does it.")];

    assert_eq!(add(&described("pdf"), 10).status, StatusCode::CREATED);
    let taken = add(&described("pdf"), 10);
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert!(text(&taken.body["error"]).contains("pdf"), "{taken:?}");
    for refused in [
        described("PDF"),
        described("pdf--x"),
        vec![("name", "x")],
        vec![("description", "Does it.")],
        vec![
            ("name", "x"),
            ("description", "Does it."),
            ("source", "github"),
        ],
        vec![
            ("name", "x"),
            ("description", "Does it."),
            ("source", "github"),
            ("sourceUrl", "https://gitlab.com/acme/x"),
        ],
        vec![
            ("name", "x"),
            ("description", "Does it."),
            ("source", "zip"),
        ],
    ] {
        assert_eq!(
            add(&refused, 10).status,
            StatusCode::BAD_REQUEST,
            "{refused:?}"
        );
    }
    let long = "x".repeat(1025);
    assert_eq!(
        add(&[("name", "x"), ("description", &long)], 10).status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        add(&described("empty"), 0).status,
        StatusCode::LENGTH_REQUIRED
    );
    assert_eq!(
        add(&described("huge"), 20 * 1024 * 1024 + 1).status,
        StatusCode::PAYLOAD_TOO_LARGE
    );

    // Renamed to the name another skill has.
    let other = add(&described("other"), 10);
    let other = text(&other.body["id"]);
    let renamed = test.by(&jane).upload(
        &format!("{skills}/{other}/versions?{}", saving(&described("pdf"))),
        "application/zip",
        archive(10),
    );
    assert_eq!(renamed.status, StatusCode::CONFLICT);
    assert_eq!(
        test.by(&jane)
            .put(&format!("{skills}/{other}"), json!({ "enabled": "no" }))
            .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        test.by(&jane)
            .download(&format!("{skills}/{other}/versions/old"), None)
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(names(&test.by(&jane).get(&skills).body), ["other", "pdf"]);
}

/// A skill holding scripts is added and saved by an admin only: a member's is refused, and so
/// is their new version with scripts of their own skill; one without scripts stays theirs to
/// save.
fn lets_only_an_admin_save_a_skill_with_scripts(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let skills = format!("/v1/orgs/{org}/skills");
    let send = |by: &Person, path: &str, name: &str, scripts: &str| {
        test.by(by).upload(
            &format!(
                "{path}?{}",
                saving(&[
                    ("name", name),
                    ("description", "Does it."),
                    ("scripts", scripts)
                ])
            ),
            "application/zip",
            archive(10),
        )
    };

    let refused = send(&omar, &skills, "pdf", "true");
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{refused:?}");
    assert!(text(&refused.body["error"]).contains("admin"));
    let plain = send(&omar, &skills, "notes", "false");
    assert_eq!(plain.status, StatusCode::CREATED);
    assert_eq!(plain.body["scripts"], false);
    let notes = format!("{skills}/{}", text(&plain.body["id"]));
    assert_eq!(
        send(&omar, &format!("{notes}/versions"), "notes", "true").status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&omar, &format!("{notes}/versions"), "notes", "false").status,
        StatusCode::OK
    );

    let admins = send(&jane, &skills, "pdf", "true");
    assert_eq!(admins.status, StatusCode::CREATED);
    assert_eq!(admins.body["scripts"], true);
    let saved = send(&jane, &format!("{notes}/versions"), "notes", "true");
    assert_eq!(
        saved.body["scripts"], true,
        "an admin saves scripts into a member's skill"
    );
    assert_eq!(
        send(&jane, &skills, "x", "yes").status,
        StatusCode::BAD_REQUEST
    );
}

fn main() {
    support::people::run(
        24,
        &tests![
            adds_reads_saves_and_removes_skills,
            lets_whoever_added_a_skill_or_an_admin_change_it,
            refuses_what_is_no_skill,
            lets_only_an_admin_save_a_skill_with_scripts
        ],
    );
}
