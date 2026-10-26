//! A stand-in for GitHub's GraphQL API, for the tests of the agent's questions of GitHub
//! (api/tests/github.rs): a small HTTP server on a free port of this machine, which the tests'
//! API asks instead of GitHub (`GITHUB_URL`), so nothing reaches GitHub. It keeps every request,
//! for a test to check what was asked with which token, and answers each by echoing it back.
//!
//! | token          | `POST /graphql` answers                                                 |
//! | -------------- | ----------------------------------------------------------------------- |
//! | any            | 200 `{ "data": { "asked": <the body> }, "errors": [] }`                  |
//! | `refuse-401`   | 401 `{ "message": "Bad credentials" }`, as GitHub refuses a bad token   |
//! | `refuse-<n>`   | `n` `{ "message": "Refused by the stand-in" }`                          |
//!
//! Each test gives its org a token of its own, and reads back only what was asked with it
//! ([`Github::asked_with`]).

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

/// What the stand-in keeps while it serves: its port, and every request with its token.
struct State {
    port: u16,
    asked: Mutex<Vec<(String, Asked)>>,
}

/// The stand-in, serving until the tests end.
pub struct Github {
    state: Arc<State>,
}

impl Github {
    /// Serves the stand-in on a free port.
    pub fn start() -> Github {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port for the stand-in");
        let port = listener.local_addr().expect("its address").port();
        let state = Arc::new(State {
            port,
            asked: Mutex::new(Vec::new()),
        });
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
    let mut body = vec![0; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

    let (status, answer) = reply(&token, &body);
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
/// question echoed back as its data.
fn reply(token: &str, body: &Value) -> (u16, Value) {
    match token.strip_prefix("refuse-") {
        Some("401") => (401, json!({ "message": "Bad credentials" })),
        Some(code) => (
            code.parse().unwrap_or(500),
            json!({ "message": "Refused by the stand-in" }),
        ),
        None => (200, json!({ "data": { "asked": body }, "errors": [] })),
    }
}
