//! The accounts routes (src/socials.rs), called over HTTP on the real build (packages/testing):
//! the org's accounts, read from each of its Publora keys and kept once per org however many
//! keys reach them, synced on demand, and whose each is.
//!
//! The stand-in Publora (packages/testing/src/publora.rs) reaches Jane on LinkedIn and X with
//! every key, and Tom too with a key holding "agency": two keys reach Jane, one account.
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

/// Brings the key `name` of value `value` into `org`, as its admin `admin`; the key.
fn bring_key(test: &Test, admin: &Person, org: &str, name: &str, value: &str) -> Value {
    let added_key = test.by(admin).post(
        &format!("/v1/orgs/{org}/publora/keys"),
        json!({ "name": name, "key": value }),
    );
    assert_eq!(added_key.status, StatusCode::CREATED, "{added_key:?}");
    added_key.body["key"].clone()
}

/// The Publora ids of `accounts`, in the order listed: ["linkedin-jane", …].
fn platform_ids(accounts: &Value) -> Vec<&str> {
    accounts
        .as_array()
        .map(|listed| {
            listed
                .iter()
                .filter_map(|account| account["platformId"].as_str())
                .collect()
        })
        .unwrap_or_default()
}

/// The account `platform_id` among `accounts`.
fn account_of<'a>(accounts: &'a Value, platform_id: &str) -> &'a Value {
    accounts
        .as_array()
        .and_then(|listed| {
            listed
                .iter()
                .find(|account| account["platformId"] == platform_id)
        })
        .unwrap_or_else(|| panic!("no {platform_id} among {accounts}"))
}

/// Each key's accounts are read as it is brought and kept once per org: Jane, whom two keys
/// reach, is one account with both keys; the listing filters by platform and by key; a key
/// removed leaves its accounts, Tom then reached by none.
fn keeps_each_account_once_however_many_keys_reach_it(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let accounts_path = format!("/v1/orgs/{org}/publora/accounts");

    assert_eq!(
        test.by(&omar).get(&accounts_path).body,
        json!({ "accounts": [] })
    );
    let acme_key = bring_key(test, &jane, &org, "Acme", "sk_pub_acme");
    let agency_key = bring_key(test, &jane, &org, "Agency", "sk_pub_agency_1");
    assert_eq!(agency_key["status"], "working");
    assert!(agency_key["syncedAt"].is_number(), "synced as brought");

    let listed_accounts = test.by(&omar).get(&accounts_path).body["accounts"].clone();
    assert_eq!(
        platform_ids(&listed_accounts),
        ["linkedin-jane", "linkedin-tom", "twitter-jane"],
        "by name, the unnamed last; none on a platform we don't publish to"
    );
    let jane_account = account_of(&listed_accounts, "linkedin-jane");
    assert_eq!(jane_account["name"], "Jane Doe");
    assert_eq!(jane_account["platform"], "linkedin");
    assert_eq!(jane_account["owner"], Value::Null);
    assert_eq!(
        jane_account["keyIds"],
        json!([acme_key["id"], agency_key["id"]]),
        "one account, both keys, the oldest first"
    );
    let tom_account = account_of(&listed_accounts, "linkedin-tom");
    assert_eq!(tom_account["connectionStatus"], "reconnect_required");
    assert_eq!(tom_account["keyIds"], json!([agency_key["id"]]));

    let linkedin_accounts = test
        .by(&omar)
        .get(&format!("{accounts_path}?platform=linkedin"))
        .body["accounts"]
        .clone();
    assert_eq!(
        platform_ids(&linkedin_accounts),
        ["linkedin-jane", "linkedin-tom"]
    );
    let acme_accounts = test
        .by(&omar)
        .get(&format!(
            "{accounts_path}?key={}",
            acme_key["id"].as_str().unwrap()
        ))
        .body["accounts"]
        .clone();
    assert_eq!(
        platform_ids(&acme_accounts),
        ["linkedin-jane", "twitter-jane"]
    );
    assert_eq!(
        test.by(&omar)
            .get(&format!("{accounts_path}?platform=myspace"))
            .status,
        StatusCode::BAD_REQUEST
    );

    let agency_path = format!(
        "/v1/orgs/{org}/publora/keys/{}",
        agency_key["id"].as_str().unwrap()
    );
    assert_eq!(
        test.by(&jane).delete(&agency_path).status,
        StatusCode::NO_CONTENT
    );
    let accounts_after = test.by(&omar).get(&accounts_path).body["accounts"].clone();
    assert_eq!(
        account_of(&accounts_after, "linkedin-tom")["keyIds"],
        json!([]),
        "kept, reached by no key"
    );
    assert_eq!(
        account_of(&accounts_after, "linkedin-jane")["keyIds"],
        json!([acme_key["id"]])
    );
}

/// Any member syncs a key on demand; a key Publora refuses is marked refused, as it is brought
/// and as it is synced; a key of no org's is not found.
fn syncs_a_key_on_demand_and_marks_a_refused_one(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    let acme_key = bring_key(test, &jane, &org, "Acme", "sk_pub_acme");
    let refused_key = bring_key(test, &jane, &org, "Bad", "refuse-401");
    assert_eq!(refused_key["status"], "refused", "{refused_key}");

    let sync_path = |key: &Value| {
        format!(
            "/v1/orgs/{org}/publora/keys/{}/sync",
            key["id"].as_str().unwrap()
        )
    };
    let synced_key = test.by(&omar).post(&sync_path(&acme_key), json!({}));
    assert_eq!(synced_key.status, StatusCode::OK, "{synced_key:?}");
    assert_eq!(synced_key.body["status"], "working");
    assert!(
        synced_key.body["syncedAt"].as_i64() >= acme_key["syncedAt"].as_i64(),
        "{synced_key:?}"
    );
    let still_refused = test.by(&omar).post(&sync_path(&refused_key), json!({}));
    assert_eq!(still_refused.body["status"], "refused", "{still_refused:?}");
    assert_eq!(
        test.by(&omar)
            .post(
                &format!("/v1/orgs/{org}/publora/keys/no-such-key/sync"),
                json!({})
            )
            .status,
        StatusCode::NOT_FOUND
    );
}

/// Whose each account is: a member takes a free one as theirs and lets it go, but gives none to
/// the org or another; an admin gives any to the org or a member of it, not to someone outside
/// it; an account of another org is not found.
fn keeps_whose_each_account_is(test: &Test) {
    let (jane, omar, org) = jane_and_omar(test);
    bring_key(test, &jane, &org, "Agency", "sk_pub_agency_1");
    let listed_accounts = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/publora/accounts"))
        .body["accounts"]
        .clone();
    let owner_path = |platform_id: &str| {
        format!(
            "/v1/orgs/{org}/publora/accounts/{}/owner",
            account_of(&listed_accounts, platform_id)["id"]
                .as_str()
                .unwrap()
        )
    };
    let omar_owner = json!({ "owner": { "kind": "member", "memberId": omar.id } });
    let org_owner = json!({ "owner": { "kind": "org" } });

    let taken_by_omar = test
        .by(&omar)
        .put(&owner_path("linkedin-tom"), omar_owner.clone());
    assert_eq!(taken_by_omar.status, StatusCode::OK, "{taken_by_omar:?}");
    assert_eq!(taken_by_omar.body["owner"], omar_owner["owner"]);
    assert_eq!(
        test.by(&omar)
            .put(&owner_path("linkedin-tom"), org_owner.clone())
            .status,
        StatusCode::FORBIDDEN,
        "a member gives none to the org"
    );
    let given_to_org = test
        .by(&jane)
        .put(&owner_path("linkedin-jane"), org_owner.clone());
    assert_eq!(
        given_to_org.body["owner"], org_owner["owner"],
        "{given_to_org:?}"
    );
    assert_eq!(
        test.by(&omar)
            .put(&owner_path("linkedin-jane"), omar_owner.clone())
            .status,
        StatusCode::FORBIDDEN,
        "a member takes none of the org's"
    );
    let stranger = json!({ "owner": { "kind": "member", "memberId": "no-such-member" } });
    assert_eq!(
        test.by(&jane)
            .put(&owner_path("linkedin-jane"), stranger)
            .status,
        StatusCode::BAD_REQUEST
    );
    let let_go = test
        .by(&omar)
        .put(&owner_path("linkedin-tom"), json!({ "owner": null }));
    assert_eq!(let_go.body["owner"], Value::Null, "{let_go:?}");

    // The composer's channels say the same owner, by the same Publora id.
    let channels = test.by(&omar).get(&format!("/v1/orgs/{org}/channels")).body["channels"].clone();
    let jane_channel = channels
        .as_array()
        .and_then(|listed| {
            listed
                .iter()
                .find(|channel| channel["platformId"] == "linkedin-jane")
        })
        .cloned()
        .unwrap_or_default();
    assert_eq!(jane_channel["owner"], org_owner["owner"], "{channels}");

    let omar_org = test.by(&omar).org("Omar Co");
    let elsewhere_path = owner_path("linkedin-tom").replace(&org, &omar_org);
    assert_eq!(
        test.by(&omar).put(&elsewhere_path, omar_owner).status,
        StatusCode::NOT_FOUND
    );
}

fn main() {
    support::people::run(
        35,
        &tests![
            keeps_each_account_once_however_many_keys_reach_it,
            syncs_a_key_on_demand_and_marks_a_refused_one,
            keeps_whose_each_account_is,
        ],
    );
}
