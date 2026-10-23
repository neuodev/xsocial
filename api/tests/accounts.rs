//! The account routes (src/accounts.rs), called over HTTP on the real build (packages/testing):
//! creating an account with an invitation, signing in and out, sessions, changing a password,
//! and every refusal. Run with `cargo test` in api/ (or `pnpm api test`); the first run builds
//! the API, which takes a minute.
//!
//! Each test is named for what it shows, and uses its own number `n`: its accounts' emails
//! ("jane-n@example.com"), its IP ("10.0.0.n") and the invitations seeded for it
//! ("account-n-…"), so the tests run at once without meeting.

use xsocial_testing as support;

use std::sync::Arc;

use libtest_mimic::{Arguments, Trial};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use support::{Answer, Api, argon2id, sha256};

/// A password long enough (12 characters or more).
const PASSWORD: &str = "correct horse battery";

/// Acme's admin, seeded, who made Acme's invitations.
const ADMIN_EMAIL: &str = "admin@acme.test";
const ADMIN_PASSWORD: &str = "admin password 1";

/// Far in the future (2100-01-01), for invitations that stay open.
const OPEN_UNTIL: i64 = 4_102_444_800_000;

/// The rows the tests start from: Acme and its admin, and invitations of every kind, each test's
/// own. Codes are any text here; the API keeps only their SHA-256.
fn seed() -> String {
    let mut sql = format!(
        "INSERT INTO users (id, email, password, created_at, updated_at)
         VALUES ('admin', '{ADMIN_EMAIL}', '{}', 0, 0);
         INSERT INTO orgs (id, name, created_at, updated_at) VALUES ('acme', 'Acme', 0, 0);
         INSERT INTO members (org_id, user_id, role, created_at, updated_at)
         VALUES ('acme', 'admin', 'admin', 0, 0);\n",
        argon2id(ADMIN_PASSWORD)
    );
    let invitation = |code: &str, org: &str, role: &str, by: &str, expires: i64, end: &str| {
        format!(
            "INSERT INTO invitations (id, code_hash, org_id, role, created_by, created_at,
                                      expires_at, accepted_by, accepted_at, revoked_at)
             VALUES ('{code}', '{}', {org}, {role}, {by}, 0, {expires}, {end});\n",
            sha256(code)
        )
    };
    for n in 1..=30 {
        for letter in ["a", "b", "c"] {
            let code = format!("account-{n}-{letter}");
            sql += &invitation(
                &code,
                "NULL",
                "NULL",
                "NULL",
                OPEN_UNTIL,
                "NULL, NULL, NULL",
            );
        }
        let member = format!("acme-member-{n}");
        sql += &invitation(
            &member,
            "'acme'",
            "'member'",
            "'admin'",
            OPEN_UNTIL,
            "NULL, NULL, NULL",
        );
    }
    sql += &invitation("expired", "NULL", "NULL", "NULL", 1, "NULL, NULL, NULL");
    sql += &invitation(
        "revoked",
        "NULL",
        "NULL",
        "NULL",
        OPEN_UNTIL,
        "NULL, NULL, 5",
    );
    sql += &invitation(
        "accepted",
        "NULL",
        "NULL",
        "NULL",
        OPEN_UNTIL,
        "'admin', 5, NULL",
    );
    sql
}

/// What a test calls the API with: its number, for its emails, IP and invitations.
struct Test {
    api: Arc<Api>,
    n: u32,
}

impl Test {
    fn ip(&self) -> String {
        format!("10.0.{}.{}", self.n / 256, self.n % 256)
    }

    /// This test's `name`'s email: jane → "jane-7@example.com".
    fn email(&self, name: &str) -> String {
        format!("{name}-{}@example.com", self.n)
    }

    /// This test's invitation `letter`: "account-7-a".
    fn code(&self, letter: &str) -> String {
        format!("account-{}-{letter}", self.n)
    }

    fn call(&self, method: Method, path: &str, token: Option<&str>, body: Option<Value>) -> Answer {
        self.api.call(method, path, &self.ip(), token, body)
    }

    /// Creates the account `email` with the invitation `code`.
    fn create(&self, code: &str, email: &str, password: &str) -> Answer {
        let body = json!({ "code": code, "email": email, "password": password, "device": "Mac" });
        self.call(Method::POST, "/v1/accounts", None, Some(body))
    }

    /// Signs `email` in.
    fn sign_in(&self, email: &str, password: &str) -> Answer {
        let body = json!({ "email": email, "password": password, "device": "Mac" });
        self.call(Method::POST, "/v1/sessions", None, Some(body))
    }

    /// Makes the account `name` with this test's invitation "a", and its session's token.
    fn jane(&self, name: &str) -> String {
        let answer = self.create(&self.code("a"), &self.email(name), PASSWORD);
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        token(&answer)
    }
}

/// A new session's token.
fn token(answer: &Answer) -> String {
    answer.body["token"]
        .as_str()
        .unwrap_or_else(|| panic!("no token in {answer:?}"))
        .to_string()
}

// --- Creating an account --------------------------------------------------------------------

fn creates_an_account_with_an_account_invitation(test: &Test) {
    let answer = test.create(
        &test.code("a"),
        &format!(" Jane-{}@Example.com", test.n),
        PASSWORD,
    );

    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    assert_eq!(answer.body["user"]["email"], test.email("jane"));
    assert_eq!(answer.body["orgId"], Value::Null);
    assert_eq!(token(&answer).len(), 43);

    let me = test.call(Method::GET, "/v1/me", Some(&token(&answer)), None);
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["email"], test.email("jane"));
    assert_eq!(me.body["id"], answer.body["user"]["id"]);
}

fn joins_the_org_of_an_orgs_invitation(test: &Test) {
    let code = format!("acme-member-{}", test.n);
    let answer = test.create(&code, &test.email("omar"), PASSWORD);

    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    assert_eq!(answer.body["orgId"], "acme");
}

fn uses_an_invitation_once(test: &Test) {
    test.jane("jane");

    let again = test.create(&test.code("a"), &test.email("omar"), PASSWORD);

    assert_eq!(again.status, StatusCode::GONE);
    assert_eq!(again.error(), "This invitation was already used.");
}

fn makes_one_account_however_close_together_a_code_is_used(test: &Test) {
    let threads: Vec<_> = ["jane", "omar", "lina", "sami"]
        .into_iter()
        .map(|name| {
            let api = Arc::clone(&test.api);
            let (code, email, ip) = (test.code("a"), test.email(name), test.ip());
            std::thread::spawn(move || {
                let body =
                    json!({ "code": code, "email": email, "password": PASSWORD, "device": "Mac" });
                api.call(Method::POST, "/v1/accounts", &ip, None, Some(body))
                    .status
            })
        })
        .collect();
    let statuses: Vec<StatusCode> = threads
        .into_iter()
        .map(|thread| thread.join().expect("the call ran"))
        .collect();

    let made = statuses
        .iter()
        .filter(|status| **status == StatusCode::CREATED)
        .count();
    assert_eq!(made, 1, "{statuses:?}");
    assert!(
        statuses
            .iter()
            .all(|status| *status == StatusCode::CREATED || *status == StatusCode::GONE)
    );
}

fn refuses_an_unknown_expired_or_revoked_code(test: &Test) {
    let cases = [
        (
            "no-such-code",
            StatusCode::NOT_FOUND,
            "No invitation has this code. Check it was copied whole.",
        ),
        (
            "expired",
            StatusCode::GONE,
            "This invitation expired. Ask for a new one.",
        ),
        (
            "revoked",
            StatusCode::GONE,
            "This invitation was taken back. Ask for a new one.",
        ),
        (
            "accepted",
            StatusCode::GONE,
            "This invitation was already used.",
        ),
    ];

    for (code, status, message) in cases {
        let answer = test.create(code, &test.email("jane"), PASSWORD);
        assert_eq!((answer.status, answer.error()), (status, message), "{code}");
    }
}

fn refuses_an_email_that_has_an_account_and_keeps_the_code(test: &Test) {
    let answer = test.create(&test.code("a"), ADMIN_EMAIL, PASSWORD);

    assert_eq!(answer.status, StatusCode::CONFLICT);
    assert_eq!(
        test.create(&test.code("a"), &test.email("jane"), PASSWORD)
            .status,
        StatusCode::CREATED
    );
}

fn refuses_a_bad_email_password_or_device(test: &Test) {
    let code = test.code("a");
    let bad = [
        json!({ "code": code, "email": "jane", "password": PASSWORD, "device": "Mac" }),
        json!({ "code": code, "email": test.email("jane"), "password": "short", "device": "Mac" }),
        json!({ "code": code, "email": test.email("jane"), "password": PASSWORD, "device": " " }),
        json!({ "code": code, "email": test.email("jane"), "password": PASSWORD }),
        json!({ "code": code, "email": test.email("jane"), "password": PASSWORD, "device": "Mac", "admin": true }),
    ];

    for body in bad {
        let answer = test.call(Method::POST, "/v1/accounts", None, Some(body.clone()));
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert_eq!(
        test.create(&code, &test.email("jane"), PASSWORD).status,
        StatusCode::CREATED
    );
}

// --- Signing in -----------------------------------------------------------------------------

fn signs_in_with_the_right_password(test: &Test) {
    test.jane("jane");

    let answer = test.sign_in(&test.email("jane").to_uppercase(), PASSWORD);

    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    assert_eq!(answer.body["user"]["email"], test.email("jane"));
    let me = test.call(Method::GET, "/v1/me", Some(&token(&answer)), None);
    assert_eq!(me.status, StatusCode::OK);
}

fn refuses_a_wrong_password_and_an_unknown_email_alike(test: &Test) {
    test.jane("jane");

    let wrong = test.sign_in(&test.email("jane"), "not the password");
    let unknown = test.sign_in(&test.email("nobody"), PASSWORD);

    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        (unknown.status, unknown.error()),
        (wrong.status, wrong.error())
    );
    assert_eq!(wrong.error(), "The email or password is incorrect.");
}

fn holds_an_email_back_after_five_failures_in_a_row(test: &Test) {
    test.jane("jane");
    for _ in 0..5 {
        assert_eq!(
            test.sign_in(&test.email("jane"), "wrong").status,
            StatusCode::UNAUTHORIZED
        );
    }

    let held = test.sign_in(&test.email("jane"), PASSWORD);

    assert_eq!(held.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(
        held.retry_after
            .is_some_and(|seconds| seconds.parse::<u64>().is_ok_and(|s| s > 0 && s <= 60))
    );
    // Another address is not held back.
    test.create(&test.code("b"), &test.email("omar"), PASSWORD);
    assert_eq!(
        test.sign_in(&test.email("omar"), PASSWORD).status,
        StatusCode::CREATED
    );
}

fn clears_an_emails_failures_when_it_signs_in(test: &Test) {
    test.jane("jane");
    for _ in 0..4 {
        test.sign_in(&test.email("jane"), "wrong");
    }
    assert_eq!(
        test.sign_in(&test.email("jane"), PASSWORD).status,
        StatusCode::CREATED
    );

    for _ in 0..4 {
        test.sign_in(&test.email("jane"), "wrong");
    }
    assert_eq!(
        test.sign_in(&test.email("jane"), PASSWORD).status,
        StatusCode::CREATED
    );
}

fn holds_an_ip_back_after_fifty_failures_in_a_row(test: &Test) {
    for attempt in 0..50 {
        let answer = test.sign_in(&test.email(&format!("guess{attempt}")), "wrong");
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "attempt {attempt}");
    }

    let held = test.sign_in(&test.email("guess-last"), "wrong");

    assert_eq!(held.status, StatusCode::TOO_MANY_REQUESTS);
}

// --- Sessions -------------------------------------------------------------------------------

fn refuses_a_request_with_no_session_or_an_unknown_one(test: &Test) {
    for token in [None, Some("not-a-token"), Some("")] {
        let answer = test.call(Method::GET, "/v1/me", token, None);
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{token:?}");
        assert_eq!(answer.error(), "You're signed out. Sign in again.");
    }
}

fn signs_out(test: &Test) {
    let token = test.jane("jane");

    let out = test.call(Method::DELETE, "/v1/sessions/current", Some(&token), None);

    assert_eq!(out.status, StatusCode::NO_CONTENT);
    assert_eq!(
        test.call(Method::GET, "/v1/me", Some(&token), None).status,
        StatusCode::UNAUTHORIZED
    );
}

fn lists_the_users_sessions_marking_the_one_asking(test: &Test) {
    test.jane("jane");
    let second = token(&test.sign_in(&test.email("jane"), PASSWORD));

    let answer = test.call(Method::GET, "/v1/sessions", Some(&second), None);

    assert_eq!(answer.status, StatusCode::OK);
    let sessions = answer.body["sessions"]
        .as_array()
        .expect("a list of sessions");
    assert_eq!(sessions.len(), 2);
    let current: Vec<bool> = sessions
        .iter()
        .map(|session| session["current"] == true)
        .collect();
    assert_eq!(current.iter().filter(|current| **current).count(), 1);
    assert_eq!(
        sessions.first().map(|session| &session["device"]),
        Some(&json!("Mac"))
    );
}

fn ends_one_of_the_users_sessions_and_no_one_elses(test: &Test) {
    let first = test.jane("jane");
    let second = token(&test.sign_in(&test.email("jane"), PASSWORD));
    let sessions = test
        .call(Method::GET, "/v1/sessions", Some(&second), None)
        .body;
    let first_id = sessions["sessions"]
        .as_array()
        .and_then(|sessions| sessions.iter().find(|session| session["current"] == false))
        .and_then(|session| session["id"].as_str())
        .expect("the other session")
        .to_string();

    // Someone else can't end it.
    let omar = token(&test.create(&test.code("b"), &test.email("omar"), PASSWORD));
    let path = format!("/v1/sessions/{first_id}");
    assert_eq!(
        test.call(Method::DELETE, &path, Some(&omar), None).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.call(Method::GET, "/v1/me", Some(&first), None).status,
        StatusCode::OK
    );

    // Its user can.
    assert_eq!(
        test.call(Method::DELETE, &path, Some(&second), None).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.call(Method::GET, "/v1/me", Some(&first), None).status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        test.call(Method::GET, "/v1/me", Some(&second), None).status,
        StatusCode::OK
    );
}

// --- Changing a password --------------------------------------------------------------------

fn changes_the_password_and_ends_the_other_sessions(test: &Test) {
    let other = test.jane("jane");
    let current = token(&test.sign_in(&test.email("jane"), PASSWORD));
    let body = json!({ "current": PASSWORD, "password": "a brand new password" });

    let answer = test.call(Method::PUT, "/v1/me/password", Some(&current), Some(body));

    assert_eq!(answer.status, StatusCode::NO_CONTENT, "{answer:?}");
    assert_eq!(
        test.call(Method::GET, "/v1/me", Some(&current), None)
            .status,
        StatusCode::OK
    );
    assert_eq!(
        test.call(Method::GET, "/v1/me", Some(&other), None).status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        test.sign_in(&test.email("jane"), PASSWORD).status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        test.sign_in(&test.email("jane"), "a brand new password")
            .status,
        StatusCode::CREATED
    );
}

fn refuses_a_wrong_current_password_or_a_short_new_one(test: &Test) {
    let token = test.jane("jane");
    let change = |current: &str, password: &str| {
        let body = json!({ "current": current, "password": password });
        test.call(Method::PUT, "/v1/me/password", Some(&token), Some(body))
    };

    let wrong = change("not the password", "a brand new password");
    let short = change(PASSWORD, "short");

    assert_eq!(wrong.status, StatusCode::FORBIDDEN);
    assert_eq!(wrong.error(), "The current password is incorrect.");
    assert_eq!(short.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        test.sign_in(&test.email("jane"), PASSWORD).status,
        StatusCode::CREATED
    );
}

// --- Routing --------------------------------------------------------------------------------

fn answers_404_and_405_as_json(test: &Test) {
    let missing = test.call(Method::GET, "/v1/nope", None, None);
    let wrong_method = test.call(Method::GET, "/v1/accounts", None, None);

    assert_eq!(
        (missing.status, missing.error()),
        (StatusCode::NOT_FOUND, "Not found.")
    );
    assert_eq!(wrong_method.status, StatusCode::METHOD_NOT_ALLOWED);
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
        creates_an_account_with_an_account_invitation,
        joins_the_org_of_an_orgs_invitation,
        uses_an_invitation_once,
        makes_one_account_however_close_together_a_code_is_used,
        refuses_an_unknown_expired_or_revoked_code,
        refuses_an_email_that_has_an_account_and_keeps_the_code,
        refuses_a_bad_email_password_or_device,
        signs_in_with_the_right_password,
        refuses_a_wrong_password_and_an_unknown_email_alike,
        holds_an_email_back_after_five_failures_in_a_row,
        clears_an_emails_failures_when_it_signs_in,
        holds_an_ip_back_after_fifty_failures_in_a_row,
        refuses_a_request_with_no_session_or_an_unknown_one,
        signs_out,
        lists_the_users_sessions_marking_the_one_asking,
        ends_one_of_the_users_sessions_and_no_one_elses,
        changes_the_password_and_ends_the_other_sessions,
        refuses_a_wrong_current_password_or_a_short_new_one,
        answers_404_and_405_as_json,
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
