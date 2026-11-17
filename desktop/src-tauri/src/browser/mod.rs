//! The in-app browser: the web (LinkedIn first), browsed inside the app's window from the
//! sidebar's Browser screen, in a bare system webview laid over the screen's panel. The user browses it by hand; nothing is automated: no navigation,
//! scrolling, clicking or posting on their behalf, and no page loaded in the background. One
//! part per module:
//!
//! - [`address`]: where it first opens, and which addresses are web pages';
//! - [`profile`]: its own cookies and storage, and the address it reopens on, per copy;
//! - [`safari`]: the user agent it sends on macOS, Safari's (macOS only);
//! - [`webkit`]: what it sets through WebKit itself on macOS (macOS only);
//! - [`overlay`]: the layer the view lies in over the window, on Wayland and X11 (Linux only);
//! - [`view`]: the view, built by wry as a child of the main window;
//! - [`handle`]: what the window's commands ask of it, the view kept on the main thread.

pub mod address;
pub mod handle;
#[cfg(target_os = "linux")]
pub mod overlay;
pub mod profile;
#[cfg(target_os = "macos")]
pub mod safari;
pub mod view;
#[cfg(target_os = "macos")]
pub mod webkit;
