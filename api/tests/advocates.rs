//! The advocates routes (src/advocates.rs), called over HTTP on the real build
//! (packages/testing): the org's advocates, chosen from its accounts across every key, each with
//! what they commit to; an admin manages any, a member only their own account's.
//!
//! The stand-in Publora (packages/testing/src/publora.rs) reaches Jane on LinkedIn and X with
//! every key, and Tom too with a key holding "agency".
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{Person, Test};

/// Jane, admin of her org, and Omar, a member of it, with the org's agency key brought, which
/// reaches Jane and Tom on LinkedIn and Jane on X; and the org's accounts, as listed.
fn acme_with_its_accounts(test: &Test) -> (Person, Person, String, Value) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let added_key = test.by(&jane).post(
        &format!("/v1/orgs/{org}/publora/keys"),
        json!({ "name": "Agency", "key": "sk_pub_agency_1" }),
    );
    assert_eq!(added_key.status, StatusCode::CREATED, "{added_key:?}");
    let org_accounts = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/publora/accounts"))
        .body["accounts"]
        .clone();
    (jane, omar, org, org_accounts)
}

/// The id of the account `platform_id` among `accounts`: "linkedin-jane" → its id.
fn account_id(accounts: &Value, platform_id: &str) -> String {
    accounts
        .as_array()
        .and_then(|listed| {
            listed
                .iter()
                .find(|account| account["platformId"] == platform_id)
        })
        .and_then(|account| account["id"].as_str())
        .unwrap_or_else(|| panic!("no {platform_id} among {accounts}"))
        .to_string()
}

/// Makes Omar the owner of Tom's LinkedIn account, as he may take a free one: his own account
/// from then on.
fn give_tom_to_omar(test: &Test, omar: &Person, org: &str, accounts: &Value) {
    let taken = test.by(omar).put(
        &format!(
            "/v1/orgs/{org}/publora/accounts/{}/owner",
            account_id(accounts, "linkedin-tom")
        ),
        json!({ "owner": { "kind": "member", "memberId": omar.id } }),
    );
    assert_eq!(taken.status, StatusCode::OK, "{taken:?}");
}

/// Chooses `platform_ids`' accounts as advocates of `org`, as `person`; the answer.
fn choose(
    test: &Test,
    person: &Person,
    org: &str,
    accounts: &Value,
    platform_ids: &[&str],
) -> support::Answer {
    let account_ids: Vec<String> = platform_ids
        .iter()
        .map(|platform_id| account_id(accounts, platform_id))
        .collect();
    test.by(person).post(
        &format!("/v1/orgs/{org}/advocates"),
        json!({ "accountIds": account_ids }),
    )
}

/// An admin chooses any of the org's LinkedIn accounts, many at once, each committing to every
/// part, once however often chosen; a member only their own; never an account on X, or none of
/// the org's; and nobody outside the org sees them.
fn chooses_the_orgs_advocates(test: &Test) {
    let (jane, omar, org, accounts) = acme_with_its_accounts(test);
    let advocates_path = format!("/v1/orgs/{org}/advocates");
    assert_eq!(
        test.by(&omar).get(&advocates_path).body,
        json!({ "advocates": [] })
    );

    // A member chooses only their own account: Tom's once Omar took it, never Jane's.
    assert_eq!(
        choose(test, &omar, &org, &accounts, &["linkedin-tom"]).status,
        StatusCode::FORBIDDEN,
        "nobody's yet"
    );
    give_tom_to_omar(test, &omar, &org, &accounts);
    let omar_chosen = choose(test, &omar, &org, &accounts, &["linkedin-tom"]);
    assert_eq!(omar_chosen.status, StatusCode::CREATED, "{omar_chosen:?}");
    assert_eq!(omar_chosen.body["advocates"][0]["createdBy"], omar.id);
    assert_eq!(
        choose(test, &omar, &org, &accounts, &["linkedin-jane"]).status,
        StatusCode::FORBIDDEN,
        "not his"
    );

    let chosen = choose(
        test,
        &jane,
        &org,
        &accounts,
        &["linkedin-tom", "linkedin-jane", "linkedin-tom"],
    );
    assert_eq!(chosen.status, StatusCode::CREATED, "{chosen:?}");
    let chosen_advocates = chosen.body["advocates"].clone();
    let jane_advocate = &chosen_advocates[0];
    assert_eq!(
        jane_advocate["accountId"],
        account_id(&accounts, "linkedin-jane"),
        "by name: Jane Doe, then Tom Reed"
    );
    assert_eq!(
        chosen_advocates[1]["id"], omar_chosen.body["advocates"][0]["id"],
        "Tom's, already chosen, kept as it was"
    );
    assert_eq!(
        chosen_advocates.as_array().map(Vec::len),
        Some(2),
        "once each"
    );
    for part in ["reacts", "comments", "reposts"] {
        assert_eq!(jane_advocate[part], true, "{part} by default");
    }
    assert_eq!(jane_advocate["about"], Value::Null);
    assert_eq!(jane_advocate["pausedAt"], Value::Null);
    assert_eq!(jane_advocate["createdBy"], jane.id);

    assert_eq!(test.by(&omar).get(&advocates_path).body, chosen.body);

    // Never an account on X, none of the org's, or none at all.
    for refused_body in [
        json!({ "accountIds": [account_id(&accounts, "twitter-jane")] }),
        json!({ "accountIds": ["no-such-account"] }),
        json!({ "accountIds": [] }),
        json!({ "accounts": [] }),
    ] {
        assert_eq!(
            test.by(&jane)
                .post(&advocates_path, refused_body.clone())
                .status,
            StatusCode::BAD_REQUEST,
            "{refused_body}"
        );
    }

    // Lina, of no org of theirs.
    let lina = test.person("lina");
    assert_eq!(
        test.by(&lina).get(&advocates_path).status,
        StatusCode::NOT_FOUND
    );
}

/// What an advocate commits to, who they are and whether they are paused: a member changes
/// their own, an admin anyone's; one part at least stays on; `about` is kept trimmed, forgotten
/// blank; a pause keeps its first moment.
fn changes_what_an_advocate_commits_to(test: &Test) {
    let (jane, omar, org, accounts) = acme_with_its_accounts(test);
    give_tom_to_omar(test, &omar, &org, &accounts);
    let chosen = choose(
        test,
        &jane,
        &org,
        &accounts,
        &["linkedin-jane", "linkedin-tom"],
    );
    let advocate_path = |index: usize| {
        format!(
            "/v1/orgs/{org}/advocates/{}",
            chosen.body["advocates"][index]["id"].as_str().unwrap()
        )
    };
    let (jane_path, tom_path) = (advocate_path(0), advocate_path(1));

    let without_reposts = test.by(&omar).put(
        &tom_path,
        json!({ "reposts": false, "about": "  Head of Sales; short, warm  " }),
    );
    assert_eq!(
        without_reposts.status,
        StatusCode::OK,
        "{without_reposts:?}"
    );
    assert_eq!(without_reposts.body["reacts"], true);
    assert_eq!(without_reposts.body["reposts"], false);
    assert_eq!(without_reposts.body["about"], "Head of Sales; short, warm");
    assert_eq!(without_reposts.body["updatedBy"], omar.id);
    assert_eq!(without_reposts.body["createdBy"], jane.id);

    assert_eq!(
        test.by(&omar)
            .put(&tom_path, json!({ "reacts": false, "comments": false }))
            .status,
        StatusCode::BAD_REQUEST,
        "one part at least"
    );
    assert_eq!(
        test.by(&omar)
            .put(&tom_path, json!({ "about": "a".repeat(1001) }))
            .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        test.by(&omar)
            .put(&tom_path, json!({ "likes": true }))
            .status,
        StatusCode::BAD_REQUEST,
        "a field it doesn't take"
    );

    let paused = test.by(&omar).put(&tom_path, json!({ "paused": true }));
    let paused_at = paused.body["pausedAt"].clone();
    assert!(paused_at.is_number(), "{paused:?}");
    let paused_again = test
        .by(&jane)
        .put(&tom_path, json!({ "paused": true, "about": " " }));
    assert_eq!(
        paused_again.status,
        StatusCode::OK,
        "an admin changes anyone's"
    );
    assert_eq!(paused_again.body["pausedAt"], paused_at, "its first moment");
    assert_eq!(paused_again.body["about"], Value::Null, "forgotten blank");
    let back = test.by(&omar).put(&tom_path, json!({ "paused": false }));
    assert_eq!(back.body["pausedAt"], Value::Null);
    assert_eq!(back.body["reposts"], false, "the rest as it was");

    assert_eq!(
        test.by(&omar)
            .put(&jane_path, json!({ "reposts": false }))
            .status,
        StatusCode::FORBIDDEN,
        "not his"
    );
    assert_eq!(
        test.by(&omar)
            .put(
                &format!("/v1/orgs/{org}/advocates/no-such-advocate"),
                json!({ "reposts": false })
            )
            .status,
        StatusCode::NOT_FOUND
    );
}

/// A member removes their own advocate, an admin anyone's; one removed is gone.
fn removes_an_advocate(test: &Test) {
    let (jane, omar, org, accounts) = acme_with_its_accounts(test);
    give_tom_to_omar(test, &omar, &org, &accounts);
    let chosen = choose(
        test,
        &jane,
        &org,
        &accounts,
        &["linkedin-jane", "linkedin-tom"],
    );
    let advocate_path = |index: usize| {
        format!(
            "/v1/orgs/{org}/advocates/{}",
            chosen.body["advocates"][index]["id"].as_str().unwrap()
        )
    };
    let (jane_path, tom_path) = (advocate_path(0), advocate_path(1));

    assert_eq!(
        test.by(&omar).delete(&jane_path).status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        test.by(&omar).delete(&tom_path).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&omar).delete(&tom_path).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane).delete(&jane_path).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&omar)
            .get(&format!("/v1/orgs/{org}/advocates"))
            .body,
        json!({ "advocates": [] })
    );
}

fn main() {
    support::people::run(
        36,
        &tests![
            chooses_the_orgs_advocates,
            changes_what_an_advocate_commits_to,
            removes_an_advocate,
        ],
    );
}
