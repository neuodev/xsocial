//! A stand-in for GitHub's GraphQL and REST APIs, for the tests of what the API asks GitHub
//! (api/tests/github.rs, pulls.rs, diffs.rs): a small HTTP server on a free port of this machine,
//! which the tests' API asks instead of GitHub (`GITHUB_URL`), so nothing reaches GitHub. It
//! keeps every request, for a test to check what was asked with which token.
//!
//! | token          | answers                                                                 |
//! | -------------- | ----------------------------------------------------------------------- |
//! | one answered   | 200 with the answer [`Github::answer`] gave it: for a GraphQL query holding its words, or a REST request that is them exactly |
//! | `refuse-401`   | 401 `{ "message": "Bad credentials" }`, as GitHub refuses a bad token   |
//! | `refuse-<n>`   | `n` `{ "message": "Refused by the stand-in" }`                          |
//! | any, a GET     | 404 `{ "message": "Not Found" }`, as GitHub says of what isn't there    |
//! | any, `POST /graphql` | 200 `{ "data": { "asked": <the body> }, "errors": [] }`           |
//!
//! Each test gives its org a token of its own, and reads back only what was asked with it
//! ([`Github::asked_with`]). A test that needs GitHub's own answers gives them for its token:
//! `github.answer(&token, "search(", page)`, `github.answer(&token, "GET /repos/acme/app/pulls/118",
//! pull)`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Value, json};

/// One request GitHub was sent.
#[derive(Debug, Clone)]
pub struct Asked {
    /// "POST /graphql".
    pub request: String,
    /// Who it said it was: GitHub refuses a request with no `User-Agent`.
    pub user_agent: String,
    /// Its JSON body: `{ "query": …, "variables": …, "operationName": … }`.
    pub body: Value,
}

/// What the stand-in keeps while it serves: its port, every request with its token, and the
/// answers the tests gave it.
struct State {
    port: u16,
    asked: Mutex<Vec<(String, Asked)>>,
    answers: Mutex<Vec<Answer>>,
}

/// What to answer a query asked with `token` whose text holds `words`.
struct Answer {
    token: String,
    words: String,
    body: Value,
}

/// The stand-in, serving until the tests end.
pub struct Github {
    state: Arc<State>,
}

impl Github {
    /// Serves the stand-in on a free port.
    pub fn start() -> Github {
        // Port 0: the system picks a free one, read back for the API to be told.
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port for the stand-in");
        let port = listener.local_addr().expect("its address").port();
        let state = Arc::new(State {
            port,
            asked: Mutex::new(Vec::new()),
            answers: Mutex::new(Vec::new()),
        });
        // Each request answered on a thread of its own, sharing the state, until the tests end.
        let serving = Arc::clone(&state);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let serving = Arc::clone(&serving);
                thread::spawn(move || answer(stream, &serving));
            }
        });
        Github { state }
    }

    /// Where the API asks: `http://127.0.0.1:<port>`, as GitHub's `https://api.github.com`.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.state.port)
    }

    /// Answers `body` (200) to each GraphQL query asked with `token` whose text holds `words`, or
    /// each REST request that is `words` exactly, as GitHub would:
    /// `answer(&token, "search(", json!({ "data": { "search": { … } } }))`,
    /// `answer(&token, "GET /repos/acme/app/pulls/118", json!({ "head": … }))`. The first given
    /// whose words match answers; a query none matches is echoed back, a GET none matches is 404.
    pub fn answer(&self, token: &str, words: &str, body: Value) {
        self.state
            .answers
            .lock()
            .expect("the answers are writable")
            .push(Answer {
                token: token.to_string(),
                words: words.to_string(),
                body,
            });
    }

    /// What was asked with `token`, in the order it came.
    pub fn asked_with(&self, token: &str) -> Vec<Asked> {
        self.state
            .asked
            .lock()
            .expect("the requests are readable")
            .iter()
            .filter(|(with, _)| with == token)
            .map(|(_, asked)| asked.clone())
            .collect()
    }
}

/// Reads one request from `stream`, keeps it, and answers it as the table above says.
fn answer(stream: TcpStream, state: &State) {
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    // "POST /graphql HTTP/1.1" → "POST /graphql".
    let request: Vec<&str> = line.split_whitespace().take(2).collect();
    let request = request.join(" ");

    // Its headers: the token it came with ("Bearer <token>"), who it said it was, and how long
    // its body is.
    let (mut token, mut user_agent, mut length) = (String::new(), String::new(), 0);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "authorization" => token = value.strip_prefix("Bearer ").unwrap_or(value).to_string(),
            "user-agent" => user_agent = value.to_string(),
            "content-length" => length = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    // Its body, exactly as long as it said, read as JSON (null when it isn't).
    let mut body = vec![0; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

    // Kept for the test to read back, then answered and the connection closed.
    let (status, answer) = reply(state, &request, &token, &body);
    let asked = Asked {
        request,
        user_agent,
        body,
    };
    state
        .asked
        .lock()
        .expect("the requests are writable")
        .push((token, asked));
    let answer = answer.to_string();
    let response = format!(
        "HTTP/1.1 {status} Stand-in\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{answer}",
        answer.len()
    );
    let _ = (&stream).write_all(response.as_bytes());
}

/// What GitHub answers `body` asked with `token`: refused for a token `refuse-<code>`, else the
/// answer a test gave for its words, else the question echoed back as its data.
fn reply(state: &State, request: &str, token: &str, body: &Value) -> (u16, Value) {
    // A test's answer, for its token and a GraphQL query holding its words ("search("), or a
    // REST request that is them exactly ("GET /repos/acme/app/pulls/118": not its files').
    let query = body["query"].as_str().unwrap_or_default();
    let given = state
        .answers
        .lock()
        .expect("the answers are readable")
        .iter()
        .find(|answer| {
            answer.token == token && (query.contains(&answer.words) || request == answer.words)
        })
        .map(|answer| answer.body.clone());
    if let Some(given) = given {
        return (200, given);
    }

    // A refusal its token asks for; nothing at a REST address no test answered, as GitHub says
    // of what isn't there; or the GraphQL question echoed back.
    match token.strip_prefix("refuse-") {
        Some("401") => (401, json!({ "message": "Bad credentials" })),
        Some(code) => (
            code.parse().unwrap_or(500),
            json!({ "message": "Refused by the stand-in" }),
        ),
        None if request.starts_with("GET ") => (404, json!({ "message": "Not Found" })),
        None => (200, json!({ "data": { "asked": body }, "errors": [] })),
    }
}
