//! The in-app browser's commands: thin wrappers over its handle (browser/handle.rs).
//! Window-only, never MCP tools: only the user drives the browser, so the agent never navigates
//! or loads a page in it. The window calls them through `api.ts`; what the Browser screen's bar
//! shows comes back with `show_browser` and as the event `browser-changed`.

use tauri::State;

use super::Result;
use crate::browser::handle::{Browser, Navigation};
use crate::browser::view::PanelArea;
use crate::state::Error;

/// Shows the browser over the Browser screen's panel, `area` (the window's CSS pixels), and
/// answers what its bar shows; called again each time the panel moves or resizes.
#[tauri::command]
pub async fn show_browser(browser: State<'_, Browser>, area: PanelArea) -> Result<Navigation> {
    browser.show(area).await.map_err(Error)
}

/// Hides the browser, as the Browser screen leaves or an overlay opens over it.
#[tauri::command]
pub async fn hide_browser(browser: State<'_, Browser>) -> Result<()> {
    browser.hide().await.map_err(Error)
}

/// The toolbar's back button.
#[tauri::command]
pub async fn go_back_in_browser(browser: State<'_, Browser>) -> Result<()> {
    browser.go_back().await.map_err(Error)
}

/// The toolbar's forward button.
#[tauri::command]
pub async fn go_forward_in_browser(browser: State<'_, Browser>) -> Result<()> {
    browser.go_forward().await.map_err(Error)
}

/// The toolbar's reload button.
#[tauri::command]
pub async fn reload_browser_page(browser: State<'_, Browser>) -> Result<()> {
    browser.reload().await.map_err(Error)
}

/// The address field's Enter, or a panel's link: opens `typed` in the browser (address.rs says
/// how it is read).
#[tauri::command]
pub async fn navigate_browser(browser: State<'_, Browser>, typed: String) -> Result<()> {
    browser.open(&typed).await.map_err(Error)
}

/// The toolbar's "Open in your browser": the page shown, in the system's browser.
#[tauri::command]
pub async fn open_browser_page_in_system_browser(browser: State<'_, Browser>) -> Result<()> {
    browser.open_page_in_system_browser().await.map_err(Error)
}
