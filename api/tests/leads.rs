//! The routes on an org's leads, blacklist, tags and notes (src/leads.rs, src/tags.rs,
//! src/notes.rs), called over HTTP on the real build (packages/testing): what each does, who may do
//! it, and every refusal.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use support::Answer;
use support::people::{As, Test, text};

const JANE_DOE: &str = "https://www.linkedin.com/in/jane-doe";
const OMAR: &str = "https://www.linkedin.com/in/omar-k";

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Leading {
    fn add(&self, org: &str, text: &str) -> Value;
    fn page(&self, org: &str, query: &str) -> (Vec<String>, Value);
}

impl Leading for As<'_> {
    /// Adds `text` to `org`'s leads, and what adding answered.
    fn add(&self, org: &str, text: &str) -> Value {
        let answer = self.post(&format!("/v1/orgs/{org}/leads"), json!({ "text": text }));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    }

    /// The profiles of a page of `org`'s leads, asked with `query` ("?limit=2").
    fn page(&self, org: &str, query: &str) -> (Vec<String>, Value) {
        let answer = self.get(&format!("/v1/orgs/{org}/leads{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        (urls(&answer.body["leads"]), answer.body)
    }
}

/// The profiles of a list of leads.
fn urls(leads: &Value) -> Vec<String> {
    leads
        .as_array()
        .expect("a list of leads")
        .iter()
        .map(|lead| text(&lead["linkedinUrl"]))
        .collect()
}

fn names(tags: &Value) -> Vec<String> {
    tags.as_array()
        .expect("a list of tags")
        .iter()
        .map(|tag| text(&tag["name"]))
        .collect()
}

// --- Leads ----------------------------------------------------------------------------------

fn adds_leads_owned_by_whoever_adds_them(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");

    let added = test.by(&jane).add(
        &org,
        "linkedin.com/in/Jane-Doe?utm_source=share, not-a-profile\nhttps://www.linkedin.com/in/omar-k/",
    );

    assert_eq!(urls(&added["leads"]), [JANE_DOE, OMAR]);
    assert_eq!(added["leads"][0]["ownerId"], json!(jane.id));
    assert_eq!(added["leads"][0]["removedAt"], Value::Null);
    assert_eq!(added["rejected"], json!(["not-a-profile"]));
    assert_eq!(added["blacklisted"], json!([]));
}

fn adds_a_profile_once_and_brings_a_removed_one_back(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    test.by(&omar).join(&code);

    let first = test.by(&jane).add(&org, JANE_DOE)["leads"][0].clone();
    let again = test.by(&omar).add(&org, "linkedin.com/in/jane-doe")["leads"][0].clone();
    assert_eq!(again["id"], first["id"]);
    assert_eq!(again["ownerId"], json!(jane.id), "its owner stays");

    let removed = test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads/remove"),
        json!({ "leads": [JANE_DOE] }),
    );
    assert_eq!(removed.body["removed"], 1);
    let back = test.by(&jane).add(&org, JANE_DOE)["leads"][0].clone();

    assert_eq!(back["id"], first["id"]);
    assert_eq!(back["removedAt"], Value::Null);
}

fn fills_in_what_the_page_showed_without_overwriting_it(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let path = format!("/v1/orgs/{org}/leads");
    let seen = |name: &str| {
        json!({
            "text": JANE_DOE,
            "details": [{ "profile": "linkedin.com/in/jane-doe", "name": name,
                          "headline": " CTO at Acme ", "location": "", "pictureUrl": null }],
        })
    };

    let added = test.by(&jane).post(&path, seen("Jane Doe")).body;
    let again = test.by(&jane).post(&path, seen("Someone Else")).body;

    let lead = &added["leads"][0];
    assert_eq!(
        (&lead["name"], &lead["headline"], &lead["location"]),
        (&json!("Jane Doe"), &json!("CTO at Acme"), &Value::Null)
    );
    assert_eq!(again["leads"][0]["name"], "Jane Doe", "what is known stays");
}

fn pages_through_the_leads_oldest_first(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    for slug in ["a", "b", "c", "d", "e"] {
        test.by(&jane).add(&org, &format!("linkedin.com/in/{slug}"));
    }
    let profile = |slug: &str| format!("https://www.linkedin.com/in/{slug}");

    let (first, page) = test.by(&jane).page(&org, "?limit=2");
    let next = text(&page["next"]);
    let (second, _) = test.by(&jane).page(&org, &format!("?limit=2&from={next}"));
    let (unknown, _) = test.by(&jane).page(&org, "?from=nobody");

    assert_eq!(first, [profile("a"), profile("b")]);
    assert_eq!(page["total"], 5);
    assert_eq!(second, [profile("c"), profile("d")]);
    assert!(unknown.is_empty());
    let (all, last) = test.by(&jane).page(&org, "");
    assert_eq!((all.len(), &last["next"]), (5, &Value::Null));
    let bad = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads?limit=101"));
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

fn lists_every_lead_on_the_list_at_once(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    for slug in ["a", "b", "c"] {
        test.by(&jane).add(&org, &format!("linkedin.com/in/{slug}"));
    }
    test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads/remove"),
        json!({ "leads": ["https://www.linkedin.com/in/b"] }),
    );

    let all = test.by(&jane).get(&format!("/v1/orgs/{org}/leads/all"));

    assert_eq!(all.status, StatusCode::OK, "{all:?}");
    assert_eq!(
        urls(&all.body["leads"]),
        [
            "https://www.linkedin.com/in/a",
            "https://www.linkedin.com/in/c"
        ]
    );
}

fn searches_the_leads_for_every_word(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads"),
        json!({
            "text": format!("{JANE_DOE} {OMAR}"),
            "details": [
                { "profile": JANE_DOE, "name": "Jane Doe", "headline": "CTO at Acme" },
                { "profile": OMAR, "name": "Omar K", "headline": "Designer at Acme" },
            ],
        }),
    );

    let (acme, page) = test.by(&jane).page(&org, "?search=acme");
    let (cto, _) = test.by(&jane).page(&org, "?search=ACME%20cto");
    let (by_link, _) = test.by(&jane).page(&org, "?search=omar-k");

    assert_eq!((acme.len(), &page["total"]), (2, &json!(2)));
    assert_eq!(cto, [JANE_DOE]);
    assert_eq!(by_link, [OMAR]);
}

fn finds_a_lead_by_any_form_of_its_profile(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let id = text(&test.by(&jane).add(&org, JANE_DOE)["leads"][0]["id"]);

    let found = test.by(&jane).get(&format!(
        "/v1/orgs/{org}/leads/find?profile=linkedin.com%2Fin%2FJane-Doe%2F"
    ));
    let missing = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads/find?profile=not-a-profile"));
    let one = test.by(&jane).get(&format!("/v1/orgs/{org}/leads/{id}"));

    assert_eq!(found.body["lead"]["id"], json!(id));
    assert_eq!(missing.body["lead"], Value::Null);
    assert_eq!(one.body["linkedinUrl"], JANE_DOE);
    let none = test.by(&jane).get(&format!("/v1/orgs/{org}/leads/nobody"));
    assert_eq!(none.status, StatusCode::NOT_FOUND);
}

fn lets_a_member_remove_their_own_leads_and_an_admin_anyones(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    test.by(&omar).join(&code);
    let janes = text(&test.by(&jane).add(&org, JANE_DOE)["leads"][0]["id"]);
    test.by(&omar).add(&org, OMAR);
    let remove = |by: &As, leads: Value| {
        by.post(
            &format!("/v1/orgs/{org}/leads/remove"),
            json!({ "leads": leads }),
        )
        .body["removed"]
            .clone()
    };

    assert_eq!(remove(&test.by(&omar), json!([janes])), 0, "not his");
    assert_eq!(remove(&test.by(&omar), json!([OMAR])), 1);
    test.by(&omar).add(&org, OMAR);
    assert_eq!(remove(&test.by(&jane), json!([janes, OMAR])), 2);
    assert!(test.by(&jane).page(&org, "").0.is_empty());
}

fn archives_leads_apart_until_unarchived_or_removed(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    test.by(&omar).join(&code);
    test.by(&jane).add(&org, JANE_DOE);
    test.by(&omar).add(&org, OMAR);
    let change = |by: &As, action: &str, leads: Value| {
        let answer = by.post(
            &format!("/v1/orgs/{org}/leads/{action}"),
            json!({ "leads": leads }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    };

    // A member archives only their own; one archived already is not counted again.
    assert_eq!(
        change(&test.by(&omar), "archive", json!([JANE_DOE]))["archived"],
        0
    );
    assert_eq!(
        change(&test.by(&jane), "archive", json!([JANE_DOE]))["archived"],
        1
    );
    assert_eq!(
        change(&test.by(&jane), "archive", json!([JANE_DOE]))["archived"],
        0
    );

    // Off the list and out of every lead the desktop reads, but listed apart and still found.
    assert_eq!(test.by(&jane).page(&org, "").0, [OMAR]);
    assert_eq!(test.by(&jane).page(&org, "?archived=true").0, [JANE_DOE]);
    let all = test.by(&jane).get(&format!("/v1/orgs/{org}/leads/all"));
    assert_eq!(urls(&all.body["leads"]), [OMAR]);
    let found = test.by(&jane).get(&format!(
        "/v1/orgs/{org}/leads/find?profile=linkedin.com%2Fin%2Fjane-doe"
    ));
    assert!(found.body["lead"]["archivedAt"].is_i64(), "{found:?}");

    // Added again (as the extension adds a profile visited), it stays archived.
    let again = test.by(&jane).add(&org, JANE_DOE)["leads"][0].clone();
    assert!(again["archivedAt"].is_i64(), "{again:?}");

    // Unarchived, it is back on the list.
    assert_eq!(
        change(&test.by(&jane), "unarchive", json!([JANE_DOE]))["unarchived"],
        1
    );
    assert_eq!(test.by(&jane).page(&org, "").0, [JANE_DOE, OMAR]);
    assert!(test.by(&jane).page(&org, "?archived=true").0.is_empty());

    // Removed while archived, it is gone; added again, it comes back unarchived.
    change(&test.by(&jane), "archive", json!([JANE_DOE]));
    assert_eq!(
        change(&test.by(&jane), "remove", json!([JANE_DOE]))["removed"],
        1
    );
    assert!(test.by(&jane).page(&org, "?archived=true").0.is_empty());
    let back = test.by(&jane).add(&org, JANE_DOE)["leads"][0].clone();
    assert_eq!(back["archivedAt"], Value::Null);

    let bad = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads?archived=yes"));
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

// --- Blacklist ------------------------------------------------------------------------------

fn blacklists_profiles_off_the_list_and_never_adds_them(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    test.by(&jane).add(&org, &format!("{JANE_DOE} {OMAR}"));
    let path = format!("/v1/orgs/{org}/blacklist");

    let blacklisted = test
        .by(&jane)
        .post(&path, json!({ "text": "linkedin.com/in/jane-doe, nope" }))
        .body;
    let added = test.by(&jane).add(&org, &format!("{JANE_DOE} {OMAR}"));

    assert_eq!(blacklisted["removedLeads"], 1);
    assert_eq!(blacklisted["rejected"], json!(["nope"]));
    assert_eq!(urls(&added["leads"]), [OMAR]);
    assert_eq!(added["blacklisted"], json!([JANE_DOE]));
    let list = test.by(&jane).get(&path).body;
    assert_eq!(list["blacklisted"][0]["linkedinUrl"], JANE_DOE);

    let taken_off = test
        .by(&jane)
        .delete(&format!("{path}?profile=linkedin.com%2Fin%2Fjane-doe"));
    assert_eq!(taken_off.status, StatusCode::NO_CONTENT);
    assert_eq!(
        urls(&test.by(&jane).add(&org, JANE_DOE)["leads"]),
        [JANE_DOE]
    );
    let again = test
        .by(&jane)
        .delete(&format!("{path}?profile=linkedin.com%2Fin%2Fjane-doe"));
    assert_eq!(again.status, StatusCode::NOT_FOUND);
}

// --- Tags -----------------------------------------------------------------------------------

fn adds_changes_ranks_and_removes_tags(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let path = format!("/v1/orgs/{org}/tags");
    let add = |name: &str| {
        test.by(&jane).post(
            &path,
            json!({ "name": name, "description": " A job they share. " }),
        )
    };

    let job = add(" Job post ");
    let funding = add("Funding");
    assert_eq!(job.status, StatusCode::CREATED);
    assert_eq!(
        (&job.body["name"], &job.body["description"]),
        (&json!("Job post"), &json!("A job they share."))
    );
    let (job, funding) = (text(&job.body["id"]), text(&funding.body["id"]));

    let renamed = test.by(&jane).put(
        &format!("{path}/{job}"),
        json!({ "name": "Hiring", "description": "A job." }),
    );
    assert_eq!(renamed.body["name"], "Hiring");

    let ranked = test.by(&jane).put(
        &format!("{path}/priority"),
        json!({ "ids": [funding, job] }),
    );
    assert_eq!(names(&ranked.body["tags"]), ["Hiring", "Funding"]);
    assert_eq!(ranked.body["tags"][0]["priority"], 1);
    assert_eq!(ranked.body["tags"][1]["priority"], 0);

    let unranked = test
        .by(&jane)
        .put(&format!("{path}/priority"), json!({ "ids": [] }));
    assert_eq!(unranked.body["tags"][0]["priority"], Value::Null);

    let removed = test.by(&jane).delete(&format!("{path}/{job}"));
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert_eq!(names(&test.by(&jane).get(&path).body["tags"]), ["Funding"]);
    let again = test.by(&jane).delete(&format!("{path}/{job}"));
    assert_eq!(again.status, StatusCode::NOT_FOUND);
}

fn refuses_a_tag_named_twice_or_badly(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let path = format!("/v1/orgs/{org}/tags");
    let add = |name: &str, description: &str| {
        test.by(&jane)
            .post(&path, json!({ "name": name, "description": description }))
    };
    let funding = text(&add("Funding", "A round.").body["id"]);
    add("Job post", "A job.");

    let twice = add("JOB POST", "Another.");
    assert_eq!(twice.status, StatusCode::CONFLICT);
    assert_eq!(twice.error(), "A tag named \"JOB POST\" exists already.");
    for (name, description) in [("", "x"), (&"x".repeat(41), "x"), ("Event", " ")] {
        let answer = add(name, description);
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{name:?}");
    }
    assert_eq!(add("", "x").error(), "A tag needs a name.");

    let clash = test.by(&jane).put(
        &format!("{path}/{funding}"),
        json!({ "name": "job post", "description": "x" }),
    );
    assert_eq!(clash.status, StatusCode::CONFLICT);
    let unknown = test.by(&jane).put(
        &format!("{path}/nobody"),
        json!({ "name": "Event", "description": "x" }),
    );
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    for ids in [json!([funding, funding]), json!(["nobody"])] {
        let answer = test
            .by(&jane)
            .put(&format!("{path}/priority"), json!({ "ids": ids }));
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{ids}");
    }
}

// --- Notes ----------------------------------------------------------------------------------

fn writes_notes_that_only_their_author_changes(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    test.by(&omar).join(&code);
    let lead = text(&test.by(&jane).add(&org, JANE_DOE)["leads"][0]["id"]);
    let path = format!("/v1/orgs/{org}/leads/{lead}/notes");

    let note = test
        .by(&jane)
        .post(&path, json!({ "text": "  Met at a meetup. " }));
    assert_eq!(note.status, StatusCode::CREATED);
    assert_eq!(
        (&note.body["text"], &note.body["memberId"]),
        (&json!("Met at a meetup."), &json!(jane.id))
    );
    let id = text(&note.body["id"]);
    let one = format!("/v1/orgs/{org}/notes/{id}");

    assert_eq!(test.by(&omar).get(&path).body["notes"][0]["id"], json!(id));
    let not_his = test.by(&omar).put(&one, json!({ "text": "Mine now." }));
    assert_eq!(not_his.status, StatusCode::NOT_FOUND);
    assert_eq!(test.by(&omar).delete(&one).status, StatusCode::NOT_FOUND);

    let rewritten = test
        .by(&jane)
        .put(&one, json!({ "text": "Prefers Arabic." }));
    assert_eq!(rewritten.body["text"], "Prefers Arabic.");
    assert_eq!(test.by(&jane).delete(&one).status, StatusCode::NO_CONTENT);
    assert_eq!(test.by(&jane).get(&path).body["notes"], json!([]));
}

fn refuses_a_blank_note_or_one_on_no_lead(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = text(&test.by(&jane).add(&org, JANE_DOE)["leads"][0]["id"]);

    let blank = test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads/{lead}/notes"),
        json!({ "text": " \n " }),
    );
    let nowhere = test.by(&jane).post(
        &format!("/v1/orgs/{org}/leads/nobody/notes"),
        json!({ "text": "Met at a meetup." }),
    );

    assert_eq!(blank.status, StatusCode::BAD_REQUEST);
    assert_eq!(nowhere.status, StatusCode::NOT_FOUND);
}

// --- Who may see what -----------------------------------------------------------------------

fn keeps_each_orgs_leads_apart(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let (acme, globex) = (test.by(&jane).org("Acme"), test.by(&omar).org("Globex"));

    let janes = test.by(&jane).add(&acme, JANE_DOE)["leads"][0].clone();
    let omars = test.by(&omar).add(&globex, JANE_DOE)["leads"][0].clone();

    assert_ne!(janes["id"], omars["id"]);
    let theirs = test
        .by(&jane)
        .get(&format!("/v1/orgs/{acme}/leads/{}", text(&omars["id"])));
    assert_eq!(theirs.status, StatusCode::NOT_FOUND);
}

fn hides_an_orgs_data_from_those_outside_it(test: &Test) {
    let (jane, lina) = (test.person("jane"), test.person("lina"));
    let org = test.by(&jane).org("Acme");
    let lead = text(&test.by(&jane).add(&org, JANE_DOE)["leads"][0]["id"]);
    let calls = [
        (Method::GET, format!("/v1/orgs/{org}/leads")),
        (Method::GET, format!("/v1/orgs/{org}/leads/all")),
        (Method::POST, format!("/v1/orgs/{org}/leads")),
        (
            Method::GET,
            format!("/v1/orgs/{org}/leads/find?profile={JANE_DOE}"),
        ),
        (Method::GET, format!("/v1/orgs/{org}/leads/{lead}")),
        (Method::POST, format!("/v1/orgs/{org}/leads/remove")),
        (Method::GET, format!("/v1/orgs/{org}/leads/{lead}/notes")),
        (Method::GET, format!("/v1/orgs/{org}/blacklist")),
        (Method::GET, format!("/v1/orgs/{org}/tags")),
        (Method::PUT, format!("/v1/orgs/{org}/tags/priority")),
    ];

    for (method, path) in calls {
        let outside = test.call(method.clone(), &path, Some(&lina.token), Some(json!({})));
        let signed_out = test.call(method.clone(), &path, None, Some(json!({})));
        assert_eq!(outside.status, StatusCode::NOT_FOUND, "{method} {path}");
        assert_eq!(
            signed_out.status,
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
    }
    let refused: Answer = test.by(&lina).add_raw(&org);
    assert_eq!(refused.status, StatusCode::NOT_FOUND);
}

trait Raw {
    fn add_raw(&self, org: &str) -> Answer;
}

impl Raw for As<'_> {
    /// Adds a lead to `org`, whatever it answers.
    fn add_raw(&self, org: &str) -> Answer {
        self.post(
            &format!("/v1/orgs/{org}/leads"),
            json!({ "text": JANE_DOE }),
        )
    }
}

/// An admin gives leads, several at once, to a member, whose review and writing they go to; a
/// member may not, nor give them to someone outside the org.
fn gives_leads_to_a_member_several_at_once(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let added = test.by(&jane).add(&org, &format!("{JANE_DOE} {OMAR}"));
    let ids: Vec<String> = added["leads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|lead| text(&lead["id"]))
        .collect();
    let path = format!("/v1/orgs/{org}/leads/owner");

    let given = test
        .by(&jane)
        .put(&path, json!({ "leads": ids, "owner": omar.id }));
    let again = test
        .by(&jane)
        .put(&path, json!({ "leads": [JANE_DOE], "owner": omar.id }));
    let by_member = test
        .by(&omar)
        .put(&path, json!({ "leads": [OMAR], "owner": jane.id }));
    let outside = test
        .by(&jane)
        .put(&path, json!({ "leads": [OMAR], "owner": "someone-else" }));

    assert_eq!(given.body, json!({ "assigned": 2 }), "{given:?}");
    assert_eq!(again.body, json!({ "assigned": 0 }), "theirs already");
    assert_eq!(by_member.status, StatusCode::FORBIDDEN);
    assert_eq!(outside.status, StatusCode::BAD_REQUEST);
    let (_, page) = test.by(&jane).page(&org, "");
    let owners: Vec<&Value> = page["leads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|lead| &lead["ownerId"])
        .collect();
    assert_eq!(owners, [&json!(omar.id), &json!(omar.id)]);
}

/// With a member named for new leads, whoever adds a lead, it is theirs; once they leave the
/// org, or the setting is cleared, a lead is its adder's again. Only an admin names them, and
/// only a member of the org.
fn gives_new_leads_to_the_member_the_org_names(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let settings = format!("/v1/orgs/{org}/settings");
    let owner_of = |answer: &Value| text(&answer["leads"][0]["ownerId"]);

    let named = test
        .by(&jane)
        .put(&settings, json!({ "defaultOwnerId": omar.id }));
    let by_member = test
        .by(&omar)
        .put(&settings, json!({ "defaultOwnerId": null }));
    let outside = test
        .by(&jane)
        .put(&settings, json!({ "defaultOwnerId": "someone-else" }));

    assert_eq!(named.body["defaultOwnerId"], json!(omar.id), "{named:?}");
    assert_eq!(by_member.status, StatusCode::FORBIDDEN);
    assert_eq!(outside.status, StatusCode::BAD_REQUEST);
    assert_eq!(owner_of(&test.by(&jane).add(&org, JANE_DOE)), omar.id);
    let removed = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/members/{}", omar.id));
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{removed:?}");
    assert_eq!(owner_of(&test.by(&jane).add(&org, OMAR)), jane.id);
    let cleared = test
        .by(&jane)
        .put(&settings, json!({ "defaultOwnerId": null }));
    assert_eq!(cleared.body["defaultOwnerId"], Value::Null);
}

fn main() {
    support::people::run(
        2,
        &tests![
            adds_leads_owned_by_whoever_adds_them,
            adds_a_profile_once_and_brings_a_removed_one_back,
            fills_in_what_the_page_showed_without_overwriting_it,
            pages_through_the_leads_oldest_first,
            lists_every_lead_on_the_list_at_once,
            searches_the_leads_for_every_word,
            finds_a_lead_by_any_form_of_its_profile,
            lets_a_member_remove_their_own_leads_and_an_admin_anyones,
            archives_leads_apart_until_unarchived_or_removed,
            blacklists_profiles_off_the_list_and_never_adds_them,
            adds_changes_ranks_and_removes_tags,
            refuses_a_tag_named_twice_or_badly,
            writes_notes_that_only_their_author_changes,
            refuses_a_blank_note_or_one_on_no_lead,
            keeps_each_orgs_leads_apart,
            hides_an_orgs_data_from_those_outside_it,
            gives_leads_to_a_member_several_at_once,
            gives_new_leads_to_the_member_the_org_names,
        ],
    );
}
