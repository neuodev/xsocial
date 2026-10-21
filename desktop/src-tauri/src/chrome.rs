//! The Xsocial Chrome extension's way into the app: Chrome's "native messaging". Chrome starts
//! this executable itself when the extension's side panel connects, and talks to it over stdio.
//! Like `xsocial --mcp` (src/bridge.rs), it holds no data: it relays to the running app's MCP
//! server (src/mcp.rs) over the private channel (src/ipc.rs), starting the app if it is not
//! running. So the extension calls the same tools Claude does, and nothing listens on the
//! network.
//!
//! The one difference from the MCP bridge is framing. Chrome sends and expects each message as
//! a 4-byte length, in the machine's byte order (little-endian on every Mac and PC we ship
//! to), then that many bytes of JSON; the app's channel carries one JSON message per line:
//!
//! ```text
//! Chrome → here:  [0x10 0x00 0x00 0x00] {"jsonrpc":"2.0"}   (16 bytes of JSON)
//! here → app:     {"jsonrpc":"2.0"}\n
//! ```
//!
//! Chrome only starts hosts it knows: at every launch the app writes a manifest naming this
//! executable and allowing only the Xsocial extension ([`register`]).

use std::io;
use std::path::PathBuf;

use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
    split,
};

use crate::channel::{CURRENT, Channel};
use crate::{bridge, ipc};

/// The name the extension connects to, `chrome.runtime.connectNative("net.neuodev.xsocial")`.
/// It is the app's identifier, so the dev build registers a host of its own,
/// `net.neuodev.xsocial.dev`, which only the dev extension connects to (channel.rs).
const HOST: &str = CURRENT.identifier();

/// The largest message Chrome sends a host is 64 MiB; a longer length is garbage, refused
/// before allocating for it.
const MAX_MESSAGE: u32 = 64 * 1024 * 1024;

/// The largest message Chrome takes from a host: 1 MB. Chrome closes the connection on a
/// longer one ("Error when communicating with the native messaging host"), failing every call
/// the panel makes until it reconnects, and the same answer then closes it again.
const MAX_ANSWER: usize = 1024 * 1024;

/// Whether Chrome started this process: it passes the calling extension's origin,
/// `chrome-extension://<id>/`, as an argument (on Windows, beside `--parent-window=…`).
pub fn is_launched_by_chrome() -> bool {
    std::env::args().any(|arg| arg.starts_with("chrome-extension://"))
}

/// Relays Chrome's stdio to the app until either side closes: Chrome closing the panel, or the
/// app quitting.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let app = bridge::reach_app().await?;
        relay(tokio::io::stdin(), tokio::io::stdout(), app).await?;
        Ok(())
    })
}

/// Turns Chrome's length-prefixed messages into the app's lines, and back.
async fn relay(
    chrome_in: impl AsyncRead + Unpin,
    chrome_out: impl AsyncWrite + Unpin,
    app: impl AsyncRead + AsyncWrite,
) -> io::Result<()> {
    let (from_app, to_app) = split(app);
    tokio::select! {
        sent = frames_to_lines(chrome_in, to_app) => sent,
        received = lines_to_frames(BufReader::new(from_app), chrome_out) => received,
    }
}

// Chrome → app. Ends cleanly when Chrome closes stdin between messages.
async fn frames_to_lines(
    mut input: impl AsyncRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
) -> io::Result<()> {
    loop {
        let length = match input.read_u32_le().await {
            Ok(length) => length,
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        };
        if length > MAX_MESSAGE {
            return Err(io::Error::other(format!(
                "a {length}-byte message is too long"
            )));
        }
        let mut message = vec![0; length as usize];
        input.read_exact(&mut message).await?;
        // JSON never needs a raw line break (one inside a string is written `\n`), so any in
        // the message is spacing; it becomes a space, keeping the message on one line.
        for byte in &mut message {
            if *byte == b'\n' || *byte == b'\r' {
                *byte = b' ';
            }
        }
        output.write_all(&message).await?;
        output.write_all(b"\n").await?;
        output.flush().await?;
    }
}

// App → Chrome. Blank lines carry no message and are skipped.
async fn lines_to_frames(
    input: impl AsyncBufRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
) -> io::Result<()> {
    let mut lines = input.lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let message = fitted(line);
        let length =
            u32::try_from(message.len()).map_err(|_| io::Error::other("message too long"))?;
        output.write_u32_le(length).await?;
        output.write_all(message.as_bytes()).await?;
        output.flush().await?;
    }
    Ok(())
}

/// What to send Chrome for one of the app's messages: the message itself when Chrome takes it,
/// else an error answering the same request, so only that call fails, saying why, and the
/// connection stays up.
///
/// | message from the app                        | sent to Chrome                                  |
/// | ------------------------------------------- | ----------------------------------------------- |
/// | `{"id":7,"result":{…}}`, 2 KB               | the same                                        |
/// | `{"id":7,"result":{…}}`, 1.2 MB             | `{"jsonrpc":"2.0","id":7,"error":{"code":-32603, |
/// |                                             | "message":"… too large for Chrome: 1,229 KB …"}}` |
/// | an unreadable line of 1.2 MB                | the same error, its `id` null                   |
fn fitted(message: String) -> String {
    if message.len() <= MAX_ANSWER {
        return message;
    }
    let id = serde_json::from_str::<serde_json::Value>(&message)
        .ok()
        .and_then(|parsed| parsed.get("id").cloned())
        .unwrap_or(serde_json::Value::Null);
    let kilobytes = message.len() / 1024;
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": -32603,
            "message": format!(
                "the Xsocial app's answer is too large for Chrome: {kilobytes} KB, of at most 1024 KB"
            ),
        },
    })
    .to_string()
}

/// Tells Chrome where the host is, pointing it at this executable, so a moved or updated app
/// is found again. Run at every launch; does nothing when Chrome is not installed.
///
/// - macOS: a manifest in Chrome's `NativeMessagingHosts` folder.
/// - Windows: a manifest in the app's data folder, and a registry key pointing Chrome to it.
pub fn register() -> io::Result<()> {
    let Some(folder) = manifest_folder()? else {
        return Ok(());
    };
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(format!("{HOST}.json"));
    std::fs::write(&path, manifest(CURRENT, &std::env::current_exe()?)?)?;
    #[cfg(windows)]
    register_in_windows_registry(&path)?;
    Ok(())
}

// The host's manifest for a channel: which executable Chrome starts, and the one extension that
// may start it, the channel's own (its ID fixed by its manifest `key`).
fn manifest(channel: Channel, executable: &std::path::Path) -> io::Result<String> {
    let manifest = serde_json::json!({
        "name": channel.identifier(),
        "description": channel.name(),
        "path": executable,
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{}/", channel.extension_id())],
    });
    serde_json::to_string_pretty(&manifest).map_err(io::Error::other)
}

// Where the manifest goes; `None` when Chrome has never run for this user.
fn manifest_folder() -> io::Result<Option<PathBuf>> {
    if cfg!(windows) {
        return Ok(Some(ipc::data_dir()?));
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("could not find the home folder"))?;
    let chrome = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Google/Chrome")
    } else {
        home.join(".config/google-chrome")
    };
    if !chrome.exists() {
        return Ok(None);
    }
    Ok(Some(chrome.join("NativeMessagingHosts")))
}

// Windows finds hosts through the registry, under the user's own key, so no administrator
// rights are needed. `reg` ships with Windows; CREATE_NO_WINDOW keeps a console from flashing.
#[cfg(windows)]
fn register_in_windows_registry(manifest: &std::path::Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let key = format!(r"HKCU\Software\Google\Chrome\NativeMessagingHosts\{HOST}");
    let status = std::process::Command::new("reg")
        .args(["add", &key, "/ve", "/t", "REG_SZ", "/d"])
        .arg(manifest)
        .arg("/f")
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    if !status.success() {
        return Err(io::Error::other("could not register the Chrome host"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use tokio::io::duplex;

    use super::*;

    // A message from Chrome reaches the app as one line, and the app's answer reaches Chrome
    // length-prefixed; the relay ends when Chrome closes its side.
    #[tokio::test]
    async fn relays_between_chrome_frames_and_app_lines() {
        let (mut chrome, host_in) = duplex(1024);
        let (host_out, mut chrome_reads) = duplex(1024);
        let (host_app, app) = duplex(1024);
        let relaying = tokio::spawn(relay(host_in, host_out, host_app));
        let (app_reads, mut app_writes) = split(app);
        let mut app_lines = BufReader::new(app_reads).lines();

        let request = b"{\"id\":1,\n\"method\":\"ping\"}";
        chrome.write_u32_le(request.len() as u32).await.unwrap();
        chrome.write_all(request).await.unwrap();
        let line = app_lines.next_line().await.unwrap().unwrap();
        app_writes
            .write_all(b"{\"id\":1,\"result\":{}}\n")
            .await
            .unwrap();
        let length = chrome_reads.read_u32_le().await.unwrap();
        let mut answer = vec![0; length as usize];
        chrome_reads.read_exact(&mut answer).await.unwrap();
        drop(chrome);

        assert_eq!(line, "{\"id\":1, \"method\":\"ping\"}");
        assert_eq!(answer, b"{\"id\":1,\"result\":{}}");
        relaying.await.unwrap().unwrap();
    }

    #[test]
    fn answers_too_large_for_chrome_with_an_error_to_the_same_request() {
        let small = r#"{"jsonrpc":"2.0","id":7,"result":{}}"#.to_string();
        assert_eq!(fitted(small.clone()), small);

        let leads = "x".repeat(MAX_ANSWER);
        let large = format!(r#"{{"jsonrpc":"2.0","id":7,"result":{{"leads":"{leads}"}}}}"#);
        let sent: serde_json::Value = serde_json::from_str(&fitted(large)).unwrap();

        assert_eq!(sent["id"], 7);
        assert_eq!(sent["error"]["code"], -32603);
        let message = sent["error"]["message"].as_str().unwrap();
        assert!(message.contains("too large for Chrome"), "{message}");

        // Unreadable, it still fails rather than closing the connection.
        let garbage = fitted("y".repeat(MAX_ANSWER + 1));
        let sent: serde_json::Value = serde_json::from_str(&garbage).unwrap();
        assert!(sent["id"].is_null());
    }

    #[tokio::test]
    async fn refuses_an_absurd_length() {
        let (mut chrome, host_in) = duplex(64);
        chrome.write_u32_le(u32::MAX).await.unwrap();

        let relayed = frames_to_lines(host_in, tokio::io::sink()).await;

        assert!(relayed.is_err());
    }

    // The host's manifest for a channel, parsed.
    fn manifest_of(channel: Channel, executable: &str) -> serde_json::Value {
        let manifest = manifest(channel, std::path::Path::new(executable)).unwrap();
        serde_json::from_str(&manifest).unwrap()
    }

    #[test]
    fn allows_only_the_xsocial_extension() {
        let json = manifest_of(Channel::Prod, "/Applications/Xsocial.app/x");

        assert_eq!(json["name"], "net.neuodev.xsocial");
        assert_eq!(json["path"], "/Applications/Xsocial.app/x");
        assert_eq!(
            json["allowed_origins"],
            serde_json::json!(["chrome-extension://eiacjjbonifgbhcgljdmgoigkidjgnmc/"])
        );
    }

    #[test]
    fn gives_the_dev_build_its_own_host_for_the_dev_extension() {
        let json = manifest_of(Channel::Dev, "/repo/target/debug/xsocial");

        assert_eq!(json["name"], "net.neuodev.xsocial.dev");
        assert_eq!(json["description"], "Xsocial Dev");
        assert_eq!(
            json["allowed_origins"],
            serde_json::json!(["chrome-extension://ppeanbfnemnagaifoodbpaolgkpgmbcn/"])
        );
    }
}
