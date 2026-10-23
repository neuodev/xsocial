//! The real API, for the tests that call it over HTTP, the API's own (api/tests/) and the
//! desktop's (its cloud tests): the build `wrangler dev` makes and serves (api/src/, compiled to
//! WebAssembly, run by workerd as on Cloudflare), with its own local D1 in a fresh folder, the
//! migrations applied and the test's rows seeded. Nothing reaches Cloudflare.
//!
//! [`Api::start`] does all of that, once per test file; dropping the [`Api`] stops `wrangler dev`
//! and removes the folder, however the tests ended. Each test then makes its own accounts (its
//! own emails) and calls from its own IP (`CF-Connecting-IP`), so tests running at once never
//! share a row or a throttle.
//!
//! Only ever a dev-dependency: no app ships it. Needs Node and the API's packages
//! (`pnpm install`), as `pnpm api dev` does.

pub mod collected;
pub mod people;
pub mod publora;

/// The key the tests' API seals the org's secrets under: base64 of 32 bytes, used nowhere else.
pub const SECRETS_KEY: &str = "dGVzdHMtb25seS1rZXkteHNvY2lhbC1zZWNyZXRzISE=";

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, thread};

use reqwest::blocking::Client;
use reqwest::{Method, StatusCode};
use serde_json::Value;

/// The API, served by `wrangler dev` until dropped.
pub struct Api {
    base: String,
    client: Client,
    /// The stand-in it sends to instead of Publora.
    pub publora: publora::Publora,
    wrangler: Child,
    folder: PathBuf,
}

/// What a call answered.
#[derive(Debug)]
pub struct Answer {
    pub status: StatusCode,
    /// The JSON body; `Value::Null` when it had none (204).
    pub body: Value,
    /// The `Retry-After` header, for a 429.
    pub retry_after: Option<String>,
}

impl Answer {
    /// The body's `error`, a refusal's message.
    pub fn error(&self) -> &str {
        self.body["error"].as_str().unwrap_or_default()
    }
}

impl Api {
    /// Builds and serves the API on a free port, its D1 migrated and then seeded with `seed`
    /// (SQL). Waits until it answers, up to five minutes for a first build.
    pub fn start(seed: &str) -> Api {
        // The API's folder, beside this crate's: packages/testing → api.
        let crate_folder = &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api");
        let folder = std::env::temp_dir().join(format!("xsocial-api-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("the test's folder is made");
        let persist = folder.join("state");
        let persist = persist.to_str().expect("the folder's path is text");

        wrangler(
            crate_folder,
            &[
                "d1",
                "migrations",
                "apply",
                "xsocial",
                "--local",
                "--persist-to",
                persist,
            ],
        );
        let seed_file = folder.join("seed.sql");
        fs::write(&seed_file, seed).expect("the seed is written");
        wrangler(
            crate_folder,
            &[
                "d1",
                "execute",
                "xsocial",
                "--local",
                "--yes",
                "--persist-to",
                persist,
                "--file",
                seed_file.to_str().expect("the seed's path is text"),
            ],
        );

        let publora = publora::Publora::start();
        let port = free_port().to_string();
        let inspector = free_port().to_string();
        let wrangler = pnpm(crate_folder)
            .args([
                "exec",
                "wrangler",
                "dev",
                "--ip",
                "127.0.0.1",
                "--port",
                &port,
            ])
            .args(["--inspector-port", &inspector, "--persist-to", persist])
            // The key the org's secrets are sealed under (src/cipher.rs), as the deployed Worker
            // has it from `wrangler secret put`: a test's own, base64 of 32 bytes.
            .args(["--var", &format!("SECRETS_KEY:{SECRETS_KEY}")])
            // Publora, as a stand-in on this machine (support/publora.rs).
            .args(["--var", &format!("PUBLORA_URL:{}", publora.url())])
            .args([
                "--log-level",
                "error",
                "--show-interactive-dev-session=false",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .expect("wrangler dev starts");

        let api = Api {
            base: format!("http://127.0.0.1:{port}"),
            client: Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .expect("the HTTP client is made"),
            publora,
            wrangler,
            folder,
        };
        api.wait_until_up();
        api
    }

    /// Where it is served: `http://127.0.0.1:<port>`.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// Calls `method path`, from `ip`, signed in with `token` if given, with `body` as JSON if
    /// given.
    pub fn call(
        &self,
        method: Method,
        path: &str,
        ip: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Answer {
        let mut request = self
            .client
            .request(method, format!("{}{path}", self.base))
            .header("CF-Connecting-IP", ip);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().expect("the API answers");
        let status = response.status();
        let retry_after = response
            .headers()
            .get("Retry-After")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let text = response.text().expect("the body is text");
        let body = if text.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or_else(|_| panic!("not JSON: {text}"))
        };
        Answer {
            status,
            body,
            retry_after,
        }
    }

    /// Polls until the API answers anything (a 404 at `/` will do).
    fn wait_until_up(&self) {
        let deadline = Instant::now() + Duration::from_secs(300);
        while Instant::now() < deadline {
            if self.client.get(&self.base).send().is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(500));
        }
        panic!("wrangler dev didn't serve the API within five minutes");
    }
}

impl Drop for Api {
    /// Stops `wrangler dev` and every process it started (workerd), then removes the folder.
    fn drop(&mut self) {
        stop(&mut self.wrangler);
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// `pnpm`, in the API's folder, its process in a group of its own, so stopping it stops the
/// processes it starts too (Node, then workerd).
fn pnpm(folder: &Path) -> Command {
    let mut command = Command::new("pnpm");
    command.current_dir(folder);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
}

/// Runs `wrangler <args>` to the end, failing the tests if it fails.
fn wrangler(folder: &Path, args: &[&str]) {
    let output = pnpm(folder)
        .args(["exec", "wrangler"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("wrangler runs");
    assert!(
        output.status.success(),
        "wrangler {} failed:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Stops `child`'s whole process group, asking first (SIGTERM, so wrangler stops workerd), then
/// forcing it after five seconds.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    {
        let group = format!("-{}", child.id());
        signal(&group, "-TERM");
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && !matches!(child.try_wait(), Ok(Some(_))) {
            thread::sleep(Duration::from_millis(100));
        }
        // Whatever of the group is still running (workerd, if wrangler left it), however long it
        // took to stop: none, usually, and `kill` saying so is nothing to show.
        signal(&group, "-KILL");
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Sends `signal` ("-TERM") to the process group `group` ("-123"), quietly: the group may
/// already be gone.
#[cfg(unix)]
fn signal(group: &str, signal: &str) {
    let _ = Command::new("kill")
        .args([signal, "--", group])
        .stderr(Stdio::null())
        .status();
}

/// A port nothing listens on now, for wrangler to take.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port is found")
        .port()
}

/// The SHA-256 of `text` in hex, as the API keeps codes and tokens (src/secrets.rs).
pub fn sha256(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The Argon2id hash the API stores for `password`, with its parameters (src/password.rs, 4 MiB,
/// 1 pass, 1 lane) and a fixed salt.
pub fn argon2id(password: &str) -> String {
    use argon2::password_hash::PasswordHasher;
    use argon2::{Algorithm, Argon2, Params, Version};
    let params = Params::new(4096, 1, 1, None).expect("the API's parameters are valid");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_with_salt(password.as_bytes(), b"saltsaltsaltsalt")
        .expect("the password hashes")
        .to_string()
}
