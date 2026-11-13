//! People for the tests on orgs and their data (tests/orgs.rs, tests/leads.rs): each test has
//! its own number `n` and makes its accounts with the invitations seeded for it (5 digits each,
//! [`code`]), each made out to a person ("jane-n@example.com", …) who makes their own orgs, so
//! the tests run at once without meeting. Calls go from the test's own IP, in its file's
//! `subnet`, so no two tests share a throttle.

use std::sync::Arc;

use libtest_mimic::{Arguments, Trial};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use super::{Answer, Api, Bytes, sha256};

pub const PASSWORD: &str = "correct horse battery";

/// The people a test can make an account for, each with their own seeded invitation.
pub const PEOPLE: [&str; 5] = ["jane", "omar", "lina", "sami", "noor"];

/// Far in the future (2100-01-01), for invitations that stay open.
pub const OPEN_UNTIL: i64 = 4_102_444_800_000;

/// Test `n`'s account invitation for `person`: 5 digits, test 7's noor "00074" (the test, then
/// the person's place in [`PEOPLE`]), so no two meet in a file of up to 9,999 tests.
pub fn code(n: u32, person: &str) -> String {
    let place = PEOPLE
        .iter()
        .position(|name| *name == person)
        .unwrap_or_else(|| panic!("{person} is none of PEOPLE"));
    format!("{:05}", n * 10 + u32::try_from(place).expect("few people"))
}

/// Test `n`'s `person`'s email: "jane-7@example.com".
pub fn email(n: u32, person: &str) -> String {
    format!("{person}-{n}@example.com")
}

/// An account invitation per person per test, made out to their email, for `tests` tests.
pub fn seed(tests: u32) -> String {
    (1..=tests)
        .flat_map(|n| PEOPLE.map(|person| (code(n, person), email(n, person))))
        .map(|(code, email)| {
            format!(
                "INSERT INTO invitations (id, code_hash, email, created_at, expires_at)
                 VALUES ('account-{code}', '{}', '{email}', 0, {OPEN_UNTIL});\n",
                sha256(&code)
            )
        })
        .collect()
}

pub struct Test {
    pub api: Arc<Api>,
    pub n: u32,
    /// The second number of the test file's IPs: 10.<subnet>.…
    pub subnet: u8,
}

/// Someone signed in.
pub struct Person {
    pub token: String,
    pub id: String,
}

impl Test {
    pub fn ip(&self) -> String {
        format!("10.{}.{}.{}", self.subnet, self.n / 256, self.n % 256)
    }

    pub fn call(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Answer {
        self.api.call(method, path, &self.ip(), token, body)
    }

    /// This test's `person`'s email: jane → "jane-7@example.com".
    pub fn email(&self, person: &str) -> String {
        email(self.n, person)
    }

    /// `person` as who calls: `test.by(&jane).post(…)`.
    pub fn by<'a>(&'a self, person: &'a Person) -> As<'a> {
        As { test: self, person }
    }

    /// Makes `name`'s account with their own invitation, signed in.
    pub fn person(&self, name: &str) -> Person {
        let answer = self.call(
            Method::POST,
            "/v1/accounts",
            None,
            Some(json!({
                "code": code(self.n, name),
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
pub struct As<'a> {
    test: &'a Test,
    person: &'a Person,
}

impl As<'_> {
    pub fn get(&self, path: &str) -> Answer {
        self.test
            .call(Method::GET, path, Some(&self.person.token), None)
    }

    pub fn post(&self, path: &str, body: Value) -> Answer {
        self.test
            .call(Method::POST, path, Some(&self.person.token), Some(body))
    }

    pub fn put(&self, path: &str, body: Value) -> Answer {
        self.test
            .call(Method::PUT, path, Some(&self.person.token), Some(body))
    }

    pub fn delete(&self, path: &str) -> Answer {
        self.test
            .call(Method::DELETE, path, Some(&self.person.token), None)
    }

    /// Posts `bytes` of type `mime` to `path`, as a file's upload is: its answer, as JSON (an
    /// empty body as `Value::Null`).
    pub fn upload(&self, path: &str, mime: &str, bytes: Vec<u8>) -> Answer {
        self.send_bytes(Method::POST, path, mime, bytes)
    }

    /// Like [`upload`](Self::upload), with `method`: `PUT /v1/me/picture` sets a picture.
    pub fn send_bytes(&self, method: Method, path: &str, mime: &str, bytes: Vec<u8>) -> Answer {
        let answer = self.test.api.call_bytes(
            method,
            path,
            &self.test.ip(),
            &self.person.token,
            &[("Content-Type", mime)],
            Some(bytes),
        );
        let text = String::from_utf8(answer.body).expect("the answer is text");
        Answer {
            status: answer.status,
            body: serde_json::from_str(&text).unwrap_or(Value::Null),
            retry_after: None,
        }
    }

    /// Gets the bytes at `path`, those of `range` (`"bytes=0-9"`) if given.
    pub fn download(&self, path: &str, range: Option<&str>) -> Bytes {
        let headers: Vec<(&str, &str)> = range.map(|range| ("Range", range)).into_iter().collect();
        self.test.api.call_bytes(
            Method::GET,
            path,
            &self.test.ip(),
            &self.person.token,
            &headers,
            None,
        )
    }

    /// Creates the org `name`, and its id.
    pub fn org(&self, name: &str) -> String {
        let answer = self.post("/v1/orgs", json!({ "name": name }));
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        text(&answer.body["id"])
    }

    /// Makes an invitation to `org` for `email` with `role`, and its code.
    pub fn invite(&self, org: &str, email: &str, role: &str) -> String {
        let answer = self.post(
            &format!("/v1/orgs/{org}/invitations"),
            json!({ "email": email, "role": role }),
        );
        assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
        text(&answer.body["code"])
    }

    /// Joins with `code`.
    pub fn join(&self, code: &str) -> Answer {
        self.post("/v1/invitations/accept", json!({ "code": code }))
    }

    /// The roles of `org`'s members, by user id.
    pub fn roles(&self, org: &str) -> Vec<(String, String)> {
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

pub fn text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("not text: {value}"))
        .to_string()
}

/// One test, run with its own [`Test`].
pub type Run = fn(&Test);

/// Each test function with its name, written once: `tests![signs_out]` →
/// `[("signs_out", signs_out)]`.
#[macro_export]
macro_rules! tests {
    ($($test:ident),+ $(,)?) => {
        [$((stringify!($test), $test as $crate::people::Run)),+]
    };
}

/// Serves the API, seeded with invitations for every test, and runs `tests`, each with its own
/// number, from IPs in `subnet`.
pub fn run(subnet: u8, tests: &[(&'static str, Run)]) {
    let arguments = Arguments::from_args();
    let count = u32::try_from(tests.len()).expect("a test file holds few tests");
    let api = Arc::new(Api::start(&seed(count)));

    let trials = tests
        .iter()
        .zip(1..)
        .map(|(&(name, run), n)| {
            let test = Test {
                api: Arc::clone(&api),
                n,
                subnet,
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
