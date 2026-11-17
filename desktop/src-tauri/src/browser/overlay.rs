//! The in-app browser on Linux: its view laid over the app's window in GTK, the toolkit the
//! window is made of. macOS and Windows never use this: they lay the view over the window as wry's
//! child (view.rs, `build_as_child`).
//!
//! wry lays a view over a window on Linux one of two ways: as an X11 child window
//! (`build_as_child`), which Wayland has no such thing as, or as a GTK widget (`build_gtk`), which
//! works on both. The browser is a GTK widget, then. A GTK window holds one widget, though: Tauri's
//! box holding the app's page (`default_vbox`). So the box is moved into an overlay, a GTK widget
//! drawing other widgets over its one child, and the view is built in a holder the overlay draws
//! over the Browser screen's panel:
//!
//! ```text
//!   window                          window
//!   └ box: the app's page     →     └ overlay
//!                                     ├ box: the app's page
//!                                     └ holder: the view, over the panel
//! ```
//!
//! The holder takes the clicks over the panel, the page every other one. Everything here runs on
//! the main thread, where GTK lives.

use std::cell::Cell;
use std::fmt::Display;

use gtk::prelude::*;
use tauri::WebviewWindow;
use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

use super::view::PanelArea;

/// No area at all, where the holder is drawn until the view is first placed.
const NO_AREA: PanelArea = PanelArea {
    x: 0.0,
    y: 0.0,
    width: 0.0,
    height: 0.0,
};

thread_local! {
    /// The panel area the holder is drawn over, as last placed: the main thread's alone, where
    /// GTK asks for it.
    static PLACED_AREA: Cell<PanelArea> = const { Cell::new(NO_AREA) };
}

/// Builds the view from `builder` over `window`: the window's page moved into an overlay, the
/// view built in a holder the overlay draws over the area `place` gives it.
pub fn build_over(window: &WebviewWindow, builder: WebViewBuilder) -> Result<WebView, String> {
    let holder = lay_holder_over(window).map_err(browser_failure)?;
    let webview = builder.build_gtk(&holder).map_err(browser_failure)?;
    show_holder_with(&holder, &webview);
    Ok(webview)
}

/// Places the view over `area`, the Browser screen's panel: the holder it fills is drawn there as
/// GTK next lays the window out, which resizing the view asks for.
pub fn place(webview: &WebView, area: PanelArea) {
    PLACED_AREA.set(area);
    webview.webview().queue_resize();
}

/// Moves `window`'s page into an overlay and answers the holder laid over it, drawn over the
/// area last placed.
fn lay_holder_over(window: &WebviewWindow) -> tauri::Result<gtk::Box> {
    let gtk_window = window.gtk_window()?;
    let page_box = window.default_vbox()?;
    let overlay = gtk::Overlay::new();
    gtk_window.remove(&page_box);
    overlay.add(&page_box);
    gtk_window.add(&overlay);
    overlay.show();

    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // Left out of the window's `show_all`, which Tauri calls each time the window shows (from
    // the tray): the holder shows with the view alone (`show_holder_with`).
    holder.set_no_show_all(true);
    overlay.add_overlay(&holder);
    // The overlay asks where to draw the holder each time it lays the window out.
    overlay.connect_get_child_position(|_, _| Some(rectangle_of(PLACED_AREA.get())));
    Ok(holder)
}

/// Shows `holder` exactly while `webview` shows, as wry shows and hides it (`set_visible`): a
/// holder left showing without its view would still take the clicks over the panel.
fn show_holder_with(holder: &gtk::Box, webview: &WebView) {
    webview
        .webview()
        .bind_property("visible", holder, "visible")
        .sync_create()
        .build();
}

/// The GTK rectangle of `area`, its logical pixels rounded to whole ones (GTK's own, which the
/// page's CSS pixels are): `{ x: 240.4, y: 98.6, width: 900, height: 640 }` → `240, 99, 900, 640`.
fn rectangle_of(area: PanelArea) -> gtk::gdk::Rectangle {
    gtk::gdk::Rectangle::new(
        area.x.round() as i32,
        area.y.round() as i32,
        area.width.round() as i32,
        area.height.round() as i32,
    )
}

/// What the browser answers when it couldn't be built over the window.
fn browser_failure(error: impl Display) -> String {
    format!("The browser couldn't open: {error}")
}
