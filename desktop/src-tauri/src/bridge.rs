//! `xsocial --mcp`: what Claude Desktop (chat and Cowork) starts to reach the app's MCP server.
//! It pipes Claude's stdin and stdout, unchanged, into the running app's private channel
//! (src/ipc.rs), where the server (src/mcp.rs) answers; it holds no data and speaks no MCP itself.
//! The config is just the executable and this flag:
//!
//! ```json
//! { "mcpServers": { "xsocial": { "command": "/Applications/Xsocial.app/Contents/MacOS/xsocial",
//!                                "args": ["--mcp"] } } }
//! ```
//!
//! If the app is not running, it is started, hidden in the menu bar as at login, and waited for;
//! but not the dev build, which only `pnpm desktop dev` starts (src/channel.rs), so the bridge
//! then fails, saying so.
//! The bridge starts before, and instead of, the window (src/main.rs): no tray, no scheduler, no
//! single-instance check, which would otherwise hand control to the running app and exit.

use std::io;
use std::process::{Command, Stdio};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, copy, split};

use crate::{channel, ipc};

/// The argument that starts the bridge instead of the app.
pub const FLAG: &str = "--mcp";

/// How long to wait for an app the bridge started to open its channel.
const STARTUP: Duration = Duration::from_secs(20);

/// Pipes stdio to the app until either side closes.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let app = reach_app().await?;
        pipe(tokio::io::stdin(), tokio::io::stdout(), app).await?;
        Ok(())
    })
}

// A connection to the running app, starting it first if it is not running; but for the dev
// build, which only `pnpm desktop dev` starts (channel.rs, `starts_on_demand`), it says so.
pub(crate) async fn reach_app() -> io::Result<Box<dyn ipc::Stream>> {
    if let Ok(app) = ipc::connect().await {
        return Ok(app);
    }
    if !channel::CURRENT.starts_on_demand() {
        return Err(io::Error::other(
            "Xsocial Dev is not running. Start it with `pnpm desktop dev`.",
        ));
    }
    start_app()?;
    let deadline = tokio::time::Instant::now() + STARTUP;
    loop {
        match ipc::connect().await {
            Ok(app) => return Ok(app),
            Err(_) if tokio::time::Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Err(_) => {
                return Err(io::Error::other(
                    "Xsocial did not start in time. Open the Xsocial app, then restart Claude.",
                ));
            }
        }
    }
}

// Starts the app (this same executable, without --mcp) hidden in the menu bar, detached so it
// keeps running when Claude stops the bridge.
fn start_app() -> io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg(crate::HIDDEN)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Its own process group (Unix) or console-less process group (Windows), so stopping the
    // bridge's group does not stop the app with it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    #[cfg(windows)]
    {
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        std::os::windows::process::CommandExt::creation_flags(
            &mut command,
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
        );
    }
    command.spawn().map(|_| ())
}

/// Copies `input` to `app` and `app` to `output` until either direction ends: Claude closing
/// stdin when it is done, or the app quitting.
pub async fn pipe(
    mut input: impl AsyncRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
    app: impl AsyncRead + AsyncWrite,
) -> io::Result<()> {
    let (mut from_app, mut to_app) = split(app);
    tokio::select! {
        sent = copy(&mut input, &mut to_app) => sent.map(|_| ()),
        received = copy(&mut from_app, &mut output) => received.map(|_| ()),
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

    use super::*;

    // What Claude writes reaches the app, what the app answers reaches Claude, byte for byte,
    // and the pipe ends when Claude closes its side.
    #[tokio::test]
    async fn pipes_both_ways_until_claude_closes() {
        let (mut claude_in, bridge_in) = duplex(1024);
        let (bridge_out, mut claude_out) = duplex(1024);
        let (bridge_app, mut app) = duplex(1024);
        let piping = tokio::spawn(pipe(bridge_in, bridge_out, bridge_app));

        claude_in.write_all(b"{\"id\":1}\n").await.unwrap();
        let mut request = [0; 9];
        app.read_exact(&mut request).await.unwrap();
        app.write_all(b"{\"id\":1,\"result\":{}}\n").await.unwrap();
        let mut response = [0; 21];
        claude_out.read_exact(&mut response).await.unwrap();
        drop(claude_in);

        assert_eq!(&request, b"{\"id\":1}\n");
        assert_eq!(&response, b"{\"id\":1,\"result\":{}}\n");
        piping.await.unwrap().unwrap();
    }
}
