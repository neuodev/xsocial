//! The routes on an org's lead tags and company tags, and on what each lead and company is
//! tagged with (src/tagging.rs), called over HTTP on the real build (packages/testing): what each
//! does, who may do it, and every refusal.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Test, text};

const NEUODEV: &str = "https://www.linkedin.com/company/neuodev";
const GLOBEX: &str = "https://www.linkedin.com/company/globex";
const JANE_DOE: &str = "https://www.linkedin.com/in/jane-doe";

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Tagging {
    fn tag(&self, org: &str, set: &str, name: &str) -> String;
    fn lead(&self, org: &str) -> String;
    fn company(&self, org: &str, page: &str) -> String;
}

impl Tagging for As<'_> {
    /// Adds a tag named `name` to `org`'s `set` ("lead-tags", "company-tags"), and its id.
    fn tag(&self, org: &str, set: &str, name: &str) -> String {
        let answer = self.post(
            &format!("/v1/orgs/{org}/{set}"),
            json!({ "name": name, "description": format!("What {name} means.") }),
        );
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        text(&answer.body["id"])
    }

    /// Adds Jane Doe to `org`'s leads, and her id.
    fn lead(&self, org: &str) -> String {
        let answer = self.post(
            &format!("/v1/orgs/{org}/leads"),
            json!({ "text": JANE_DOE }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        text(&answer.body["leads"][0]["id"])
    }

    /// Follows the company at `page` in `org`, and its id.
    fn company(&self, org: &str, page: &str) -> String {
        let answer = self.post(
            &format!("/v1/orgs/{org}/companies"),
            json!({ "page": page }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        text(&answer.body["company"]["id"])
    }
}

/// The names of a list of tags.
fn names(tags: &Value) -> Vec<String> {
    tags.as_array()
        .expect("a list of tags")
        .iter()
        .map(|tag| text(&tag["name"]))
        .collect()
}

/// A list of ids, sorted, to compare whatever order it came in.
fn sorted(ids: &Value) -> Vec<String> {
    let mut sorted: Vec<String> = ids
        .as_array()
        .expect("a list of ids")
        .iter()
        .map(text)
        .collect();
    sorted.sort();
    sorted
}

// --- The sets -------------------------------------------------------------------------------

fn adds_changes_and_removes_each_sets_tags_apart(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead_tag = test.by(&jane).tag(&org, "lead-tags", "Decision maker");
    test.by(&jane).tag(&org, "company-tags", "Hiring");
    test.by(&jane).tag(&org, "company-tags", "Decision maker");

    let changed = test.by(&jane).put(
        &format!("/v1/orgs/{org}/lead-tags/{lead_tag}"),
        json!({ "name": " Champion ", "description": "Pushes for us inside." }),
    );
    let leads = test.by(&jane).get(&format!("/v1/orgs/{org}/lead-tags"));
    let companies = test.by(&jane).get(&format!("/v1/orgs/{org}/company-tags"));
    let activities = test.by(&jane).get(&format!("/v1/orgs/{org}/tags"));

    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["name"], "Champion");
    assert_eq!(changed.body["createdBy"], json!(jane.id));
    assert_eq!(names(&leads.body["tags"]), ["Champion"]);
    assert_eq!(
        names(&companies.body["tags"]),
        ["Hiring", "Decision maker"],
        "a name may be in both sets"
    );
    assert!(
        names(&activities.body["tags"]).is_empty(),
        "apart from activities'"
    );

    let removed = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/lead-tags/{lead_tag}"));
    let again = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/lead-tags/{lead_tag}"));
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{removed:?}");
    assert_eq!(again.status, StatusCode::NOT_FOUND);
}

fn refuses_a_tag_named_twice_or_badly(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let path = format!("/v1/orgs/{org}/lead-tags");
    let first = test.by(&jane).tag(&org, "lead-tags", "Decision maker");
    test.by(&jane).tag(&org, "lead-tags", "Champion");

    let twice = test.by(&jane).post(
        &path,
        json!({ "name": "decision MAKER", "description": "x" }),
    );
    let renamed_onto = test.by(&jane).put(
        &format!("{path}/{first}"),
        json!({ "name": "Champion", "description": "x" }),
    );
    let blank = test
        .by(&jane)
        .post(&path, json!({ "name": "Blank", "description": " " }));
    let long = test
        .by(&jane)
        .post(&path, json!({ "name": "x".repeat(41), "description": "x" }));
    let nothing = test.by(&jane).put(
        &format!("{path}/nothing"),
        json!({ "name": "New", "description": "x" }),
    );

    assert_eq!(twice.status, StatusCode::CONFLICT);
    assert_eq!(renamed_onto.status, StatusCode::CONFLICT);
    assert_eq!(blank.status, StatusCode::BAD_REQUEST);
    assert!(
        text(&blank.body["error"]).contains("what a lead must be"),
        "{blank:?}"
    );
    assert_eq!(long.status, StatusCode::BAD_REQUEST);
    assert_eq!(nothing.status, StatusCode::NOT_FOUND);
}

// --- Tagging --------------------------------------------------------------------------------

fn tags_a_lead_with_the_orgs_lead_tags_only(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).lead(&org);
    let champion = test.by(&jane).tag(&org, "lead-tags", "Champion");
    let buyer = test.by(&jane).tag(&org, "lead-tags", "Buyer");
    let hiring = test.by(&jane).tag(&org, "company-tags", "Hiring");
    let path = format!("/v1/orgs/{org}/leads/{lead}/tags");

    let tagged = test
        .by(&jane)
        .put(&path, json!({ "tagIds": [champion, buyer] }));
    let a_companys = test.by(&jane).put(&path, json!({ "tagIds": [hiring] }));
    let nobody = test.by(&jane).put(
        &format!("/v1/orgs/{org}/leads/nobody/tags"),
        json!({ "tagIds": [] }),
    );

    assert_eq!(tagged.status, StatusCode::OK, "{tagged:?}");
    assert_eq!(
        sorted(&tagged.body["tagIds"]),
        sorted(&json!([champion, buyer]))
    );
    assert_eq!(
        a_companys.status,
        StatusCode::BAD_REQUEST,
        "a company's tag"
    );
    assert_eq!(nobody.status, StatusCode::NOT_FOUND);

    // A tag removed comes off; the list and the page read the tags too.
    test.by(&jane)
        .delete(&format!("/v1/orgs/{org}/lead-tags/{buyer}"));
    let page = test.by(&jane).get(&format!("/v1/orgs/{org}/leads"));
    assert_eq!(page.body["leads"][0]["tagIds"], json!([champion]));
    let cleared = test.by(&jane).put(&path, json!({ "tagIds": [] }));
    assert_eq!(cleared.body["tagIds"], json!([]));
}

fn tags_a_company_with_the_orgs_company_tags_only(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let company = test.by(&jane).company(&org, NEUODEV);
    let hiring = test.by(&jane).tag(&org, "company-tags", "Hiring");
    let champion = test.by(&jane).tag(&org, "lead-tags", "Champion");
    let path = format!("/v1/orgs/{org}/companies/{company}/tags");

    let tagged = test.by(&jane).put(&path, json!({ "tagIds": [hiring] }));
    let a_leads = test.by(&jane).put(&path, json!({ "tagIds": [champion] }));
    let nothing = test.by(&jane).put(
        &format!("/v1/orgs/{org}/companies/nothing/tags"),
        json!({ "tagIds": [] }),
    );

    assert_eq!(tagged.status, StatusCode::OK, "{tagged:?}");
    assert_eq!(tagged.body["tagIds"], json!([hiring]));
    assert_eq!(a_leads.status, StatusCode::BAD_REQUEST, "a lead's tag");
    assert_eq!(nothing.status, StatusCode::NOT_FOUND);
    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/companies"));
    assert_eq!(listed.body["companies"][0]["tagIds"], json!([hiring]));
}

fn reads_a_leads_company_tags_once_each(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).lead(&org);
    let hiring = test.by(&jane).tag(&org, "company-tags", "Hiring");
    let fintech = test.by(&jane).tag(&org, "company-tags", "Fintech");
    // Follows the company at `page`, tags it and links the lead to it; its id.
    let employ = |page: &str, tags: Value| {
        let company = test.by(&jane).company(&org, page);
        test.by(&jane).put(
            &format!("/v1/orgs/{org}/companies/{company}/tags"),
            json!({ "tagIds": tags }),
        );
        test.by(&jane).post(
            &format!("/v1/orgs/{org}/companies/{company}/leads"),
            json!({ "leads": [lead] }),
        );
        company
    };
    let neuodev = employ(NEUODEV, json!([hiring]));
    employ(GLOBEX, json!([hiring, fintech]));

    let all = test.by(&jane).get(&format!("/v1/orgs/{org}/leads/all"));
    let employees = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/companies/{neuodev}/leads"));

    let expected = sorted(&json!([hiring, fintech]));
    assert_eq!(
        sorted(&all.body["leads"][0]["companyTagIds"]),
        expected,
        "each tag once, from either company"
    );
    assert_eq!(
        sorted(&employees.body["leads"][0]["companyTagIds"]),
        expected,
        "a company's leads read them too"
    );
}

// --- Who may --------------------------------------------------------------------------------

fn keeps_each_orgs_tags_apart(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let other = test.by(&omar).org("Globex");
    let theirs = test.by(&omar).tag(&other, "lead-tags", "Champion");
    let lead = test.by(&jane).lead(&org);

    let listed = test.by(&omar).get(&format!("/v1/orgs/{org}/lead-tags"));
    let across = test.by(&jane).put(
        &format!("/v1/orgs/{org}/leads/{lead}/tags"),
        json!({ "tagIds": [theirs] }),
    );
    let changed = test.by(&jane).put(
        &format!("/v1/orgs/{other}/lead-tags/{theirs}"),
        json!({ "name": "Mine", "description": "x" }),
    );

    assert_eq!(listed.status, StatusCode::NOT_FOUND);
    assert_eq!(across.status, StatusCode::BAD_REQUEST, "another org's tag");
    assert_eq!(changed.status, StatusCode::NOT_FOUND);
}

fn main() {
    support::people::run(
        2,
        &tests![
            adds_changes_and_removes_each_sets_tags_apart,
            refuses_a_tag_named_twice_or_badly,
            tags_a_lead_with_the_orgs_lead_tags_only,
            tags_a_company_with_the_orgs_company_tags_only,
            reads_a_leads_company_tags_once_each,
            keeps_each_orgs_tags_apart,
        ],
    );
}
