//! The account routes (src/accounts.rs), called over HTTP on the real build (packages/testing):
//! reading an invitation's code, creating an account with it, signing in and out, sessions,
//! changing a password, and every refusal. Run with `cargo test` in api/ (or `pnpm api test`);
//! the first run builds the API, which takes a minute.
//!
//! Each test is named for what it shows, and uses its own number `n`: its accounts' emails
//! ("jane-n@example.com"), its IP ("10.0.0.n") and the invitations seeded for it (5 digits, the
//! test then the slot: test 7's "b" is "00071"), so the tests run at once without meeting.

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

/// Each test's invitations, by slot: their letter, and whom they are made out to.
/// - "a": an account invitation for jane;
/// - "b": an account invitation for omar;
/// - "c": an account invitation for Acme's admin, who has an account already;
/// - "m": Acme's invitation for omar, as a member.
const SLOTS: [&str; 4] = ["a", "b", "c", "m"];

/// Codes no test makes: an expired, a revoked and a used invitation.
const EXPIRED: &str = "99990";
const REVOKED: &str = "99991";
const ACCEPTED: &str = "99992";

/// The rows the tests start from: Acme and its admin, and invitations of every kind, each test's
/// own. The API keeps only their codes' SHA-256.
fn seed() -> String {
    let mut sql = format!(
        "INSERT INTO users (id, email, password, created_at, updated_at)
         VALUES ('admin', '{ADMIN_EMAIL}', '{}', 0, 0);
         INSERT INTO orgs (id, name, created_at, updated_at) VALUES ('acme', 'Acme', 0, 0);
         INSERT INTO members (org_id, user_id, role, created_at, updated_at)
         VALUES ('acme', 'admin', 'admin', 0, 0);\n",
        argon2id(ADMIN_PASSWORD)
    );
    let invitation = |code: &str, email: &str, org: &str, expires: i64, end: &str| {
        let (org, role, by) = match org {
            "acme" => ("'acme'", "'member'", "'admin'"),
            _ => ("NULL", "NULL", "NULL"),
        };
        format!(
            "INSERT INTO invitations (id, code_hash, email, org_id, role, created_by, created_at,
                                      expires_at, accepted_by, accepted_at, revoked_at)
             VALUES ('{code}', '{}', '{email}', {org}, {role}, {by}, 0, {expires}, {end});\n",
            sha256(code)
        )
    };
    let open = "NULL, NULL, NULL";
    for n in 1..=30 {
        let test = Test { api: None, n };
        sql += &invitation(&test.code("a"), &test.email("jane"), "", OPEN_UNTIL, open);
        sql += &invitation(&test.code("b"), &test.email("omar"), "", OPEN_UNTIL, open);
        sql += &invitation(&test.code("c"), ADMIN_EMAIL, "", OPEN_UNTIL, open);
        sql += &invitation(
            &test.code("m"),
            &test.email("omar"),
            "acme",
            OPEN_UNTIL,
            open,
        );
    }
    sql += &invitation(EXPIRED, "x@example.com", "", 1, open);
    sql += &invitation(REVOKED, "x@example.com", "", OPEN_UNTIL, "NULL, NULL, 5");
    sql += &invitation(ACCEPTED, ADMIN_EMAIL, "", OPEN_UNTIL, "'admin', 5, NULL");
    sql
}

/// What a test calls the API with: its number, for its emails, IP and invitations. Seeding
/// reads only the number, before the API runs.
struct Test {
    api: Option<Arc<Api>>,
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

    /// This test's invitation in `slot` ([`SLOTS`]): test 7's "b" → "00071".
    fn code(&self, slot: &str) -> String {
        let place = SLOTS
            .iter()
            .position(|letter| *letter == slot)
            .unwrap_or_else(|| panic!("{slot} is none of SLOTS"));
        format!(
            "{:05}",
            self.n * 10 + u32::try_from(place).expect("few slots")
        )
    }

    fn api(&self) -> &Api {
        self.api.as_deref().expect("the API runs")
    }

    fn call(&self, method: Method, path: &str, token: Option<&str>, body: Option<Value>) -> Answer {
        self.api().call(method, path, &self.ip(), token, body)
    }

    /// What `code` is for.
    fn look_up(&self, code: &str) -> Answer {
        let body = json!({ "code": code });
        self.call(Method::POST, "/v1/invitations/lookup", None, Some(body))
    }

    /// Creates the account the invitation `code` is made out to.
    fn create(&self, code: &str, password: &str) -> Answer {
        let body = json!({ "code": code, "password": password, "device": "Mac" });
        self.call(Method::POST, "/v1/accounts", None, Some(body))
    }

    /// Signs `email` in.
    fn sign_in(&self, email: &str, password: &str) -> Answer {
        let body = json!({ "email": email, "password": password, "device": "Mac" });
        self.call(Method::POST, "/v1/sessions", None, Some(body))
    }

    /// Makes jane's account with this test's invitation "a", and its session's token.
    fn jane(&self) -> String {
        let answer = self.create(&self.code("a"), PASSWORD);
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

fn tells_whom_a_code_is_for_before_it_is_used(test: &Test) {
    let account = test.look_up(&test.code("a"));
    let org = test.look_up(&format!(" {} ", test.code("m")));

    assert_eq!(account.status, StatusCode::OK, "{account:?}");
    assert_eq!(
        account.body,
        json!({ "email": test.email("jane"), "org": null, "role": null, "hasAccount": false })
    );
    assert_eq!(
        org.body,
        json!({
            "email": test.email("omar"),
            "org": { "id": "acme", "name": "Acme" },
            "role": "member",
            "hasAccount": false,
        })
    );
    assert_eq!(test.look_up(&test.code("c")).body["hasAccount"], true);
}

fn creates_the_account_an_account_invitation_is_for(test: &Test) {
    let answer = test.create(&test.code("a"), PASSWORD);

    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    assert_eq!(answer.body["user"]["email"], test.email("jane"));
    assert_eq!(answer.body["orgId"], Value::Null);
    assert_eq!(token(&answer).len(), 43);

    // Named by its email's local part: jane-2@example.com → "jane-2".
    let named = format!("jane-{}", test.n);
    assert_eq!(answer.body["user"]["name"], named);
    let me = test.call(Method::GET, "/v1/me", Some(&token(&answer)), None);
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["email"], test.email("jane"));
    assert_eq!(me.body["name"], named);
    assert_eq!(me.body["id"], answer.body["user"]["id"]);
}

fn joins_the_org_of_an_orgs_invitation(test: &Test) {
    let answer = test.create(&test.code("m"), PASSWORD);

    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    assert_eq!(answer.body["orgId"], "acme");
    assert_eq!(answer.body["user"]["email"], test.email("omar"));
}

fn uses_an_invitation_once(test: &Test) {
    test.jane();

    let again = test.create(&test.code("a"), PASSWORD);

    assert_eq!(again.status, StatusCode::GONE);
    assert_eq!(again.error(), "This invitation was already used.");
    assert_eq!(test.look_up(&test.code("a")).status, StatusCode::GONE);
}

fn makes_one_account_however_close_together_a_code_is_used(test: &Test) {
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let api = Arc::clone(test.api.as_ref().expect("the API runs"));
            let (code, ip) = (test.code("a"), test.ip());
            std::thread::spawn(move || {
                let body = json!({ "code": code, "password": PASSWORD, "device": "Mac" });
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
        statuses.iter().all(
            |status| [StatusCode::CREATED, StatusCode::GONE, StatusCode::CONFLICT].contains(status)
        ),
        "{statuses:?}"
    );
}

fn refuses_an_unknown_expired_or_revoked_code(test: &Test) {
    let cases = [
        (
            "12a45",
            StatusCode::NOT_FOUND,
            "No invitation has this code. Check all 5 digits.",
        ),
        (
            EXPIRED,
            StatusCode::GONE,
            "This invitation expired. Ask for a new one.",
        ),
        (
            REVOKED,
            StatusCode::GONE,
            "This invitation was taken back. Ask for a new one.",
        ),
        (
            ACCEPTED,
            StatusCode::GONE,
            "This invitation was already used.",
        ),
    ];

    for (code, status, message) in cases {
        let answer = test.create(code, PASSWORD);
        assert_eq!((answer.status, answer.error()), (status, message), "{code}");
        assert_eq!(test.look_up(code).status, status, "{code}");
    }
}

fn refuses_an_email_that_has_an_account_and_keeps_the_code(test: &Test) {
    let answer = test.create(&test.code("c"), PASSWORD);

    assert_eq!(answer.status, StatusCode::CONFLICT);
    assert_eq!(
        answer.error(),
        "An account with this email already exists. Sign in, then accept the code."
    );
    assert_eq!(test.look_up(&test.code("c")).status, StatusCode::OK);
}

fn refuses_a_bad_password_or_device_or_an_email_of_ones_own(test: &Test) {
    let code = test.code("a");
    let bad = [
        json!({ "code": code, "password": "short", "device": "Mac" }),
        json!({ "code": code, "password": PASSWORD, "device": " " }),
        json!({ "code": code, "password": PASSWORD }),
        json!({ "code": code, "email": test.email("omar"), "password": PASSWORD, "device": "Mac" }),
        json!({ "code": code, "password": PASSWORD, "device": "Mac", "admin": true }),
    ];

    for body in bad {
        let answer = test.call(Method::POST, "/v1/accounts", None, Some(body.clone()));
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert_eq!(test.create(&code, PASSWORD).status, StatusCode::CREATED);
}

// --- Signing in -----------------------------------------------------------------------------

fn signs_in_with_the_right_password(test: &Test) {
    test.jane();

    let answer = test.sign_in(&test.email("jane").to_uppercase(), PASSWORD);

    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    assert_eq!(answer.body["user"]["email"], test.email("jane"));
    let me = test.call(Method::GET, "/v1/me", Some(&token(&answer)), None);
    assert_eq!(me.status, StatusCode::OK);
}

fn refuses_a_wrong_password_and_an_unknown_email_alike(test: &Test) {
    test.jane();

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
    test.jane();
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
    test.create(&test.code("b"), PASSWORD);
    assert_eq!(
        test.sign_in(&test.email("omar"), PASSWORD).status,
        StatusCode::CREATED
    );
}

fn clears_an_emails_failures_when_it_signs_in(test: &Test) {
    test.jane();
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
    let token = test.jane();

    let out = test.call(Method::DELETE, "/v1/sessions/current", Some(&token), None);

    assert_eq!(out.status, StatusCode::NO_CONTENT);
    assert_eq!(
        test.call(Method::GET, "/v1/me", Some(&token), None).status,
        StatusCode::UNAUTHORIZED
    );
}

fn lists_the_users_sessions_marking_the_one_asking(test: &Test) {
    test.jane();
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
    let first = test.jane();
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
    let omar = token(&test.create(&test.code("b"), PASSWORD));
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
    let other = test.jane();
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
    let token = test.jane();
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

// --- Changing one's details -----------------------------------------------------------------

fn changes_the_users_name_trimmed_keeping_what_is_left_out(test: &Test) {
    let token = test.jane();
    let update = |body: Value| test.call(Method::PUT, "/v1/me", Some(&token), Some(body));

    let renamed = update(json!({ "name": "  Jane Doe " }));
    let unchanged = update(json!({}));

    assert_eq!(renamed.status, StatusCode::OK, "{renamed:?}");
    assert_eq!(renamed.body["name"], "Jane Doe");
    assert_eq!(renamed.body["email"], test.email("jane"));
    assert_eq!(unchanged.status, StatusCode::OK, "{unchanged:?}");
    assert_eq!(unchanged.body["name"], "Jane Doe", "kept");
    let me = test.call(Method::GET, "/v1/me", Some(&token), None);
    assert_eq!(me.body["name"], "Jane Doe");
}

fn refuses_a_blank_or_long_name_an_unknown_field_or_no_session(test: &Test) {
    let token = test.jane();
    let update =
        |token: Option<&str>, body: Value| test.call(Method::PUT, "/v1/me", token, Some(body));

    let blank = update(Some(&token), json!({ "name": "   " }));
    let long = update(Some(&token), json!({ "name": "j".repeat(101) }));
    let unknown = update(Some(&token), json!({ "email": "jane@elsewhere.com" }));
    let signed_out = update(None, json!({ "name": "Jane Doe" }));

    assert_eq!(blank.status, StatusCode::BAD_REQUEST);
    assert_eq!(blank.error(), "Your name can't be blank.");
    assert_eq!(long.status, StatusCode::BAD_REQUEST);
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);
    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    let me = test.call(Method::GET, "/v1/me", Some(&token), None);
    assert_eq!(me.body["name"], format!("jane-{}", test.n), "kept");
    assert_eq!(me.body["email"], test.email("jane"), "kept");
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

/// `GET /health` answers with no session, and counts every migration the tests' D1 applied:
/// each file of migrations/, 31 with 0031_paces.sql.
fn answers_its_health_with_no_session(test: &Test) {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
    let files = std::fs::read_dir(folder)
        .expect("migrations/ is read")
        .filter(|entry| {
            let name = entry.as_ref().expect("an entry").file_name();
            name.to_string_lossy().ends_with(".sql")
        })
        .count();

    let health = test.call(Method::GET, "/health", None, None);

    assert_eq!(health.status, StatusCode::OK, "{health:?}");
    assert_eq!(health.body, json!({ "ok": true, "migrations": files }));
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
        tells_whom_a_code_is_for_before_it_is_used,
        creates_the_account_an_account_invitation_is_for,
        joins_the_org_of_an_orgs_invitation,
        uses_an_invitation_once,
        makes_one_account_however_close_together_a_code_is_used,
        refuses_an_unknown_expired_or_revoked_code,
        refuses_an_email_that_has_an_account_and_keeps_the_code,
        refuses_a_bad_password_or_device_or_an_email_of_ones_own,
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
        changes_the_users_name_trimmed_keeping_what_is_left_out,
        refuses_a_blank_or_long_name_an_unknown_field_or_no_session,
        answers_404_and_405_as_json,
        answers_its_health_with_no_session,
    ];
    let trials = tests
        .into_iter()
        .zip(1..)
        .map(|((name, run), n)| {
            let test = Test {
                api: Some(Arc::clone(&api)),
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
