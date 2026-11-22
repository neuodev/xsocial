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
const OMAR_KAMAL: &str = "https://www.linkedin.com/in/omar-kamal";

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Tagging {
    fn tag(&self, org: &str, set: &str, name: &str) -> String;
    fn lead(&self, org: &str) -> String;
    fn company(&self, org: &str, page: &str) -> String;
    fn employ(&self, org: &str, company: &str, lead: &str);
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

    /// Follows the company at the LinkedIn `page` in `org`, and its id.
    fn company(&self, org: &str, page: &str) -> String {
        let answer = self.post(
            &format!("/v1/orgs/{org}/companies"),
            json!({ "page": page }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        text(&answer.body["company"]["id"])
    }

    /// Links `org`'s lead `lead` to its company `company`, as working there.
    fn employ(&self, org: &str, company: &str, lead: &str) {
        let answer = self.post(
            &format!("/v1/orgs/{org}/companies/{company}/leads"),
            json!({ "leads": [lead] }),
        );
        assert_eq!(answer.body["linked"], 1, "{answer:?}");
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
    let mut ids: Vec<String> = tagged.body["tagIds"]
        .as_array()
        .expect("its tags")
        .iter()
        .map(text)
        .collect();
    ids.sort();
    let mut expected = vec![champion.clone(), buyer.clone()];
    expected.sort();
    assert_eq!(ids, expected);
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

/// Many leads retagged in one call: a tag added to two, one of which had it already, kept once;
/// another taken off; then every tag set whole; the ids that are no lead of the org's named
/// back; and each change that won't do refused.
fn retags_many_leads_at_once(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let added = test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads"),
        json!({ "text": format!("{JANE_DOE} {OMAR_KAMAL}") }),
    );
    let leads: Vec<String> = added.body["leads"]
        .as_array()
        .expect("the leads added")
        .iter()
        .map(|lead| text(&lead["id"]))
        .collect();
    let champion = test.by(&jane).tag(&org, "lead-tags", "Champion");
    let buyer = test.by(&jane).tag(&org, "lead-tags", "Buyer");
    let hiring = test.by(&jane).tag(&org, "company-tags", "Hiring");
    let first = leads.first().expect("Jane").clone();
    test.by(&jane).put(
        &format!("/v1/orgs/{org}/leads/{first}/tags"),
        json!({ "tagIds": [champion, buyer] }),
    );
    let retag = |body: Value| {
        test.by(&jane)
            .post(&format!("/v1/orgs/{org}/leads/tags"), body)
    };
    // Each lead's tags, sorted, in the order of `leads`.
    let tags_of = || -> Vec<Vec<String>> {
        let page = test.by(&jane).get(&format!("/v1/orgs/{org}/leads"));
        let listed = page.body["leads"].as_array().expect("the leads").clone();
        leads
            .iter()
            .map(|id| {
                let lead = listed
                    .iter()
                    .find(|lead| &text(&lead["id"]) == id)
                    .expect("each lead listed");
                let mut ids: Vec<String> = lead["tagIds"]
                    .as_array()
                    .expect("its tags")
                    .iter()
                    .map(text)
                    .collect();
                ids.sort();
                ids
            })
            .collect()
    };
    let sorted = |ids: &[&String]| {
        let mut ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        ids.sort();
        ids
    };

    let mut ids = leads.clone();
    ids.push("gone".to_string());
    let both = retag(json!({ "ids": ids, "add": [champion], "remove": [buyer] }));
    assert_eq!(both.status, StatusCode::OK, "{both:?}");
    assert_eq!(both.body, json!({ "tagged": 2, "missing": ["gone"] }));
    assert_eq!(tags_of(), [sorted(&[&champion]), sorted(&[&champion])]);

    let set = retag(json!({ "ids": [first], "set": [buyer] }));
    assert_eq!(set.body["tagged"], 1, "{set:?}");
    assert_eq!(tags_of(), [sorted(&[&buyer]), sorted(&[&champion])]);

    let refusals = [
        json!({ "ids": leads, "set": [buyer], "add": [champion] }),
        json!({ "ids": leads }),
        json!({ "ids": leads, "add": [champion], "remove": [champion] }),
        json!({ "ids": leads, "add": [hiring] }),
        json!({ "ids": [], "add": [champion] }),
    ];
    for body in refusals {
        let refused = retag(body.clone());
        assert_eq!(
            refused.status,
            StatusCode::BAD_REQUEST,
            "{body}: {refused:?}"
        );
    }
    assert_eq!(tags_of(), [sorted(&[&buyer]), sorted(&[&champion])]);
}

/// Many companies retagged in one call, as leads are.
fn retags_many_companies_at_once(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let neuodev = test.by(&jane).company(&org, NEUODEV);
    let globex = test.by(&jane).company(&org, GLOBEX);
    let hiring = test.by(&jane).tag(&org, "company-tags", "Hiring");

    let retagged = test.by(&jane).post(
        &format!("/v1/orgs/{org}/companies/tags"),
        json!({ "ids": [neuodev, globex], "add": [hiring] }),
    );

    assert_eq!(
        retagged.body,
        json!({ "tagged": 2, "missing": [] }),
        "{retagged:?}"
    );
    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/companies"));
    for company in listed.body["companies"].as_array().expect("the companies") {
        assert_eq!(company["tagIds"], json!([hiring]));
    }
}

/// A lead carries its companies' tags, each once: Jane works at Neuodev (Hiring, Customer) and
/// at Globex (Hiring), so she has Hiring and Customer, read alike from the org's leads and from
/// a company's.
fn gives_a_lead_its_companies_tags_each_once(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).lead(&org);
    let neuodev = test.by(&jane).company(&org, NEUODEV);
    let globex = test.by(&jane).company(&org, GLOBEX);
    let hiring = test.by(&jane).tag(&org, "company-tags", "Hiring");
    let customer = test.by(&jane).tag(&org, "company-tags", "Customer");
    let untagged = test.by(&jane).get(&format!("/v1/orgs/{org}/leads"));
    test.by(&jane).employ(&org, &neuodev, &lead);
    test.by(&jane).employ(&org, &globex, &lead);
    test.by(&jane).put(
        &format!("/v1/orgs/{org}/companies/{neuodev}/tags"),
        json!({ "tagIds": [hiring, customer] }),
    );
    test.by(&jane).put(
        &format!("/v1/orgs/{org}/companies/{globex}/tags"),
        json!({ "tagIds": [hiring] }),
    );

    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/leads"));
    let employed = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/companies/{globex}/leads"));

    assert_eq!(untagged.body["leads"][0]["companyTagIds"], json!([]));
    let mut expected = vec![hiring, customer];
    expected.sort();
    for (place, answer) in [("the org's leads", &listed), ("a company's", &employed)] {
        let mut ids: Vec<String> = answer.body["leads"][0]["companyTagIds"]
            .as_array()
            .unwrap_or_else(|| panic!("{place}: its company tags, {answer:?}"))
            .iter()
            .map(text)
            .collect();
        ids.sort();
        assert_eq!(ids, expected, "{place}");
    }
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
            gives_a_lead_its_companies_tags_each_once,
            retags_many_leads_at_once,
            retags_many_companies_at_once,
            keeps_each_orgs_tags_apart,
        ],
    );
}
