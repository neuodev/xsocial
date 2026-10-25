//! The strategies (src/strategy.rs; docs/strategy.md), over HTTP on the real build
//! (packages/testing): the org's, which its admins save and every member reads; each member's
//! own, which every member reads; every save a version, paged through, an older one deleted; the
//! instructions a member's settings keep in their strategy; and what each refuses.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Person, Test};

/// Jane, admin of her org, and Omar, a member of it.
fn jane_and_omar(test: &Test) -> (Person, Person, String) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    (jane, omar, org)
}

/// A strategy of Ledgerly's (docs/strategy.md), its one-liner `one_liner`.
fn ledgerly(one_liner: &str) -> Value {
    json!({
        "positioning": { "oneLiner": one_liner, "category": "payroll software" },
        "pillars": [
            { "id": "fear", "name": "Payroll without fear", "goal": "trust", "share": 60 },
            { "id": "teams", "name": "Small teams, run well", "share": 40 }
        ],
        "voice": { "tone": { "serious": 1, "formal": 0 } },
        "style": { "avoid": ["game-changer"], "emoji": "sparing", "hashtags": 3 }
    })
}

/// The version numbers of a page of versions, in its order.
fn numbers(page: &Value) -> Vec<i64> {
    page["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|versioned| versioned["version"]["number"].as_i64().unwrap())
        .collect()
}

/// An org's strategy is empty, of no version, until an admin saves it; each save is a version,
/// saving it unchanged keeps none; every member reads it, a member saves none, and someone
/// outside the org sees none.
fn saves_the_orgs_strategy_by_its_admins(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let lina = test.person("lina");
    let path = format!("/v1/orgs/{org}/strategy");

    let fresh = test.by(&omar).get(&path);
    assert_eq!(fresh.status, StatusCode::OK, "{fresh:?}");
    assert_eq!(fresh.body["version"], Value::Null);
    assert_eq!(fresh.body["strategy"]["pillars"], json!([]));

    let saved = test
        .by(&jane)
        .put(&path, ledgerly("Payroll in an afternoon."));
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    assert_eq!(saved.body["version"]["number"], 1);
    assert_eq!(saved.body["version"]["savedBy"], json!(jane.id));
    assert_eq!(saved.body["strategy"]["style"]["emoji"], "sparing");
    assert_eq!(
        saved.body["strategy"]["style"]["links"],
        Value::Null,
        "what was not set stays unset"
    );

    let again = test
        .by(&jane)
        .put(&path, ledgerly("Payroll in an afternoon."));
    assert_eq!(
        again.body["version"]["number"], 1,
        "unchanged: no new version"
    );
    let changed = test.by(&jane).put(&path, ledgerly("Payroll, done right."));
    assert_eq!(changed.body["version"]["number"], 2);

    let read = test.by(&omar).get(&path);
    assert_eq!(
        read.body["strategy"]["positioning"]["oneLiner"],
        "Payroll, done right."
    );
    assert_eq!(
        test.by(&omar).put(&path, ledgerly("Mine now.")).status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(test.by(&lina).get(&path).status, StatusCode::NOT_FOUND);
}

/// A strategy past its limits, or not one at all, is refused with why, and keeps no version.
fn refuses_a_strategy_past_its_limits(test: &Test) {
    let (jane, _, org) = jane_and_omar(test);
    let path = format!("/v1/orgs/{org}/strategy");
    let pillars: Vec<Value> = (0..6)
        .map(|at| json!({ "id": format!("p{at}"), "name": format!("Pillar {at}") }))
        .collect();

    let six = test.by(&jane).put(&path, json!({ "pillars": pillars }));
    assert_eq!(six.status, StatusCode::BAD_REQUEST, "{six:?}");
    assert_eq!(six.body["error"], "At most 5 pillars.");

    for refused in [
        json!({ "guardrails": [] }),
        json!({ "voice": { "tone": { "serious": 3 } } }),
        json!({ "style": { "emoji": "lots" } }),
        json!({ "pillars": [{ "id": "a", "name": "A", "share": 70 },
                            { "id": "b", "name": "B", "share": 40 }] }),
    ] {
        let answer = test.by(&jane).put(&path, refused.clone());
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{refused}");
    }
    assert_eq!(test.by(&jane).get(&path).body["version"], Value::Null);
}

/// The versions are paged through, the latest first, each whole.
fn pages_through_the_versions(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let path = format!("/v1/orgs/{org}/strategy");
    for one_liner in ["First.", "Second.", "Third."] {
        let saved = test.by(&jane).put(&path, ledgerly(one_liner));
        assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    }

    let first = test.by(&omar).get(&format!("{path}/versions?limit=2"));
    assert_eq!(first.status, StatusCode::OK, "{first:?}");
    assert_eq!(numbers(&first.body), [3, 2]);
    assert_eq!(
        first.body["versions"][1]["strategy"]["positioning"]["oneLiner"],
        "Second."
    );
    let next = first.body["next"].as_str().unwrap().to_string();
    let last = test
        .by(&omar)
        .get(&format!("{path}/versions?limit=2&from={next}"));
    assert_eq!(numbers(&last.body), [1]);
    assert_eq!(last.body["next"], Value::Null);
}

/// Each member saves their own strategy, which every member reads, and no one outside the org.
fn keeps_each_members_own_for_every_member_to_read(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let lina = test.person("lina");
    let own = format!("/v1/orgs/{org}/me/strategy");

    let saved = test.by(&omar).put(
        &own,
        json!({
            "role": "Head of Payroll Compliance",
            "orgPillars": [{ "id": "fear", "share": 70 }],
            "pillars": [{ "id": "twins", "name": "Running payroll with twins at home",
                          "share": 30 }],
            "voice": { "traits": [{ "is": "warm", "isNot": "cute" }] }
        }),
    );
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    assert_eq!(saved.body["version"]["number"], 1);

    let read = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/members/{}/strategy", omar.id));
    assert_eq!(read.status, StatusCode::OK, "{read:?}");
    assert_eq!(read.body["strategy"]["role"], "Head of Payroll Compliance");
    assert_eq!(
        test.by(&jane).get(&own).body["version"],
        Value::Null,
        "jane's own, apart"
    );
    let versions = test.by(&omar).get(&format!("{own}/versions"));
    assert_eq!(numbers(&versions.body), [1]);

    let traits = json!({ "voice": { "traits": [{ "is": "a" }, { "is": "b" }, { "is": "c" },
                                               { "is": "d" }] } });
    let four = test.by(&omar).put(&own, traits);
    assert_eq!(four.status, StatusCode::BAD_REQUEST, "{four:?}");
    assert_eq!(four.body["error"], "At most 3 traits.");

    let outside = format!("/v1/orgs/{org}/members/{}/strategy", lina.id);
    assert_eq!(test.by(&jane).get(&outside).status, StatusCode::NOT_FOUND);
    let theirs = format!("/v1/orgs/{org}/members/{}/strategy", omar.id);
    assert_eq!(test.by(&lina).get(&theirs).status, StatusCode::NOT_FOUND);
}

/// A member's instructions, as their settings change and show them, are their strategy's: a
/// change of them is a version of it, the rest of the strategy as it was.
fn keeps_a_members_instructions_in_their_strategy(test: &Test) {
    let (_, omar, org) = jane_and_omar(test);
    let settings = format!("/v1/orgs/{org}/me/settings");
    let own = format!("/v1/orgs/{org}/me/strategy");
    test.by(&omar)
        .put(&own, json!({ "role": "Head of Payroll Compliance" }));

    let changed = test.by(&omar).put(
        &settings,
        json!({ "instructions": " Write as me. ", "dailyLimit": 3 }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["instructions"], "Write as me.");
    assert_eq!(changed.body["dailyLimit"], 3);

    let strategy = test.by(&omar).get(&own);
    assert_eq!(strategy.body["version"]["number"], 2);
    assert_eq!(strategy.body["strategy"]["instructions"], "Write as me.");
    assert_eq!(
        strategy.body["strategy"]["role"], "Head of Payroll Compliance",
        "the rest as it was"
    );

    let other = test.by(&omar).put(&settings, json!({ "dailyLimit": 4 }));
    assert_eq!(other.body["instructions"], "Write as me.");
    assert_eq!(
        test.by(&omar).get(&own).body["version"]["number"],
        2,
        "no version for a setting"
    );

    test.by(&omar)
        .put(&own, json!({ "instructions": "Short and warm." }));
    assert_eq!(
        test.by(&omar).get(&settings).body["instructions"],
        "Short and warm."
    );
}

/// What an admin edits of the org's strategy is kept as its draft, saved again and again over
/// the one it has, past the strategy's limits too, from the version it was started on; publishing
/// checks it, keeps it as the next version and drops it; discarding drops it. A member neither
/// reads nor writes the org's draft, and edits their own apart.
fn drafts_a_strategy_until_it_is_published(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let path = format!("/v1/orgs/{org}/strategy");
    let draft = format!("{path}/draft");
    let first = test
        .by(&jane)
        .put(&path, ledgerly("Payroll in an afternoon."));
    let version = first.body["version"]["id"].clone();

    assert_eq!(test.by(&jane).get(&draft).body, Value::Null, "none yet");
    let unfinished = json!({ "pillars": [{ "id": "a", "name": "", "share": 70 },
                                         { "id": "b", "name": "B", "share": 40 }] });
    let saved = test.by(&jane).put(&draft, unfinished);
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    assert_eq!(saved.body["basedOn"], version);
    assert_eq!(saved.body["updatedBy"], json!(jane.id));
    let edited = test.by(&jane).put(&draft, ledgerly("Payroll, done right."));
    assert_eq!(edited.body["basedOn"], version, "where it started");
    assert_eq!(
        test.by(&jane).get(&draft).body["strategy"]["positioning"]["oneLiner"],
        "Payroll, done right."
    );
    assert_eq!(
        test.by(&jane).get(&path).body["version"]["number"],
        1,
        "a draft is no version"
    );
    assert_eq!(test.by(&omar).get(&draft).status, StatusCode::FORBIDDEN);
    let omars = test.by(&omar).put(
        &format!("/v1/orgs/{org}/me/strategy/draft"),
        json!({ "role": "Sales" }),
    );
    assert_eq!(omars.status, StatusCode::OK, "{omars:?}");

    let published = test.by(&jane).put(&path, ledgerly("Payroll, done right."));
    assert_eq!(published.body["version"]["number"], 2);
    assert_eq!(test.by(&jane).get(&draft).body, Value::Null, "published");
    test.by(&jane).put(&draft, ledgerly("Payroll, or else."));
    assert_eq!(test.by(&jane).delete(&draft).status, StatusCode::OK);
    assert_eq!(test.by(&jane).get(&draft).body, Value::Null, "discarded");
    assert_eq!(
        test.by(&omar)
            .get(&format!("/v1/orgs/{org}/me/strategy/draft"))
            .body["strategy"]["role"],
        "Sales",
        "a member's own, apart"
    );
}

/// An older version is deleted, the others keeping their numbers, and the next save one more
/// than the latest; the current one is refused, as are a member deleting the org's and anyone
/// deleting another's. A member deletes their own older ones.
fn deletes_an_older_version(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let path = format!("/v1/orgs/{org}/strategy");
    let ids: Vec<String> = ["First.", "Second.", "Third."]
        .into_iter()
        .map(|one_liner| {
            let saved = test.by(&jane).put(&path, ledgerly(one_liner));
            saved.body["version"]["id"].as_str().unwrap().to_string()
        })
        .collect();
    let version = |at: usize| format!("{path}/versions/{}", ids[at]);

    assert_eq!(
        test.by(&omar).delete(&version(1)).status,
        StatusCode::FORBIDDEN,
        "admins only"
    );
    let current = test.by(&jane).delete(&version(2));
    assert_eq!(current.status, StatusCode::CONFLICT, "{current:?}");
    assert_eq!(
        current.body["error"],
        "The current version can't be deleted: publish another one first."
    );
    let deleted = test.by(&jane).delete(&version(1));
    assert_eq!(deleted.status, StatusCode::OK, "{deleted:?}");
    assert_eq!(deleted.body, Value::Null);
    assert_eq!(
        test.by(&jane).delete(&version(1)).status,
        StatusCode::NOT_FOUND,
        "gone"
    );
    assert_eq!(
        numbers(&test.by(&jane).get(&format!("{path}/versions")).body),
        [3, 1]
    );
    let next = test.by(&jane).put(&path, ledgerly("Fourth."));
    assert_eq!(next.body["version"]["number"], 4);

    let own = format!("/v1/orgs/{org}/me/strategy");
    let first = test.by(&omar).put(&own, json!({ "role": "Sales" }));
    test.by(&omar).put(&own, json!({ "role": "Head of Sales" }));
    let omars = format!(
        "{own}/versions/{}",
        first.body["version"]["id"].as_str().unwrap()
    );
    assert_eq!(
        test.by(&jane).delete(&omars).status,
        StatusCode::NOT_FOUND,
        "not hers"
    );
    assert_eq!(
        test.by(&omar)
            .delete(&format!("{own}/versions/{}", ids[0]))
            .status,
        StatusCode::NOT_FOUND,
        "the org's, through his own"
    );
    assert_eq!(test.by(&omar).delete(&omars).status, StatusCode::OK);
    assert_eq!(
        numbers(&test.by(&omar).get(&format!("{own}/versions")).body),
        [2]
    );
}

fn main() {
    support::people::run(
        30,
        &tests![
            saves_the_orgs_strategy_by_its_admins,
            refuses_a_strategy_past_its_limits,
            pages_through_the_versions,
            keeps_each_members_own_for_every_member_to_read,
            keeps_a_members_instructions_in_their_strategy,
            drafts_a_strategy_until_it_is_published,
            deletes_an_older_version,
        ],
    );
}
