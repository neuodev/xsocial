//! The routes on an org's companies and the leads who work at each (src/companies.rs), called
//! over HTTP on the real build (packages/testing): what each does, who may do it, and every
//! refusal.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Test, text};

const NEUODEV: &str = "https://www.linkedin.com/company/neuodev";
const JANE_DOE: &str = "https://www.linkedin.com/in/jane-doe";
const OMAR: &str = "https://www.linkedin.com/in/omar-k";

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Following {
    fn follow(&self, org: &str, page: &str) -> Value;
    fn add_leads(&self, org: &str, text: &str) -> Vec<String>;
    fn companies(&self, org: &str, query: &str) -> (Vec<String>, Value);
}

impl Following for As<'_> {
    /// Follows the company of `page` in `org`, and what adding answered.
    fn follow(&self, org: &str, page: &str) -> Value {
        let answer = self.post(
            &format!("/v1/orgs/{org}/companies"),
            json!({ "page": page }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    }

    /// Adds `text` to `org`'s leads, and their ids.
    fn add_leads(&self, org: &str, text: &str) -> Vec<String> {
        let answer = self.post(&format!("/v1/orgs/{org}/leads"), json!({ "text": text }));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        ids(&answer.body["leads"])
    }

    /// The pages of a page of `org`'s companies, asked with `query` ("?limit=2").
    fn companies(&self, org: &str, query: &str) -> (Vec<String>, Value) {
        let answer = self.get(&format!("/v1/orgs/{org}/companies{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        let pages = answer.body["companies"]
            .as_array()
            .expect("a list of companies")
            .iter()
            .map(|company| text(&company["linkedinUrl"]))
            .collect();
        (pages, answer.body)
    }
}

/// The ids of a list.
fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|item| text(&item["id"]))
        .collect()
}

fn page(slug: &str) -> String {
    format!("https://www.linkedin.com/company/{slug}")
}

// --- Companies ------------------------------------------------------------------------------

fn follows_a_company_from_any_of_its_pages_once(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let path = format!("/v1/orgs/{org}/companies");

    let first = test.by(&jane).post(
        &path,
        json!({ "page": "linkedin.com/company/NeuoDev/people/", "name": " Neuodev ",
                "logoUrl": "" }),
    );
    let again = test.by(&jane).follow(&org, NEUODEV);
    let person = test.by(&jane).post(&path, json!({ "page": JANE_DOE }));

    let company = &first.body["company"];
    assert_eq!(first.body["added"], true, "{first:?}");
    assert_eq!(company["linkedinUrl"], NEUODEV);
    assert_eq!(company["name"], "Neuodev");
    assert_eq!(company["logoUrl"], Value::Null, "a blank one is none");
    assert_eq!(company["assigneeId"], json!(jane.id), "whoever added it");
    assert_eq!(company["lookedUpAt"], Value::Null);
    assert_eq!(company["leadCount"], 0);
    assert_eq!(again["added"], false);
    assert_eq!(again["company"]["id"], company["id"]);
    assert_eq!(person.status, StatusCode::BAD_REQUEST);
}

fn fills_in_what_harvestapi_told_and_keeps_its_item(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let id = text(&test.by(&jane).follow(&org, &page("1035"))["company"]["id"]);
    let details = format!("/v1/orgs/{org}/companies/{id}/details");
    let raw = format!("/v1/orgs/{org}/companies/{id}/raw");
    let before = test.by(&jane).get(&raw);

    let item = json!({ "id": "1035", "universalName": "microsoft", "name": "Microsoft",
                       "fundingData": { "numFundingRounds": 3 } });
    let told = test.by(&jane).put(
        &details,
        json!({
            "details": { "linkedinId": "1035", "name": " Microsoft ", "tagline": "  ",
                         "industries": ["Software Development", " "], "employeeCount": 228000,
                         "employeeRange": "10001+", "foundedYear": 1975 },
            "raw": item,
            "costUsd": 0.004,
        }),
    );
    let kept = test.by(&jane).get(&raw);
    let partly = test.by(&jane).put(
        &details,
        json!({ "details": { "followerCount": 25 }, "raw": { "id": "1035" } }),
    );
    let latest = test.by(&jane).get(&raw);
    let unknown = test
        .by(&jane)
        .put(&details, json!({ "details": { "nope": 1 }, "raw": {} }));
    let without_item = test.by(&jane).put(&details, json!({ "details": {} }));
    let negative = test.by(&jane).put(
        &details,
        json!({ "details": {}, "raw": {}, "costUsd": -0.004 }),
    );
    let usage = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/analytics/usage?since=0"));
    let nothing = test.by(&jane).put(
        &format!("/v1/orgs/{org}/companies/nothing/details"),
        json!({ "details": {}, "raw": {} }),
    );

    assert_eq!(before.status, StatusCode::OK, "{before:?}");
    assert_eq!(before.body, Value::Null, "none before its first look-up");
    assert_eq!(told.status, StatusCode::OK, "{told:?}");
    assert_eq!(kept.body, item, "the item, as received");
    assert_eq!(latest.body, json!({ "id": "1035" }), "the latest look-up's");
    assert_eq!(told.body["name"], "Microsoft");
    assert_eq!(told.body["tagline"], Value::Null);
    assert_eq!(told.body["industries"], json!(["Software Development"]));
    assert_eq!(told.body["employeeCount"], 228000);
    assert!(told.body["lookedUpAt"].is_number());
    assert_eq!(
        partly.body["name"], "Microsoft",
        "what it doesn't give stays"
    );
    assert_eq!(partly.body["followerCount"], 25);
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);
    assert_eq!(without_item.status, StatusCode::BAD_REQUEST);
    assert_eq!(negative.status, StatusCode::BAD_REQUEST);
    assert_eq!(nothing.status, StatusCode::NOT_FOUND);
    assert_eq!(usage.status, StatusCode::OK, "{usage:?}");
    let lookups = usage.body["lookups"].as_array().unwrap();
    assert_eq!(
        lookups.len(),
        1,
        "the one look-up that said its cost: {lookups:?}"
    );
    assert_eq!(lookups[0]["costUsd"], 0.004);
    assert_eq!(lookups[0]["memberId"], json!(jane.id));
    assert_eq!(lookups[0]["linkedinUrl"], json!(page("1035")));
}

fn finds_a_company_by_any_page_or_its_numeric_id(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let id = text(&test.by(&jane).follow(&org, &page("microsoft"))["company"]["id"]);
    test.by(&jane).put(
        &format!("/v1/orgs/{org}/companies/{id}/details"),
        json!({ "details": { "linkedinId": "1035" }, "raw": { "id": "1035" } }),
    );
    let find = |profile: &str| {
        let answer = test
            .by(&jane)
            .get(&format!("/v1/orgs/{org}/companies/find?profile={profile}"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["company"]["id"].clone()
    };

    assert_eq!(find("linkedin.com/company/Microsoft/posts/"), json!(id));
    assert_eq!(find("https://www.linkedin.com/company/1035"), json!(id));
    assert_eq!(find("linkedin.com/company/apple"), Value::Null);
    assert_eq!(find("linkedin.com/in/jane-doe"), Value::Null);
    let again = test.by(&jane).follow(&org, "linkedin.com/company/1035");
    assert_eq!(again["added"], false, "the same company, by its id");
}

fn pages_through_the_companies_latest_first_and_searches_them(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    test.by(&omar).join(&code);
    for slug in ["a", "b", "c"] {
        test.by(&jane).follow(&org, &page(slug));
    }
    test.by(&omar).follow(&org, &page("acme-cloud"));

    let (first, body) = test.by(&jane).companies(&org, "?limit=2");
    let next = text(&body["next"]);
    let (second, last) = test
        .by(&jane)
        .companies(&org, &format!("?limit=2&from={next}"));
    let (searched, _) = test.by(&jane).companies(&org, "?search=ACME%20cloud");
    let (omars, _) = test
        .by(&jane)
        .companies(&org, &format!("?assignee={}", omar.id));
    let (no_ones, _) = test.by(&jane).companies(&org, "?assignee=none");
    let (omars_own, _) = test.by(&omar).companies(&org, "?assignee=me");

    assert_eq!(first, [page("acme-cloud"), page("c")]);
    assert_eq!(body["total"], 4);
    assert_eq!(second, [page("b"), page("a")]);
    assert_eq!(last["next"], Value::Null);
    assert_eq!(searched, [page("acme-cloud")]);
    assert_eq!(omars, [page("acme-cloud")]);
    assert_eq!(omars_own, [page("acme-cloud")], "the user's own");
    assert!(no_ones.is_empty());
}

fn assigns_a_company_to_a_member_or_no_one(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    test.by(&omar).join(&code);
    let id = text(&test.by(&jane).follow(&org, NEUODEV)["company"]["id"]);
    let assignee = format!("/v1/orgs/{org}/companies/{id}/assignee");

    let to_omar = test
        .by(&jane)
        .put(&assignee, json!({ "assigneeId": omar.id }));
    let outside = test
        .by(&omar)
        .put(&assignee, json!({ "assigneeId": "someone-else" }));
    let to_no_one = test.by(&omar).put(&assignee, json!({ "assigneeId": null }));

    assert_eq!(to_omar.body["assigneeId"], json!(omar.id), "{to_omar:?}");
    assert_eq!(outside.status, StatusCode::BAD_REQUEST);
    assert_eq!(to_no_one.body["assigneeId"], Value::Null);

    // A member who leaves the org lets their companies go.
    test.by(&jane)
        .put(&assignee, json!({ "assigneeId": omar.id }));
    let removed = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/members/{}", omar.id));
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{removed:?}");
    let company = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/companies/{id}"));
    assert_eq!(company.body["assigneeId"], Value::Null);
}

fn removes_a_company_its_item_and_its_links_but_not_its_leads(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let id = text(&test.by(&jane).follow(&org, NEUODEV)["company"]["id"]);
    test.by(&jane).put(
        &format!("/v1/orgs/{org}/companies/{id}/details"),
        json!({ "details": {}, "raw": { "id": "76543210" } }),
    );
    let lead = test.by(&jane).add_leads(&org, JANE_DOE);
    let lead = lead.first().expect("a lead");
    test.by(&jane).post(
        &format!("/v1/orgs/{org}/companies/{id}/leads"),
        json!({ "leads": [lead] }),
    );

    let removed = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/companies/{id}"));
    let again = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/companies/{id}"));

    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{removed:?}");
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    let raw = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/companies/{id}/raw"));
    assert_eq!(raw.status, StatusCode::NOT_FOUND, "its item goes with it");
    let shown = test.by(&jane).get(&format!("/v1/orgs/{org}/leads/{lead}"));
    assert_eq!(shown.status, StatusCode::OK, "the lead stays");
    let companies = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads/{lead}/companies"));
    assert_eq!(companies.body["companies"], json!([]));
}

// --- Its leads ------------------------------------------------------------------------------

fn links_leads_to_a_company_from_either_side(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let neuodev = text(&test.by(&jane).follow(&org, NEUODEV)["company"]["id"]);
    let globex = text(&test.by(&jane).follow(&org, &page("globex"))["company"]["id"]);
    let leads = test
        .by(&jane)
        .add_leads(&org, &format!("{JANE_DOE} {OMAR}"));
    let link = |company: &str, named: Value| {
        test.by(&jane).post(
            &format!("/v1/orgs/{org}/companies/{company}/leads"),
            json!({ "leads": named }),
        )
    };

    let linked = link(
        &neuodev,
        json!(["linkedin.com/in/Jane-Doe", leads[1], "nobody"]),
    );
    let again = link(&neuodev, json!([JANE_DOE]));
    let elsewhere = link(&globex, json!([JANE_DOE]));
    let nowhere = link("nothing", json!([JANE_DOE]));

    assert_eq!(linked.body["linked"], 2, "{linked:?}");
    assert_eq!(again.body["linked"], 0, "linked already");
    assert_eq!(elsewhere.body["linked"], 1, "a lead may work at two");
    assert_eq!(nowhere.status, StatusCode::NOT_FOUND);
    let shown = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/companies/{neuodev}"));
    assert_eq!(shown.body["leadCount"], 2);
    let of_jane = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads/{}/companies", leads[0]));
    assert_eq!(ids(&of_jane.body["companies"]), [neuodev, globex]);
}

fn pages_through_a_companys_leads_and_unlinks_them(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let id = text(&test.by(&jane).follow(&org, NEUODEV)["company"]["id"]);
    let profiles: Vec<String> = ["a", "b", "c"]
        .iter()
        .map(|slug| format!("https://www.linkedin.com/in/{slug}"))
        .collect();
    for profile in &profiles {
        test.by(&jane).add_leads(&org, profile);
        test.by(&jane).post(
            &format!("/v1/orgs/{org}/companies/{id}/leads"),
            json!({ "leads": [profile] }),
        );
    }
    let leads = format!("/v1/orgs/{org}/companies/{id}/leads");
    let urls = |body: &Value| -> Vec<String> {
        body["leads"]
            .as_array()
            .expect("a list of leads")
            .iter()
            .map(|lead| text(&lead["linkedinUrl"]))
            .collect()
    };

    let first = test.by(&jane).get(&format!("{leads}?limit=2"));
    let next = text(&first.body["next"]);
    let second = test.by(&jane).get(&format!("{leads}?limit=2&from={next}"));
    let unlinked = test.by(&jane).post(
        &format!("{leads}/remove"),
        json!({ "leads": [profiles[0], "nobody"] }),
    );
    test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads/remove"),
        json!({ "leads": [profiles[1]] }),
    );
    let after = test.by(&jane).get(&leads);

    assert_eq!(urls(&first.body), profiles[..2]);
    assert_eq!(first.body["total"], 3);
    assert_eq!(urls(&second.body), profiles[2..]);
    assert_eq!(unlinked.body["unlinked"], 1, "{unlinked:?}");
    assert_eq!(
        urls(&after.body),
        profiles[2..],
        "a removed lead is not shown"
    );
    assert_eq!(after.body["total"], 1);
}

// --- Who may --------------------------------------------------------------------------------

fn hides_an_orgs_companies_from_those_outside_it(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let id = text(&test.by(&jane).follow(&org, NEUODEV)["company"]["id"]);
    let other = test.by(&omar).org("Globex");

    let listed = test.by(&omar).get(&format!("/v1/orgs/{org}/companies"));
    let shown = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/companies/{id}"));
    let across = test
        .by(&omar)
        .get(&format!("/v1/orgs/{other}/companies/{id}"));
    let (theirs, _) = test.by(&omar).companies(&other, "");

    assert_eq!(listed.status, StatusCode::NOT_FOUND);
    assert_eq!(shown.status, StatusCode::NOT_FOUND);
    assert_eq!(
        across.status,
        StatusCode::NOT_FOUND,
        "another org's company"
    );
    assert!(theirs.is_empty());
}

fn main() {
    support::people::run(
        2,
        &tests![
            follows_a_company_from_any_of_its_pages_once,
            fills_in_what_harvestapi_told_and_keeps_its_item,
            finds_a_company_by_any_page_or_its_numeric_id,
            pages_through_the_companies_latest_first_and_searches_them,
            assigns_a_company_to_a_member_or_no_one,
            removes_a_company_its_item_and_its_links_but_not_its_leads,
            links_leads_to_a_company_from_either_side,
            pages_through_a_companys_leads_and_unlinks_them,
            hides_an_orgs_companies_from_those_outside_it,
        ],
    );
}
