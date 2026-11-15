//! What the in-app browser sets through WebKit and AppKit itself on macOS, which wry has no
//! setting for: the configuration its view and each of its popups are made from, holding its own cookies
//! and storage and Safari's user agent; and how far below the title bar the window's content
//! area starts, to place the view there.
//!
//! WebKit is Apple's, written in Objective-C, and reached from Rust through objc2: each call is
//! `unsafe` only because the compiler can't check an Objective-C method's rules itself. Those
//! here are kept: each runs on the main thread (proven by `MainThreadMarker`, which can only be
//! had there) with the types the method takes.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{NSString, NSUUID};
use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};
use wry::dpi::LogicalPosition;

use super::profile::Profile;
use super::safari;

/// The browser's WebKit configuration: its own data store on macOS 14 and later (before, the
/// default one, the app window's), and Safari's user agent.
pub fn browser_configuration(
    profile: &Profile,
) -> Result<Retained<WKWebViewConfiguration>, String> {
    let main_thread = MainThreadMarker::new()
        .ok_or_else(|| "The browser must be built on the main thread.".to_string())?;
    // SAFETY: WebKit's constructor, on the main thread.
    let configuration = unsafe { WKWebViewConfiguration::new(main_thread) };
    let data_store = if objc2::available!(macos = 14.0) {
        let data_store_id = NSUUID::from_bytes(profile.data_store_id()?);
        // SAFETY: on the main thread, given a UUID, never the zero one WebKit refuses
        // (`Uuid::new_v4` never makes it).
        unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&data_store_id, main_thread) }
    } else {
        // SAFETY: on the main thread.
        unsafe { WKWebsiteDataStore::defaultDataStore(main_thread) }
    };
    // SAFETY: WebKit's setter, given a data store, on the main thread.
    unsafe { configuration.setWebsiteDataStore(&data_store) };
    name_as_safari(&configuration);
    Ok(configuration)
}

/// Where the window's content area (below the title bar) starts in the view the browser is
/// placed in, in points from that view's top left corner.
///
/// The app's page, which React measures the panel in, starts at the content area's top left.
/// But Tauri makes every macOS window's content view full-size, reaching up under the title bar
/// (tauri-runtime-wry, `title_bar_style`), and wry places the browser in it from its own top:
/// placed as measured, the browser would sit a title bar too high, over the page's toolbar. So
/// each place is moved down (and right) by this:
///
/// | window                        | offset            |
/// | ----------------------------- | ----------------- |
/// | a 28pt title bar, full-size   | `{ x: 0, y: 28 }` |
/// | full screen (no title bar)    | `{ x: 0, y: 0 }`  |
///
/// Nothing to move by while the browser is in no window yet.
pub fn content_area_offset(webview: &wry::WebView) -> LogicalPosition<f64> {
    let no_offset = LogicalPosition::new(0.0, 0.0);
    let browser_view = wry::WebViewExtMacOS::webview(webview);
    // SAFETY: AppKit's getter, on the main thread; the browser's parent lives as long as it.
    let Some(parent_view) = (unsafe { browser_view.superview() }) else {
        return no_offset;
    };
    let Some(window) = parent_view.window() else {
        return no_offset;
    };
    // The content area, from the window's coordinates (`None`) to the parent view's.
    let content_area = parent_view.convertRect_fromView(window.contentLayoutRect(), None);
    // AppKit counts y up from a view's bottom, unless the view is flipped: the content area's
    // top is then its far edge (`origin.y + height`), counted down from the view's top.
    let top_from_parent_top = if parent_view.isFlipped() {
        content_area.origin.y
    } else {
        parent_view.frame().size.height - (content_area.origin.y + content_area.size.height)
    };
    LogicalPosition::new(content_area.origin.x, top_from_parent_top)
}

/// Names the browser as Safari in `configuration`: WebKit's user agent, then what Safari
/// appends (safari.rs). Left as WebKit's alone when Safari's version can't be read.
pub fn name_as_safari(configuration: &WKWebViewConfiguration) {
    let Some(safari_version) = safari::installed_safari_version() else {
        return;
    };
    let suffix = NSString::from_str(&safari::user_agent_suffix(&safari_version));
    // SAFETY: WebKit's setter, given an NSString, which it copies.
    unsafe { configuration.setApplicationNameForUserAgent(Some(&suffix)) };
}
