//! The MCP tools on the org's library of images, videos and files (docs/content.md, §4.3 and
//! §5): one tool per `AppState` action (state/assets.rs), as the window's commands are
//! (commands/assets.rs), so Claude can do with the library whatever the user can, look at its
//! images, and save a file to the user's Downloads. A table of tools of its own,
//! `assets_router()`, which mcp.rs joins to the app's.
//!
//! What each asset is for is the first thing the tools say, so Claude never guesses: the org's
//! `content` (to post), its `design-system` (to follow) or someone else's `reference` (to learn
//! from, never posted); and whether it shipped (went out in a published post).

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{Json, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::assets::{Asset, AssetChange, AssetPage, Kind, Purpose};

use super::{Removed, Server, message};
use crate::remote::assets::{AssetFilter, AssetLink};

/// How many assets a page holds when Claude asks for none.
const ASSETS_PAGE: u32 = 50;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetsArgs {
    /// Only images, videos or files.
    #[serde(default)]
    pub kind: Option<Kind>,
    /// Only those for this purpose: `content` (the org's own, made to be posted),
    /// `design-system` (the org's brand: logos, colours, fonts, templates, to follow) or
    /// `reference` (someone else's, kept to learn from, never posted).
    #[serde(default)]
    pub purpose: Option<Purpose>,
    /// true: only what went out in the org's published posts (what it ships looks like these);
    /// false: only what hasn't.
    #[serde(default)]
    pub shipped: Option<bool>,
    /// Only those with this content tag (an id from list_content_tags).
    #[serde(default)]
    pub tag: Option<String>,
    /// Only those holding every one of these words in their name, note or alt text.
    #[serde(default)]
    pub search: Option<String>,
    /// The previous page's `next`, for the page after it.
    #[serde(default)]
    pub cursor: Option<String>,
    /// How many assets, 1 to 100; 50 when not given.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetArgs {
    /// The asset's id, from list_assets (or an idea's `![name](asset:<id>)`).
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddAssetArgs {
    /// The web address of the file to add: "https://…".
    pub url: String,
    /// What it is for, never guessed: `content` (the org's own, to post), `design-system` (the
    /// org's brand, to follow) or `reference` (someone else's, to learn from; never posted).
    /// Ask the user when it isn't clear.
    pub purpose: Purpose,
    /// Its name, "team.png"; as its address ends when not given.
    #[serde(default)]
    pub name: Option<String>,
    /// What it is and when to use it: "Primary logo, white, for dark backgrounds".
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateAssetArgs {
    /// The asset's id, from list_assets.
    pub id: String,
    /// What changes; each part left out stays.
    pub change: AssetChange,
}

#[tool_router(router = assets_router, vis = "pub(super)")]
impl Server {
    #[tool(
        description = "A page of the org's library of images, videos and files, the latest added first. Each says what it is for (`purpose`): `content` is the org's own, made to be posted; `design-system` is the org's brand (logos, colours, fonts, templates), to follow in whatever you make and use as a part; `reference` is someone else's, kept to learn from, never to post. `shippedAt` says when it first went out in one of the org's published posts (null if never): list `shipped: true` to see what the org actually ships, and match it. Each has its `note` (what it is, when to use it) and `alt` text. Keep to a kind, purpose, shipped or not, tag, or words; page with `cursor` set to the previous page's `next`. Look at an image with view_asset."
    )]
    async fn list_assets(
        &self,
        Parameters(args): Parameters<AssetsArgs>,
    ) -> Result<Json<AssetPage>, String> {
        let filter = AssetFilter {
            kind: args.kind,
            purpose: args.purpose,
            shipped: args.shipped,
            tag: args.tag,
            search: args.search,
        };
        let limit = args.limit.unwrap_or(ASSETS_PAGE);
        let page = self
            .state
            .assets(&filter, args.cursor.as_deref(), limit)
            .await
            .map_err(message)?;
        Ok(Json(page))
    }

    #[tool(
        description = "One asset of the org's library, by its id (an idea embeds one as `![name](asset:<id>)`): its kind, name, type, size, purpose (content, design-system or reference), when it shipped, note, alt text and tags."
    )]
    async fn get_asset(
        &self,
        Parameters(args): Parameters<AssetArgs>,
    ) -> Result<Json<Asset>, String> {
        let asset = self.state.asset(&args.id).await.map_err(message)?;
        Ok(Json(asset))
    }

    #[tool(
        description = "A link to the file of one asset of the org's library that opens without signing in, for 12 hours: to watch a video or open a file in a browser. Anyone holding it can open that file until it expires, so give it only to the user, and only when they ask for one."
    )]
    async fn get_asset_link(
        &self,
        Parameters(args): Parameters<AssetArgs>,
    ) -> Result<Json<AssetLink>, String> {
        let link = self.state.asset_link(&args.id).await.map_err(message)?;
        Ok(Json(link))
    }

    #[tool(
        description = "Shows you one image of the org's library to look at, after a line with the asset itself (its purpose, note and alt text). Look before describing, choosing or writing about an image, and to write its alt text (update_asset). Only an image (JPEG, PNG, GIF or WebP, up to 5 MB): a video or a file has none to show; its name, note and alt text say what it is."
    )]
    async fn view_asset(
        &self,
        Parameters(args): Parameters<AssetArgs>,
    ) -> Result<CallToolResult, String> {
        let (asset, picture) = self.state.view_asset(&args.id).await.map_err(message)?;
        let listed = serde_json::to_string(&asset).map_err(|error| error.to_string())?;
        Ok(CallToolResult::success(vec![
            ContentBlock::text(listed),
            ContentBlock::image(picture.data, picture.media_type),
        ]))
    }

    #[tool(
        description = "Fetches the file at a web address and adds it to the org's library, up to 100 MB, saying what it is for (`purpose`: content, design-system or reference; ask the user when it isn't clear, never guess), with a `note` on what it is and when to use it. Returns the asset; embed it in an idea as `![name](asset:<id>)`."
    )]
    async fn add_asset(
        &self,
        Parameters(args): Parameters<AddAssetArgs>,
    ) -> Result<Json<Asset>, String> {
        let added = self
            .state
            .add_asset_url(&args.url, args.purpose, args.name, args.note)
            .await
            .map_err(message)?;
        Ok(Json(added))
    }

    #[tool(
        description = "Changes an asset of the org's library: its `name`, its `purpose` (content, design-system or reference), `shipped` (true marks it gone out in one of the org's posts before Xsocial knew of it, false takes that off; a reference never ships), its `note` (what it is, when to use it) and `alt` text (what it shows, for those who can't see it; null takes either off), or all its `tagIds`. Each part left out stays. Returns the asset."
    )]
    async fn update_asset(
        &self,
        Parameters(args): Parameters<UpdateAssetArgs>,
    ) -> Result<Json<Asset>, String> {
        let changed = self
            .state
            .update_asset(&args.id, &args.change)
            .await
            .map_err(message)?;
        Ok(Json(changed))
    }

    #[tool(
        description = "Removes an asset from the org's library, its file with it, for every member; an idea that shows it shows it missing. Only when the user asks."
    )]
    async fn remove_asset(
        &self,
        Parameters(args): Parameters<AssetArgs>,
    ) -> Result<Json<Removed>, String> {
        let removed = self.state.remove_asset(&args.id).await.map_err(message)?;
        Ok(Json(Removed { removed }))
    }

    #[tool(
        description = "Saves one file of the org's library (an image, a video, a PDF…) into the user's Downloads folder on this computer, under its name, or numbered when a file of that name is there already (\"deck (1).pdf\"). Returns the path it was saved to. Only when the user asks for the file itself."
    )]
    async fn download_asset(
        &self,
        Parameters(args): Parameters<AssetArgs>,
    ) -> Result<Json<Downloaded>, String> {
        let path = self.state.download_asset(&args.id).await.map_err(message)?;
        Ok(Json(Downloaded {
            path: path.to_string_lossy().into_owned(),
        }))
    }
}

/// Where download_asset saved a file: `{ "path": "/Users/jane/Downloads/deck (1).pdf" }`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Downloaded {
    pub path: String,
}
