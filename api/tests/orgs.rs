//! The org routes (src/orgs.rs), called over HTTP on the real build (tests/support): creating
//! an org, joining one with its code, members and their roles, invitations, and every refusal.
//!
//! Each test uses its own number `n`: its accounts are made with the invitations seeded for it
//! ("account-n-a", "account-n-b", …), each a person ("jane-n@example.com", …), who make their own
//! orgs, so the tests run at once without meeting.

mod support;

use std::sync::Arc;

use libtest_mimic::{Arguments, Trial};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use support::{Answer, Api, sha256};

const PASSWORD: &str = "correct horse battery";

/// The people a test can make an account for, each with their own seeded invitation.
const PEOPLE: [&str; 5] = ["jane", "omar", "lina", "sami", "noor"];

/// Far in the future (2100-01-01), for invitations that stay open.
const OPEN_UNTIL: i64 = 4_102_444_800_000;

/// An account invitation per person per test, "account-n-jane".
fn seed() -> String {
    (1..=30)
        .flat_map(|n| PEOPLE.map(|person| format!("account-{n}-{person}")))
        .map(|code| {
            format!(
                "INSERT INTO invitations (id, code_hash, created_at, expires_at)
                 VALUES ('{code}', '{}', 0, {OPEN_UNTIL});\n",
                sha256(&code)
            )
        })
        .collect()
}

struct Test {
    api: Arc<Api>,
    n: u32,
}

/// Someone signed in.
struct Person {
    token: String,
    id: String,
}

impl Test {
    fn ip(&self) -> String {
        format!("10.1.{}.{}", self.n / 256, self.n % 256)
    }

    fn call(&self, method: Method, path: &str, token: Option<&str>, body: Option<Value>) -> Answer {
        self.api.call(method, path, &self.ip(), token, body)
    }

    /// `person` as `who` calls: `test.by(&jane).post(…)`.
    fn by<'a>(&'a self, person: &'a Person) -> As<'a> {
        As { test: self, person }
    }

    /// Makes `name`'s account with their own invitation, signed in.
    fn person(&self, name: &str) -> Person {
        let answer = self.call(
            Method::POST,
            "/v1/accounts",
            None,
            Some(json!({
                "code": format!("account-{}-{name}", self.n),
                "email": format!("{name}-{}@example.com", self.n),
                "password": PASSWORD,
                "device": "Mac",
            })),
        );
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        Person {
            token: text(&answer.body["token"]),
            id: text(&answer.body["user"]["id"]),
        }
    }
}

/// Calls by one person.
struct As<'a> {
    test: &'a Test,
    person: &'a Person,
}

impl As<'_> {
    fn get(&self, path: &str) -> Answer {
        self.test
            .call(Method::GET, path, Some(&self.person.token), None)
    }

    fn post(&self, path: &str, body: Value) -> Answer {
        self.test
            .call(Method::POST, path, Some(&self.person.token), Some(body))
    }

    fn put(&self, path: &str, body: Value) -> Answer {
        self.test
            .call(Method::PUT, path, Some(&self.person.token), Some(body))
    }

    fn delete(&self, path: &str) -> Answer {
        self.test
            .call(Method::DELETE, path, Some(&self.person.token), None)
    }

    /// Creates the org `name`, and its id.
    fn org(&self, name: &str) -> String {
        let answer = self.post("/v1/orgs", json!({ "name": name }));
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        text(&answer.body["id"])
    }

    /// Makes an invitation to `org` with `role`, and its code.
    fn invite(&self, org: &str, role: &str) -> String {
        let answer = self.post(
            &format!("/v1/orgs/{org}/invitations"),
            json!({ "role": role }),
        );
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        text(&answer.body["code"])
    }

    /// Joins with `code`.
    fn join(&self, code: &str) -> Answer {
        self.post("/v1/invitations/accept", json!({ "code": code }))
    }

    /// The roles of `org`'s members, by user id.
    fn roles(&self, org: &str) -> Vec<(String, String)> {
        let answer = self.get(&format!("/v1/orgs/{org}/members"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["members"]
            .as_array()
            .expect("a list of members")
            .iter()
            .map(|member| (text(&member["userId"]), text(&member["role"])))
            .collect()
    }
}

fn text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("not text: {value}"))
        .to_string()
}

// --- Creating an org ------------------------------------------------------------------------

fn creates_an_org_its_creator_administers(test: &Test) {
    let jane = test.person("jane");

    let answer = test
        .by(&jane)
        .post("/v1/orgs", json!({ "name": "  Acme  " }));

    assert_eq!(answer.status, StatusCode::CREATED);
    assert_eq!(
        (&answer.body["name"], &answer.body["role"]),
        (&json!("Acme"), &json!("admin"))
    );
    let org = text(&answer.body["id"]);
    let orgs = test.by(&jane).get("/v1/orgs").body;
    assert_eq!(
        orgs["orgs"],
        json!([{ "id": org, "name": "Acme", "role": "admin" }])
    );
    assert_eq!(
        test.by(&jane).get(&format!("/v1/orgs/{org}")).body["role"],
        "admin"
    );
    assert_eq!(
        test.by(&jane).roles(&org),
        [(jane.id.clone(), "admin".to_string())]
    );
}

fn refuses_a_blank_or_long_org_name(test: &Test) {
    let jane = test.person("jane");

    for name in ["", "   ", &"a".repeat(101)] {
        let answer = test.by(&jane).post("/v1/orgs", json!({ "name": name }));
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{name:?}");
    }
}

fn needs_a_session_for_every_org_action(test: &Test) {
    for (method, path) in [(Method::GET, "/v1/orgs"), (Method::POST, "/v1/orgs")] {
        let answer = test.call(method, path, None, Some(json!({ "name": "Acme" })));
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{path}");
    }
}

// --- Invitations and joining ----------------------------------------------------------------

fn joins_an_org_with_its_code_shown_once(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");

    let code = test.by(&jane).invite(&org, "member");
    let joined = test.by(&omar).join(&code);

    assert_eq!(code.len(), 22);
    assert_eq!(joined.status, StatusCode::OK, "{joined:?}");
    assert_eq!(
        (&joined.body["id"], &joined.body["role"]),
        (&json!(org), &json!("member"))
    );
    assert_eq!(
        test.by(&omar).get("/v1/orgs").body["orgs"][0]["id"],
        json!(org)
    );
    assert_eq!(test.by(&jane).roles(&org).len(), 2);
    let open = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/invitations"))
        .body;
    assert_eq!(open["invitations"], json!([]));
}

fn creates_an_account_in_the_org_with_its_code(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, "admin");

    let body = json!({ "code": code, "email": format!("new-{}@example.com", test.n), "password": PASSWORD, "device": "Mac" });
    let answer = test.call(Method::POST, "/v1/accounts", None, Some(body));

    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    assert_eq!(answer.body["orgId"], json!(org));
    let roles = test.by(&jane).roles(&org);
    assert!(roles.contains(&(text(&answer.body["user"]["id"]), "admin".to_string())));
}

fn uses_an_orgs_code_once(test: &Test) {
    let (jane, omar, lina) = (
        test.person("jane"),
        test.person("omar"),
        test.person("lina"),
    );
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, "member");

    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let again = test.by(&lina).join(&code);

    assert_eq!(
        (again.status, again.body["error"].clone()),
        (StatusCode::GONE, json!("This invitation was already used."))
    );
    assert_eq!(
        test.by(&lina).get(&format!("/v1/orgs/{org}")).status,
        StatusCode::NOT_FOUND
    );
}

fn lets_one_person_join_however_close_together_a_code_is_used(test: &Test) {
    let jane = test.person("jane");
    let others: Vec<Person> = ["omar", "lina", "sami", "noor"]
        .map(|name| test.person(name))
        .into();
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, "member");

    let threads: Vec<_> = others
        .iter()
        .map(|person| {
            let (api, ip, token, code) = (
                Arc::clone(&test.api),
                test.ip(),
                person.token.clone(),
                code.clone(),
            );
            std::thread::spawn(move || {
                let body = json!({ "code": code });
                api.call(
                    Method::POST,
                    "/v1/invitations/accept",
                    &ip,
                    Some(&token),
                    Some(body),
                )
                .status
            })
        })
        .collect();
    let statuses: Vec<StatusCode> = threads
        .into_iter()
        .map(|thread| thread.join().expect("the call ran"))
        .collect();

    assert_eq!(
        statuses
            .iter()
            .filter(|status| **status == StatusCode::OK)
            .count(),
        1,
        "{statuses:?}"
    );
    assert!(
        statuses
            .iter()
            .all(|status| *status == StatusCode::OK || *status == StatusCode::GONE)
    );
    assert_eq!(test.by(&jane).roles(&org).len(), 2);
}

fn refuses_joining_twice_and_keeps_the_code(test: &Test) {
    let (jane, omar, lina) = (
        test.person("jane"),
        test.person("omar"),
        test.person("lina"),
    );
    let org = test.by(&jane).org("Acme");
    test.by(&omar).join(&test.by(&jane).invite(&org, "member"));
    let code = test.by(&jane).invite(&org, "admin");

    let again = test.by(&omar).join(&code);

    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(
        test.by(&lina).join(&code).status,
        StatusCode::OK,
        "the code is still open"
    );
}

fn refuses_an_account_code_to_join_with(test: &Test) {
    let omar = test.person("omar");

    let answer = test.by(&omar).join(&format!("account-{}-lina", test.n));

    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
}

fn refuses_an_unknown_code(test: &Test) {
    let omar = test.person("omar");

    assert_eq!(
        test.by(&omar).join("no-such-code").status,
        StatusCode::NOT_FOUND
    );
}

fn lists_and_revokes_open_invitations(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let first = test.by(&jane).invite(&org, "member");
    test.by(&jane).invite(&org, "admin");
    let path = format!("/v1/orgs/{org}/invitations");

    let open = test.by(&jane).get(&path).body["invitations"].clone();
    let listed = open.as_array().expect("a list of invitations");
    assert_eq!(listed.len(), 2);
    assert_eq!(
        listed.first().map(|one| &one["role"]),
        Some(&json!("admin")),
        "newest first"
    );
    assert!(
        listed
            .iter()
            .all(|one| one["createdBy"] == json!(format!("jane-{}@example.com", test.n)))
    );
    assert!(
        listed.iter().all(|one| one.get("code").is_none()),
        "never the code again"
    );

    let id = listed
        .last()
        .map(|one| text(&one["id"]))
        .expect("the first invitation");
    assert_eq!(
        test.by(&jane).delete(&format!("{path}/{id}")).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane).delete(&format!("{path}/{id}")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane).get(&path).body["invitations"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(test.by(&omar).join(&first).status, StatusCode::GONE);
}

fn refuses_a_role_that_does_not_exist(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");

    let answer = test.by(&jane).post(
        &format!("/v1/orgs/{org}/invitations"),
        json!({ "role": "owner" }),
    );

    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
}

// --- Who may see and do what ----------------------------------------------------------------

fn hides_an_org_from_those_outside_it(test: &Test) {
    let (jane, lina) = (test.person("jane"), test.person("lina"));
    let org = test.by(&jane).org("Acme");

    for path in ["", "/members", "/invitations"] {
        let answer = test.by(&lina).get(&format!("/v1/orgs/{org}{path}"));
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
    }
    let removal = test
        .by(&lina)
        .delete(&format!("/v1/orgs/{org}/members/{}", jane.id));
    assert_eq!(removal.status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&lina).get("/v1/orgs/no-such-org").status,
        StatusCode::NOT_FOUND
    );
}

fn keeps_admins_actions_to_admins(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    test.by(&omar).join(&test.by(&jane).invite(&org, "member"));
    let as_omar = test.by(&omar);

    let refused = [
        as_omar.post(
            &format!("/v1/orgs/{org}/invitations"),
            json!({ "role": "member" }),
        ),
        as_omar.get(&format!("/v1/orgs/{org}/invitations")),
        as_omar.delete(&format!("/v1/orgs/{org}/invitations/any")),
        as_omar.put(
            &format!("/v1/orgs/{org}/members/{}", omar.id),
            json!({ "role": "admin" }),
        ),
        as_omar.delete(&format!("/v1/orgs/{org}/members/{}", jane.id)),
    ];

    for answer in refused {
        assert_eq!(
            (answer.status, answer.body["error"].clone()),
            (
                StatusCode::FORBIDDEN,
                json!("Only an org's admins can do this.")
            )
        );
    }
    assert_eq!(as_omar.roles(&org).len(), 2, "members may see the members");
}

// --- Roles and leaving ----------------------------------------------------------------------

fn changes_roles_but_always_keeps_an_admin(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    test.by(&omar).join(&test.by(&jane).invite(&org, "member"));
    let role = |of: &Person, role: &str| {
        test.by(&jane)
            .put(
                &format!("/v1/orgs/{org}/members/{}", of.id),
                json!({ "role": role }),
            )
            .status
    };

    assert_eq!(
        role(&jane, "member"),
        StatusCode::CONFLICT,
        "the last admin"
    );
    assert_eq!(role(&omar, "admin"), StatusCode::NO_CONTENT);
    assert_eq!(
        role(&jane, "member"),
        StatusCode::NO_CONTENT,
        "omar is an admin now"
    );
    let roles = test.by(&omar).roles(&org);
    assert!(roles.contains(&(jane.id.clone(), "member".to_string())));
    assert!(roles.contains(&(omar.id.clone(), "admin".to_string())));
    let unknown = test.by(&omar).put(
        &format!("/v1/orgs/{org}/members/nobody"),
        json!({ "role": "admin" }),
    );
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

fn never_loses_its_last_admin_however_close_together(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    test.by(&omar).join(&test.by(&jane).invite(&org, "admin"));

    // Each demotes the other at the same moment.
    let threads: Vec<_> = [(&jane, &omar), (&omar, &jane)]
        .map(|(by, other)| {
            let (api, ip, token) = (Arc::clone(&test.api), test.ip(), by.token.clone());
            let path = format!("/v1/orgs/{org}/members/{}", other.id);
            std::thread::spawn(move || {
                api.call(
                    Method::PUT,
                    &path,
                    &ip,
                    Some(&token),
                    Some(json!({ "role": "member" })),
                )
                .status
            })
        })
        .into_iter()
        .collect();
    for thread in threads {
        thread.join().expect("the call ran");
    }

    let roles = test.by(&jane).roles(&org);
    let admins = roles.iter().filter(|(_, role)| role == "admin").count();
    assert_eq!(admins, 1, "{roles:?}");
}

fn removes_members_and_lets_them_leave(test: &Test) {
    let (jane, omar, lina) = (
        test.person("jane"),
        test.person("omar"),
        test.person("lina"),
    );
    let org = test.by(&jane).org("Acme");
    test.by(&omar).join(&test.by(&jane).invite(&org, "member"));
    test.by(&lina).join(&test.by(&jane).invite(&org, "member"));

    let removed = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/members/{}", omar.id));
    let left = test
        .by(&lina)
        .delete(&format!("/v1/orgs/{org}/members/{}", lina.id));
    let last = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/members/{}", jane.id));

    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert_eq!(left.status, StatusCode::NO_CONTENT);
    assert_eq!(
        last.status,
        StatusCode::CONFLICT,
        "the last admin can't leave"
    );
    assert_eq!(test.by(&omar).get("/v1/orgs").body["orgs"], json!([]));
    assert_eq!(
        test.by(&omar).get(&format!("/v1/orgs/{org}")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane).roles(&org),
        [(jane.id.clone(), "admin".to_string())]
    );
}

/// One test, run with its own [`Test`].
type Run = fn(&Test);

/// Each test function with its name, written once: `tests![signs_out]` →
/// `[("signs_out", signs_out)]`.
macro_rules! tests {
    ($($test:ident),+ $(,)?) => {
        [$((stringify!($test), $test as Run)),+]
    };
}

fn main() {
    let arguments = Arguments::from_args();
    let api = Arc::new(Api::start(&seed()));

    let tests = tests![
        creates_an_org_its_creator_administers,
        refuses_a_blank_or_long_org_name,
        needs_a_session_for_every_org_action,
        joins_an_org_with_its_code_shown_once,
        creates_an_account_in_the_org_with_its_code,
        uses_an_orgs_code_once,
        lets_one_person_join_however_close_together_a_code_is_used,
        refuses_joining_twice_and_keeps_the_code,
        refuses_an_account_code_to_join_with,
        refuses_an_unknown_code,
        lists_and_revokes_open_invitations,
        refuses_a_role_that_does_not_exist,
        hides_an_org_from_those_outside_it,
        keeps_admins_actions_to_admins,
        changes_roles_but_always_keeps_an_admin,
        never_loses_its_last_admin_however_close_together,
        removes_members_and_lets_them_leave,
    ];
    let trials = tests
        .into_iter()
        .zip(1..)
        .map(|((name, run), n)| {
            let test = Test {
                api: Arc::clone(&api),
                n,
            };
            Trial::test(name, move || {
                run(&test);
                Ok(())
            })
        })
        .collect();

    let conclusion = libtest_mimic::run(&arguments, trials);
    // Stop wrangler before exiting: `exit` skips destructors.
    drop(api);
    conclusion.exit();
}
