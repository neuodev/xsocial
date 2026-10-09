//! The app's MCP server, so Claude (Desktop chat, Cowork, Code) can see and drive everything the
//! window can: leads, the activity feed, runs and their scrapes, the schedule, the settings.
//!
//! It is served over HTTP on this computer only (`http://127.0.0.1:47710/mcp`) while the app
//! runs, and every request must carry the app's MCP token (`Authorization: Bearer <token>`):
//! 127.0.0.1 is reachable by every program on the computer, and these tools spend Apify credit
//! and change the app's setup. Claude Code connects to it directly; Desktop chat and Cowork
//! start `xsocial --mcp` (src/bridge.rs), which forwards to it with the token read from the
//! database, so they need no token in their config.
//!
//! The tools are thin wrappers over `AppState` (src/state.rs), shared with the window, so what
//! Claude changes shows in the window at once.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{Json, ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::models::activities::{FeedPage, FeedQuery, Kind};
use crate::models::leads::Lead;
use crate::state::{Added, AppState, Error, RunDetails, Status};

/// The port the server listens on. Fixed, so a client set up once keeps finding it.
pub const PORT: u16 = 47710;

/// Where the server answers.
pub fn url() -> String {
    format!("http://127.0.0.1:{PORT}/mcp")
}

/// What the instructions tell Claude about the app, sent when a client connects.
pub const INSTRUCTIONS: &str = "Xsocial monitors LinkedIn leads. The user keeps a list of leads \
(LinkedIn profiles); twice a day, at the times in get_status's schedule, the app collects each \
lead's posts, comments and reactions from the last 72 hours through Apify and stores each \
activity once, however many runs find it again. Use get_status first to see where things stand \
(the run in progress, recent runs, the next run, whether an Apify token is saved). Times are \
milliseconds since the Unix epoch. A run is billed to the user's Apify account (about $2 per \
1,000 activities), so only call run_now when the user asks for fresh data.";

/// The most activities one get_activity call returns.
const MAX_PAGE: u32 = 100;

/// The MCP server: one per connection, all sharing the app's state.
#[derive(Clone)]
pub struct Server {
    state: Arc<AppState>,
    tool_router: ToolRouter<Self>,
}

// Tool arguments. Doc comments become the descriptions Claude reads.

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddLeadsArgs {
    /// LinkedIn profile URLs, in any form (with or without https://, a country subdomain,
    /// tracking parameters, a trailing slash): "linkedin.com/in/jane-doe".
    pub profiles: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveLeadArgs {
    /// The lead's id, or their LinkedIn profile URL in any form.
    pub lead: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityArgs {
    /// Only this kind: "post", "comment" or "reaction". Every kind when left out.
    pub kind: Option<Kind>,
    /// Only this lead's activity, by lead id. Every lead's when left out.
    pub lead_id: Option<String>,
    /// Where the page starts: the `next` of the previous page. The newest first when left out.
    pub cursor: Option<String>,
    /// How many activities to return, at most 100. 50 when left out.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityItemArgs {
    /// The activity's id, from get_activity.
    pub activity_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunArgs {
    /// The run's id, from get_status.
    pub run_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TokenArgs {
    /// The Apify API token, from console.apify.com under Settings, API & Integrations. An empty
    /// string removes the saved one.
    pub token: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchArgs {
    pub enabled: bool,
}

// Tool results. Each is an object, as MCP's structured results must be.

#[derive(Debug, Serialize, JsonSchema)]
pub struct Leads {
    pub leads: Vec<Lead>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Removed {
    /// False when no lead on the list matched.
    pub removed: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Item {
    /// Everything the Apify actor returned for the activity: engagement counts, images, the
    /// author's headline, the post it was on.
    pub item: serde_json::Value,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Done {
    pub message: String,
}

fn done(message: &str) -> Json<Done> {
    Json(Done {
        message: message.to_string(),
    })
}

#[tool_router]
impl Server {
    pub fn new(state: Arc<AppState>) -> Self {
        Self {
            state,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Where the monitor stands: the run in progress, the latest runs, when the next scheduled run starts, the schedule, how many leads are monitored, whether an Apify token is saved (shown with its middle hidden) and whether the app starts at login."
    )]
    async fn get_status(&self) -> Result<Json<Status>, String> {
        self.state.status(20).map(Json).map_err(message)
    }

    #[tool(description = "The leads being monitored, oldest first.")]
    async fn list_leads(&self) -> Result<Json<Leads>, String> {
        let leads = self.state.leads().map_err(message)?;
        Ok(Json(Leads { leads }))
    }

    #[tool(
        description = "Adds LinkedIn profiles to monitor. Returns the leads added (or already on the list) and the entries that were not LinkedIn profiles. Collection starts at the next run."
    )]
    async fn add_leads(
        &self,
        Parameters(args): Parameters<AddLeadsArgs>,
    ) -> Result<Json<Added>, String> {
        self.state
            .add_leads(&args.profiles.join("\n"))
            .map(Json)
            .map_err(message)
    }

    #[tool(
        description = "Stops monitoring a lead, by id or profile URL. Their collected activity is kept, so adding them back restores it."
    )]
    async fn remove_lead(
        &self,
        Parameters(args): Parameters<RemoveLeadArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self.state.remove_lead(&args.lead).map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "The activity feed: what the leads posted, commented and reacted to, newest finds first, each shown once. Filter by kind or lead; page with `cursor` set to the previous page's `next` (null after the last page). A reaction has no time of its own (occurredAt is null); createdAt is when the app found it."
    )]
    async fn get_activity(
        &self,
        Parameters(args): Parameters<ActivityArgs>,
    ) -> Result<Json<FeedPage>, String> {
        let query = FeedQuery {
            kind: args.kind,
            lead_id: args.lead_id,
            from: args.cursor,
        };
        let limit = args.limit.unwrap_or(50).clamp(1, MAX_PAGE);
        self.state.feed(&query, limit).map(Json).map_err(message)
    }

    #[tool(
        description = "Everything collected for one activity: the full item the Apify actor returned, with what the feed leaves out (engagement counts, images, the author's headline)."
    )]
    async fn get_activity_item(
        &self,
        Parameters(args): Parameters<ActivityItemArgs>,
    ) -> Result<Json<Item>, String> {
        match self
            .state
            .activity_raw(&args.activity_id)
            .map_err(message)?
        {
            Some(item) => Ok(Json(Item { item })),
            None => Err(format!("no activity with id {}", args.activity_id)),
        }
    }

    #[tool(
        description = "One run in detail: its status and, per lead and source (posts, comments, reactions), what the Apify actor found, how much of it was new, or why it failed."
    )]
    async fn get_run(
        &self,
        Parameters(args): Parameters<RunArgs>,
    ) -> Result<Json<RunDetails>, String> {
        match self.state.run_details(&args.run_id).map_err(message)? {
            Some(details) => Ok(Json(details)),
            None => Err(format!("no run with id {}", args.run_id)),
        }
    }

    #[tool(
        description = "Starts a run now, outside the schedule, and returns at once; follow it with get_status. Billed to the user's Apify account, so only when the user asks. Fails when no Apify token is saved, no lead is monitored, or a run is already going."
    )]
    async fn run_now(&self) -> Result<Json<Done>, String> {
        self.state.run_now().map_err(message)?;
        Ok(done("The run started. get_status shows its progress."))
    }

    #[tool(
        description = "Saves the Apify API token the runs use, replacing any saved one; an empty token removes it. The token can be set but never read back."
    )]
    async fn set_apify_token(
        &self,
        Parameters(args): Parameters<TokenArgs>,
    ) -> Result<Json<Done>, String> {
        self.state.set_apify_token(&args.token).map_err(message)?;
        Ok(done("Saved."))
    }

    #[tool(
        description = "Turns starting at login on or off. While on, the app starts in the menu bar when the user logs in, so the scheduled runs happen without opening it."
    )]
    async fn set_launch_at_login(
        &self,
        Parameters(args): Parameters<LaunchArgs>,
    ) -> Result<Json<Done>, String> {
        self.state
            .set_launch_at_login(args.enabled)
            .map_err(message)?;
        Ok(done("Saved."))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        info()
    }
}

/// What the server says about itself when a client connects: its name and version, that it has
/// tools, and the instructions. Shared with the bridge, which answers for the app.
pub fn info() -> ServerConfig {
    ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
        .with_server_info(Implementation::new("xsocial", env!("CARGO_PKG_VERSION")))
        .with_instructions(INSTRUCTIONS)
}

fn message(error: Error) -> String {
    error.0
}

/// How to connect Claude, for the Settings screen.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub url: String,
    /// The token clients present; Claude Code needs it, Desktop chat and Cowork do not.
    pub token: String,
    /// The command that adds the server to Claude Code.
    pub claude_code: String,
    /// The entry for Claude Desktop's claude_desktop_config.json (chat and Cowork), as JSON.
    pub claude_desktop: String,
}

/// How to connect Claude to this app: the URL and token for Claude Code, and the
/// `claude_desktop_config.json` entry that starts this executable with `--mcp`.
pub fn connection(db: &Database) -> Result<Connection, Error> {
    let token = db.settings().mcp_token()?;
    let executable = std::env::current_exe()
        .map_err(|error| Error(format!("could not find the app's executable: {error}")))?;
    let desktop = serde_json::json!({
        "mcpServers": {
            "xsocial": { "command": executable, "args": [crate::bridge::FLAG] }
        }
    });
    Ok(Connection {
        claude_code: format!(
            "claude mcp add --scope user --transport http xsocial {} --header \"Authorization: Bearer {token}\"",
            url()
        ),
        claude_desktop: serde_json::to_string_pretty(&desktop).unwrap_or_default(),
        url: url(),
        token,
    })
}

/// Serves MCP on 127.0.0.1:47710 for as long as the app runs. A failure to listen (another copy
/// of the server already holds the port) is logged and leaves the rest of the app running.
pub fn start(state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        if let Err(error) = serve(state).await {
            eprintln!("xsocial: the MCP server stopped: {error}");
        }
    });
}

async fn serve(state: Arc<AppState>) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let token = state.db.settings().mcp_token()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", PORT)).await?;
    axum::serve(listener, router(state, token)).await?;
    Ok(())
}

/// The HTTP routes: MCP at /mcp, behind the token check.
pub fn router(state: Arc<AppState>, token: String) -> axum::Router {
    // Clients on the 2026-07-28 protocol get plain JSON answers; older ones get the standard
    // event-stream framing (`data: {...}`), which every MCP client reads. A browser page's
    // request carries an Origin, and no page's origin is allowed (403), so web pages cannot call
    // the server even before the token check (401).
    let config = StreamableHttpServerConfig::default()
        .with_json_response(true)
        .with_allowed_origins([format!("http://127.0.0.1:{PORT}")]);
    let service: StreamableHttpService<Server, LocalSessionManager> = StreamableHttpService::new(
        move || Ok(Server::new(state.clone())),
        Default::default(),
        config,
    );
    let expected = Arc::new(format!("Bearer {token}"));
    axum::Router::new()
        .nest_service("/mcp", service)
        .layer(middleware::from_fn(move |request: Request, next: Next| {
            let expected = expected.clone();
            async move { authorize(&expected, request, next).await }
        }))
}

// Lets a request through only with the right `Authorization` header, compared in constant time
// so the token cannot be guessed a character at a time from response times.
async fn authorize(expected: &str, request: Request, next: Next) -> Result<Response, StatusCode> {
    let given = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !same(given.as_bytes(), expected.as_bytes()) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(next.run(request).await)
}

// Equal byte strings, taking the same time whatever their content.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::app;

    #[test]
    fn compares_tokens_exactly() {
        assert!(same(b"Bearer abc", b"Bearer abc"));
        assert!(!same(b"Bearer abd", b"Bearer abc"));
        assert!(!same(b"Bearer ab", b"Bearer abc"));
        assert!(!same(b"", b"Bearer abc"));
    }

    #[test]
    fn lists_every_tool() {
        let names: Vec<String> = Server::tool_router()
            .list_all()
            .into_iter()
            .map(|tool| tool.name.to_string())
            .collect();

        for expected in [
            "get_status",
            "list_leads",
            "add_leads",
            "remove_lead",
            "get_activity",
            "get_activity_item",
            "get_run",
            "run_now",
            "set_apify_token",
            "set_launch_at_login",
        ] {
            assert!(names.iter().any(|name| name == expected), "{expected}");
        }
    }

    #[tokio::test]
    async fn adds_and_lists_leads_through_the_tools() {
        let (state, refreshes) = app();
        let server = Server::new(Arc::new(state));

        let Json(added) = server
            .add_leads(Parameters(AddLeadsArgs {
                profiles: vec!["linkedin.com/in/jane".into(), "acme.com".into()],
            }))
            .await
            .unwrap();
        let Json(listed) = server.list_leads().await.unwrap();

        assert_eq!(added.rejected, ["acme.com"]);
        assert_eq!(listed.leads.len(), 1);
        assert_eq!(*refreshes.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn explains_failures_as_tool_errors() {
        let (state, _) = app();
        let server = Server::new(Arc::new(state));

        // `.err()` rather than `unwrap_err()`: the tools' success types are not Debug.
        let error = server.run_now().await.err();
        let missing = server
            .get_run(Parameters(RunArgs {
                run_id: "nope".into(),
            }))
            .await
            .err();

        assert_eq!(
            error.as_deref(),
            Some("add your Apify API token in Settings first")
        );
        assert_eq!(missing.as_deref(), Some("no run with id nope"));
    }

    #[tokio::test]
    async fn caps_a_page_of_activity() {
        let (state, _) = app();
        let server = Server::new(Arc::new(state));

        let Json(page) = server
            .get_activity(Parameters(ActivityArgs {
                kind: Some(Kind::Comment),
                lead_id: None,
                cursor: None,
                limit: Some(10_000),
            }))
            .await
            .unwrap();

        assert!(page.activities.is_empty());
        assert_eq!(page.next, None);
    }

    #[test]
    fn tells_claude_how_to_connect() {
        let (state, _) = app();

        let connection = connection(&state.db).unwrap();

        assert_eq!(connection.url, "http://127.0.0.1:47710/mcp");
        assert!(connection.claude_code.contains(&connection.token));
        assert!(connection.claude_desktop.contains("--mcp"));
        assert!(!connection.claude_desktop.contains(&connection.token));
    }
}
