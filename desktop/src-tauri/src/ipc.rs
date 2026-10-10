//! The private channel between the running app's MCP server (src/mcp.rs) and `xsocial --mcp`
//! (src/bridge.rs), which Claude Desktop starts. Only this user's account can open it, so it
//! needs no token:
//!
//! - macOS and Linux: a Unix socket, `mcp.sock` in the app's data folder, readable and writable
//!   by its owner only (mode 0600).
//! - Windows: a named pipe, `\\.\pipe\<identifier>.mcp.<user>`, e.g.
//!   `\\.\pipe\net.neuodev.xsocial.mcp.jane` (or `…xsocial.dev.mcp.jane` for the dev build,
//!   channel.rs). Its default access lets
//!   only its creator (and administrators) open it for writing, which talking to it needs, and
//!   remote clients are refused.

use std::io;
use std::path::PathBuf;

use tokio::io::{AsyncRead, AsyncWrite};

use crate::channel;

/// The app's bundle identifier, which names its data folder and pipe: `net.neuodev.xsocial`, or
/// `net.neuodev.xsocial.dev` for the dev build (channel.rs), so the two copies keep their own
/// data and each `--mcp` bridge reaches its own app.
const IDENTIFIER: &str = channel::CURRENT.identifier();

/// One connection on the channel, either end, whatever the platform makes it.
pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> Stream for T {}

/// Where Tauri keeps the app's data (its `app_data_dir`): ~/Library/Application Support on macOS,
/// %APPDATA% (Roaming) on Windows, $XDG_DATA_HOME or ~/.local/share elsewhere, then the app's
/// identifier.
pub fn data_dir() -> io::Result<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    let base = base.ok_or_else(|| io::Error::other("could not find the user's data folder"))?;
    Ok(base.join(IDENTIFIER))
}

/// Accepts connections for as long as the app runs, handing each to `accept`.
pub async fn listen(accept: impl Fn(Box<dyn Stream>) + Send + 'static) -> io::Result<()> {
    #[cfg(unix)]
    return unix::listen(&unix::socket_path()?, accept).await;
    #[cfg(windows)]
    return windows::listen(&windows::pipe_name(), accept).await;
}

/// Opens a connection to the running app; fails when it is not running.
pub async fn connect() -> io::Result<Box<dyn Stream>> {
    #[cfg(unix)]
    return unix::connect(&unix::socket_path()?).await;
    #[cfg(windows)]
    return windows::connect(&windows::pipe_name()).await;
}

#[cfg(unix)]
mod unix {
    use std::fs::{self, Permissions};
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use tokio::net::{UnixListener, UnixStream};

    use super::Stream;

    pub fn socket_path() -> io::Result<PathBuf> {
        Ok(super::data_dir()?.join("mcp.sock"))
    }

    pub async fn listen(
        path: &Path,
        accept: impl Fn(Box<dyn Stream>) + Send + 'static,
    ) -> io::Result<()> {
        // A socket file left by an app that crashed would make binding fail. Only one copy of
        // the app runs at a time (the single-instance plugin), so it is never a live one.
        if path.exists() {
            fs::remove_file(path)?;
        }
        let listener = UnixListener::bind(path)?;
        fs::set_permissions(path, Permissions::from_mode(0o600))?;
        loop {
            let (stream, _) = listener.accept().await?;
            accept(Box::new(stream));
        }
    }

    pub async fn connect(path: &Path) -> io::Result<Box<dyn Stream>> {
        Ok(Box::new(UnixStream::connect(path).await?))
    }
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::time::Duration;

    use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};

    use super::{IDENTIFIER, Stream};

    // Windows' "all pipe instances are busy" error: another client is connecting right now.
    const ERROR_PIPE_BUSY: i32 = 231;

    pub fn pipe_name() -> String {
        let user = std::env::var("USERNAME").unwrap_or_default();
        format!(r"\\.\pipe\{IDENTIFIER}.mcp.{user}")
    }

    pub async fn listen(
        name: &str,
        accept: impl Fn(Box<dyn Stream>) + Send + 'static,
    ) -> io::Result<()> {
        // A pipe instance serves one client, so a fresh one is opened for the next client as
        // soon as one connects. `first_pipe_instance` fails if another program already owns the
        // name, rather than sharing it.
        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .create(name)?;
        loop {
            server.connect().await?;
            let connected = server;
            server = ServerOptions::new()
                .reject_remote_clients(true)
                .create(name)?;
            accept(Box::new(connected));
        }
    }

    pub async fn connect(name: &str) -> io::Result<Box<dyn Stream>> {
        loop {
            match ClientOptions::new().open(name) {
                Ok(client) => return Ok(Box::new(client)),
                Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(error) => return Err(error),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_apps_data_folder() {
        let dir = data_dir().unwrap();

        assert!(dir.ends_with(IDENTIFIER));
        if cfg!(target_os = "macos") {
            assert!(
                dir.to_string_lossy()
                    .contains("Library/Application Support")
            );
        }
    }

    // Both ends over a real socket in a temporary folder: the listener hands over the
    // connection, bytes cross both ways, and the socket is the owner's alone.
    #[cfg(unix)]
    #[tokio::test]
    async fn connects_both_ends_through_a_private_socket() {
        use std::os::unix::fs::PermissionsExt;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let dir = std::env::temp_dir().join(format!("xsocial-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mcp.sock");
        // A stale file where the socket goes, as a crash would leave.
        std::fs::write(&path, b"stale").unwrap();

        let listening = path.clone();
        tokio::spawn(async move {
            unix::listen(&listening, |mut stream| {
                tokio::spawn(async move {
                    let mut buffer = [0; 4];
                    stream.read_exact(&mut buffer).await.unwrap();
                    stream.write_all(b"pong").await.unwrap();
                });
            })
            .await
        });
        let mut client = loop {
            match unix::connect(&path).await {
                Ok(client) => break client,
                Err(_) => tokio::time::sleep(std::time::Duration::from_millis(10)).await,
            }
        };

        client.write_all(b"ping").await.unwrap();
        let mut answer = [0; 4];
        client.read_exact(&mut answer).await.unwrap();

        assert_eq!(&answer, b"pong");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
