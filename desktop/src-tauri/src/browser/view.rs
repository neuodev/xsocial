//! The in-app browser's view: a bare system webview, built by wry as a child of the app's main
//! window (on Linux, in a layer of GTK widgets over it: overlay.rs) and laid over the Browser
//! screen's panel, where React measured it (`PanelArea`).
//!
//! It is given no IPC handler and no scripts, so pages get nothing of ours: on macOS and Windows
//! wry adds its `window.ipc` only with an IPC handler. Every site opens in it. A page's popup
//! (`window.open`, "Sign in with Google") is made by the webview itself, in a window of its own,
//! so the popup's `window.opener` is the page that opened it and the sign-in can answer it:
//!
//! | platform | cookies and storage                         | user agent       | popups              |
//! | -------- | ------------------------------------------- | ---------------- | ------------------- |
//! | macOS    | its WebKit data store (14+), else the app's | Safari's         | WebKit's, as Safari |
//! | Windows  | its own WebView2 data folder                | WebView2's, Edge | WebView2's          |
//! | Linux    | its own WebKitGTK data folder               | WebKitGTK's      | WebKitGTK's         |
//!
//! Everything here runs on the main thread, where the operating system's webviews live: wry's
//! `WebView` can't leave it (handle.rs says how it is kept there).

use serde::Deserialize;
use tauri::WebviewWindow;
#[cfg(not(target_os = "linux"))]
use wry::Rect;
#[cfg(not(target_os = "linux"))]
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::{NewWindowFeatures, NewWindowResponse, PageLoadEvent, WebView, WebViewBuilder};

use super::profile::Profile;

/// Where the browser shows on the window: the Browser screen's panel, in the window's logical
/// pixels (the CSS pixels React measured, the app's page filling the window), from its top left
/// corner: `{ x: 240, y: 98, width: 900, height: 640 }`.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct PanelArea {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Places `webview` over `area`, the panel React measured, where it shows on the window. On
/// Linux, the holder it fills is placed there instead (overlay.rs).
#[cfg(target_os = "linux")]
pub fn place_over(webview: &WebView, area: PanelArea) -> wry::Result<()> {
    super::overlay::place(webview, area);
    Ok(())
}

/// Places `webview` over `area`, the panel React measured, where it shows on the window. On
/// macOS, wry places it from the top of a view reaching under the title bar, so the area is
/// moved down by the title bar first (webkit.rs, `content_area_offset`):
///
///   the panel at `{ x: 240, y: 98 }`, a 28pt title bar → placed at `{ x: 240, y: 126 }`
#[cfg(not(target_os = "linux"))]
pub fn place_over(webview: &WebView, area: PanelArea) -> wry::Result<()> {
    #[cfg(target_os = "macos")]
    let offset = super::webkit::content_area_offset(webview);
    #[cfg(not(target_os = "macos"))]
    let offset = LogicalPosition::new(0.0, 0.0);
    webview.set_bounds(Rect {
        position: LogicalPosition::new(area.x + offset.x, area.y + offset.y).into(),
        size: LogicalSize::new(area.width, area.height).into(),
    })
}

/// What a page does that the Browser screen's bar and panel show: it started loading, it
/// finished, or its title changed (to the one given), as a LinkedIn page's does when it moves to
/// another without loading one (`history.pushState`): "Jane Doe | LinkedIn".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageEvent {
    Started,
    Finished,
    TitleChanged(String),
}

/// The browser's view, and what must live as long as it.
pub struct BrowserView {
    pub webview: WebView,
    /// The webview's data folder, which WebKitGTK reads for as long as the view lives (and
    /// WebView2 when it starts): kept here so it is dropped only with the view.
    #[cfg(not(target_os = "macos"))]
    _web_context: wry::WebContext,
}

/// Builds the browser's view in `window`, opening `address`; `on_page_event` hears what each page
/// does. It is placed over the panel by `place_over` right after, before the window draws again.
/// On the main thread only.
pub fn build_browser_view(
    window: &WebviewWindow,
    profile: &Profile,
    address: &str,
    on_page_event: impl Fn(PageEvent) + Clone + 'static,
) -> Result<BrowserView, String> {
    let on_load = on_page_event.clone();
    let on_title = on_page_event;
    #[cfg(target_os = "macos")]
    let builder = macos_builder(profile)?;
    #[cfg(not(target_os = "macos"))]
    let mut web_context = wry::WebContext::new(Some(profile.webview_data_folder()?));
    #[cfg(not(target_os = "macos"))]
    let builder = WebViewBuilder::new_with_web_context(&mut web_context);

    let builder = builder
        .with_url(address)
        // A two-finger swipe goes back and forward, as in Safari (macOS; ignored elsewhere).
        .with_back_forward_navigation_gestures(true)
        .with_new_window_req_handler(|_popup_address, popup| open_popup(popup))
        .with_on_page_load_handler(move |load_event, _loaded_address| {
            on_load(page_event_of(load_event))
        })
        .with_document_title_changed_handler(move |title| on_title(PageEvent::TitleChanged(title)));
    #[cfg(not(target_os = "linux"))]
    let webview = builder
        .build_as_child(window)
        .map_err(|error| format!("The browser couldn't open: {error}"))?;
    // On Linux, built over the window in GTK, on Wayland as on X11 (overlay.rs).
    #[cfg(target_os = "linux")]
    let webview = super::overlay::build_over(window, builder)?;
    Ok(BrowserView {
        webview,
        #[cfg(not(target_os = "macos"))]
        _web_context: web_context,
    })
}

/// The page event of a load wry reports.
fn page_event_of(load_event: PageLoadEvent) -> PageEvent {
    match load_event {
        PageLoadEvent::Started => PageEvent::Started,
        PageLoadEvent::Finished => PageEvent::Finished,
    }
}

/// Lets a page's popup open, made by the webview itself in a window of its own. On macOS it is
/// made from the WebKit configuration WebKit hands over (`target_configuration`), a copy of the
/// browser's, named as Safari again so the popup never depends on what WebKit copied.
fn open_popup(popup: NewWindowFeatures) -> NewWindowResponse {
    #[cfg(target_os = "macos")]
    super::webkit::name_as_safari(&popup.opener.target_configuration);
    #[cfg(not(target_os = "macos"))]
    let _ = popup;
    NewWindowResponse::Allow
}

/// The view's builder on macOS: made from a WebKit configuration of our own (webkit.rs), its
/// data store set and its user agent named as Safari, which wry then takes as it is.
#[cfg(target_os = "macos")]
fn macos_builder(profile: &Profile) -> Result<WebViewBuilder<'static>, String> {
    use wry::WebViewBuilderExtMacos;

    let configuration = super::webkit::browser_configuration(profile)?;
    Ok(WebViewBuilder::new().with_webview_configuration(configuration))
}
