//! `xsocial --mcp`: the app's MCP server over stdio, for Claude Desktop chat and Cowork, which
//! start local MCP servers as a process and talk to it through stdin and stdout. It holds no
//! data of its own: every request is forwarded to the running app's HTTP server (src/mcp.rs),
//! with the MCP token read from the app's database, so all clients see the same live state and
//! the config needs no token:
//!
//! ```json
//! { "mcpServers": { "xsocial": { "command": "/Applications/Xsocial.app/Contents/MacOS/xsocial",
//!                                "args": ["--mcp"] } } }
//! ```
//!
//! It starts before, and instead of, the window (src/main.rs): no tray, no scheduler, no
//! single-instance check, which would otherwise hand control to the running app and exit.

use std::path::PathBuf;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, ListToolsResult, PaginatedRequestParams, ServerConfig,
};
use rmcp::service::{RequestContext, RunningService};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::{ErrorData, Peer, RoleClient, RoleServer, ServerHandler, ServiceExt};
use tokio::sync::Mutex;

use crate::db::Database;
use crate::mcp;

/// The argument that starts the bridge instead of the app.
pub const FLAG: &str = "--mcp";

/// The app's bundle identifier, which names its data folder. Must match `identifier` in
/// tauri.conf.json, from which the app itself finds the folder.
const IDENTIFIER: &str = "net.neuodev.xsocial";

/// Serves MCP on stdin and stdout until the client closes them.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let token = token()?;
        let bridge = Bridge {
            token,
            app: Mutex::new(None),
        };
        bridge
            .serve(rmcp::transport::stdio())
            .await?
            .waiting()
            .await?;
        Ok(())
    })
}

// The MCP token, from the database the app keeps in its data folder. Created here if the app
// has not made it yet; the app then finds and uses the same one.
fn token() -> Result<String, Box<dyn std::error::Error>> {
    let db = Database::open(data_dir()?.join("xsocial.db"))?;
    Ok(db.settings().mcp_token()?)
}

// Where Tauri keeps the app's data (its `app_data_dir`): ~/Library/Application Support on
// macOS, %APPDATA% (Roaming) on Windows, $XDG_DATA_HOME or ~/.local/share elsewhere, then the
// app's identifier.
fn data_dir() -> Result<PathBuf, String> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    let base = base.ok_or("could not find the user's data folder")?;
    Ok(base.join(IDENTIFIER))
}

/// Forwards MCP requests to the running app, connecting on the first one and again after the
/// app restarts.
struct Bridge {
    token: String,
    app: Mutex<Option<RunningService<RoleClient, ()>>>,
}

impl Bridge {
    // A live connection to the app's server, opened now if there is none or the last one closed.
    async fn app(&self) -> Result<Peer<RoleClient>, ErrorData> {
        let mut app = self.app.lock().await;
        if let Some(connected) = app.as_ref().filter(|running| !running.is_closed()) {
            return Ok(connected.peer().clone());
        }
        let config = StreamableHttpClientTransportConfig::with_uri(mcp::url())
            .auth_header(self.token.clone());
        let transport = StreamableHttpClientTransport::from_config(config);
        let connected = ().serve(transport).await.map_err(|_| not_running())?;
        let peer = connected.peer().clone();
        *app = Some(connected);
        Ok(peer)
    }

    // Drops the connection after a failed request, so the next one reconnects (the app may have
    // restarted in between).
    async fn forget(&self) {
        *self.app.lock().await = None;
    }
}

// What Claude is told when the app is not open, as the tool error it shows.
fn not_running() -> ErrorData {
    ErrorData::internal_error(
        "Xsocial is not running. Open the Xsocial app (it then stays in the menu bar) and try again.",
        None,
    )
}

impl ServerHandler for Bridge {
    fn get_info(&self) -> ServerConfig {
        mcp::info()
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let app = self.app().await?;
        match app.list_tools(request).await {
            Ok(tools) => Ok(tools),
            Err(_) => {
                self.forget().await;
                Err(not_running())
            }
        }
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let app = self.app().await?;
        match app.call_tool_once(request).await {
            Ok(response) => Ok(response),
            Err(_) => {
                self.forget().await;
                Err(not_running())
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

    #[test]
    fn matches_the_identifier_in_tauri_conf() {
        let conf = include_str!("../tauri.conf.json");

        assert!(conf.contains(&format!("\"identifier\": \"{IDENTIFIER}\"")));
    }
}
