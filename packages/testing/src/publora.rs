//! A stand-in for Publora's API, for the publisher's tests (tests/publisher.rs): a small HTTP
//! server on a free port of this machine, which the tests' API sends to instead of Publora
//! (`PUBLORA_URL`), so nothing reaches Publora or LinkedIn. It answers as Publora does
//! (https://docs.publora.com), and keeps every request, for a test to check what was sent.
//!
//! Each test gives its org a key of its own, and reads back only what was sent with it
//! ([`Publora::sent_with`]). A key `refuse-<code>` is refused with that status, as Publora
//! refuses: `refuse-429` is LinkedIn limiting the account.
//!
//! | request                            | answer                                                    |
//! | ---------------------------------- | --------------------------------------------------------- |
//! | GET /api/v1/platform-connections   | `linkedin-jane`, `twitter-jane`, and `myspace-jane`, on a platform we don't publish to |
//! | POST /api/v1/linkedin-reactions    | `{ "success": true }`                                     |
//! | DELETE /api/v1/linkedin-reactions  | `{ "success": true }`                                     |
//! | POST /api/v1/linkedin-reshare      | `{ "reshare": { "id": "urn:li:share:9001" } }`            |
//! | POST /api/v1/linkedin-comments     | `{ "comment": { "commentUrn": "urn:li:comment:(<post>,9002)" } }` |

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Value, json};

/// One request Publora was sent.
#[derive(Debug, Clone)]
pub struct Sent {
    pub method: String,
    /// After `/api/v1/`: "linkedin-comments".
    pub path: String,
    pub body: Value,
}

/// The stand-in, serving until the tests end.
pub struct Publora {
    port: u16,
    sent: Arc<Mutex<Vec<(String, Sent)>>>,
}

impl Publora {
    /// Serves the stand-in on a free port.
    pub fn start() -> Publora {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port for the stand-in");
        let port = listener.local_addr().expect("its address").port();
        let sent = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&sent);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let kept = Arc::clone(&kept);
                thread::spawn(move || answer(stream, &kept));
            }
        });
        Publora { port, sent }
    }

    /// Where the API sends to: `http://127.0.0.1:<port>/api/v1`, as Publora's own address ends.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/api/v1", self.port)
    }

    /// What was sent with `key`, in the order it came.
    pub fn sent_with(&self, key: &str) -> Vec<Sent> {
        self.sent
            .lock()
            .expect("the requests are readable")
            .iter()
            .filter(|(with, _)| with == key)
            .map(|(_, sent)| sent.clone())
            .collect()
    }
}

/// Reads one request from `stream`, keeps it with its key, and answers it.
fn answer(stream: TcpStream, kept: &Mutex<Vec<(String, Sent)>>) {
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    // "POST /api/v1/linkedin-comments HTTP/1.1"
    let mut words = line.split_whitespace();
    let method = words.next().unwrap_or_default().to_string();
    let path = words
        .next()
        .unwrap_or_default()
        .trim_start_matches("/api/v1/")
        .to_string();
    let (mut key, mut length) = (String::new(), 0);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "x-publora-key" => key = value.trim().to_string(),
            "content-length" => length = value.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let (status, answer) = reply(&method, &path, &key, &body);
    kept.lock()
        .expect("the requests are writable")
        .push((key, Sent { method, path, body }));
    let answer = answer.to_string();
    let response = format!(
        "HTTP/1.1 {status} Stand-in\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{answer}",
        answer.len()
    );
    let _ = (&stream).write_all(response.as_bytes());
}

/// What Publora answers `method path` with `key` and `body`, as the table above says.
fn reply(method: &str, path: &str, key: &str, body: &Value) -> (u16, Value) {
    if let Some(code) = key.strip_prefix("refuse-") {
        return (
            code.parse().unwrap_or(500),
            json!({ "error": "refused by the stand-in" }),
        );
    }
    match (method, path) {
        ("GET", "platform-connections") => (
            200,
            json!({ "success": true, "connections": [
                { "platformId": "linkedin-jane", "displayName": "Jane Doe", "username": "jane",
                  "profileImageUrl": null, "profileUrl": "https://linkedin.com/in/jane",
                  "connectionStatus": "active" },
                { "platformId": "twitter-jane", "username": "jane" },
                { "platformId": "myspace-jane", "username": "jane" },
            ] }),
        ),
        ("POST" | "DELETE", "linkedin-reactions") => (200, json!({ "success": true })),
        ("POST", "linkedin-reshare") => (
            200,
            json!({ "success": true, "reshare": { "id": "urn:li:share:9001" } }),
        ),
        ("POST", "linkedin-comments") => {
            let post = body["postedId"].as_str().unwrap_or("urn:li:activity:0");
            (
                200,
                json!({ "success": true,
                        "comment": { "commentUrn": format!("urn:li:comment:({post},9002)") } }),
            )
        }
        _ => (404, json!({ "error": "no such endpoint" })),
    }
}
