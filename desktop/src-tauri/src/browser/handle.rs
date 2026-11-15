//! The in-app browser's handle: what the window's commands (commands/browser.rs) ask of the
//! browser, and how the view is kept on the main thread.
//!
//! wry's `WebView` is not `Send`: the operating system's webviews may only be touched from the
//! thread that made them, the main one, so Rust refuses to move one to another thread. The view
//! is kept there, in a thread-local (`OPEN_BROWSER`): a value each thread has its own of, only
//! the main thread's ever filled. A command runs on Tauri's worker threads, so it never touches
//! the view itself: it hands Tauri the work to run on the main thread (`run_on_main_thread`) and
//! awaits its answer on a one-shot channel:
//!
//! ```text
//!   worker thread                          main thread
//!   go_back().await ──── work ────────────▶ OPEN_BROWSER: webview.go_back()
//!                  ◀──── answer (oneshot) ─
//! ```
//!
//! What the toolbar shows (`Navigation`) goes to the window as each page loads or changes its
//! title, as the event `browser-changed`, and is answered when the page shows the browser.
//!
//! Only the window drives the browser: it has no MCP tool, so the agent never navigates, loads
//! or presses anything in it. The user browses; nothing else does. It opens on its last page
//! (LinkedIn's feed the first time) and goes where the user's address, the pages' own links, and
//! back, forward and reload take it.

use std::cell::RefCell;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;
use wry::WebView;

use super::address;
use super::profile::Profile;
use super::view::{self, BrowserView, PageEvent, PanelArea};
use crate::logs;

/// The event telling the window what the Browser screen's bar shows, each time it changes.
const BROWSER_CHANGED: &str = "browser-changed";

/// The label of the app's main window (tauri.conf.json), which the browser is laid over.
const MAIN_WINDOW: &str = "main";

/// What an action on the browser answers before it was ever shown.
const NOT_OPEN: &str = "The browser isn't open.";

thread_local! {
    /// The browser, once built: filled on the main thread only, where its view must stay.
    static OPEN_BROWSER: RefCell<Option<OpenBrowser>> = const { RefCell::new(None) };
}

/// The browser's view once built, with what the toolbar shows that the view can't be asked.
struct OpenBrowser {
    view: BrowserView,
    /// Whether a page is loading: from its load starting to its load finishing.
    loading: bool,
    /// The page's title, as last told; none before the first page told one.
    title: Option<String>,
    /// The address last saved to reopen on, so each page's is written once.
    saved_address: Option<String>,
}

/// What the Browser screen's bar and panel show: the page's address and title, whether there is
/// a page to go back and forward to, and whether one is loading.
///
/// `{ "address": "https://www.linkedin.com/in/jane/", "title": "Jane Doe | LinkedIn",
/// "back": true, "forward": false, "loading": false }`
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Navigation {
    /// The page's address; null before the first page has one.
    pub address: Option<String>,
    /// The page's title, which names the person on a LinkedIn profile; null before one is told.
    pub title: Option<String>,
    pub back: bool,
    pub forward: bool,
    pub loading: bool,
}

/// The browser, as the window's commands reach it from any thread: Tauri's handle to the app,
/// to reach the main thread and the window, and the copy's browser profile.
#[derive(Clone)]
pub struct Browser {
    app: AppHandle,
    profile: Profile,
}

impl Browser {
    pub fn new(app: AppHandle, profile: Profile) -> Self {
        Browser { app, profile }
    }

    /// Shows the browser over `area`, the Browser screen's panel, building it the first time at
    /// the address it reopens on (profile.rs); answers what its toolbar shows.
    pub async fn show(&self, area: PanelArea) -> Result<Navigation, String> {
        self.run_on_main_thread(move |browser| browser.show_on_main_thread(area))
            .await
    }

    /// Hides the browser, as the Browser screen leaves; nothing to hide before it was shown.
    pub async fn hide(&self) -> Result<(), String> {
        self.run_on_main_thread(|_| {
            OPEN_BROWSER.with_borrow(|open_browser| match open_browser {
                Some(open_browser) => hide_view(&open_browser.view.webview),
                None => Ok(()),
            })
        })
        .await
    }

    /// Goes back to the page before, as a browser's back button does.
    pub async fn go_back(&self) -> Result<(), String> {
        self.run_on_view(|webview| webview.go_back()).await
    }

    /// Goes forward to the page gone back from.
    pub async fn go_forward(&self) -> Result<(), String> {
        self.run_on_view(|webview| webview.go_forward()).await
    }

    /// Loads the page again.
    pub async fn reload(&self) -> Result<(), String> {
        self.run_on_view(|webview| webview.reload()).await
    }

    /// Opens what the user typed in the address field, or the address a panel's link names: a
    /// web address as it is, a host over https, words searched (address.rs). Refused for blank
    /// text or another scheme's address (`javascript:`, `file:`), which the browser never opens.
    pub async fn open(&self, typed: &str) -> Result<(), String> {
        let address = address::address_to_open(typed)
            .ok_or_else(|| format!("\"{}\" is no web page to open.", typed.trim()))?;
        self.run_on_view(move |webview| webview.load_url(&address))
            .await
    }

    /// Opens the page the browser shows in the system's browser (Safari, Chrome, Edge).
    pub async fn open_page_in_system_browser(&self) -> Result<(), String> {
        let page_address = self.run_on_view(|webview| webview.url()).await?;
        if !address::is_web_address(&page_address) {
            return Err(format!("{page_address} is no web page to open."));
        }
        self.app
            .opener()
            .open_url(page_address, None::<&str>)
            .map_err(|error| format!("The system browser couldn't open: {error}"))
    }

    /// Runs `work` with the browser's view on the main thread, where it lives, and answers what
    /// it did; refused before the browser was ever shown.
    async fn run_on_view<T: Send + 'static>(
        &self,
        work: impl FnOnce(&WebView) -> wry::Result<T> + Send + 'static,
    ) -> Result<T, String> {
        self.run_on_main_thread(move |_| {
            OPEN_BROWSER.with_borrow(|open_browser| {
                let open_browser = open_browser.as_ref().ok_or_else(|| NOT_OPEN.to_string())?;
                work(&open_browser.view.webview).map_err(|error| error.to_string())
            })
        })
        .await
    }

    /// Runs `work` on the main thread and awaits its answer there, from any thread.
    async fn run_on_main_thread<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Browser) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (answer_sender, answer_receiver) = tokio::sync::oneshot::channel();
        let browser = self.clone();
        self.app
            .run_on_main_thread(move || {
                // The command awaiting it may have given up (the window reloaded): no one to tell.
                let _ = answer_sender.send(work(&browser));
            })
            .map_err(|error| format!("The browser couldn't be reached: {error}"))?;
        answer_receiver
            .await
            .map_err(|_| "The browser didn't answer.".to_string())?
    }

    /// `show`, on the main thread.
    fn show_on_main_thread(&self, area: PanelArea) -> Result<Navigation, String> {
        let is_open = OPEN_BROWSER.with_borrow(Option::is_some);
        // Built outside any borrow of `OPEN_BROWSER`: a page event wry reports while the view is
        // built finds it empty and is skipped, rather than finding it borrowed.
        if !is_open {
            let open_browser = self.open_browser()?;
            OPEN_BROWSER.set(Some(open_browser));
        }
        OPEN_BROWSER.with_borrow(|open_browser| {
            let open_browser = open_browser.as_ref().ok_or_else(|| NOT_OPEN.to_string())?;
            let webview = &open_browser.view.webview;
            view::place_over(webview, area).map_err(|error| error.to_string())?;
            webview
                .set_visible(true)
                .map_err(|error| error.to_string())?;
            Ok(navigation_of(open_browser))
        })
    }

    /// Builds the browser in the main window, at the address it reopens on; `show` places it.
    fn open_browser(&self) -> Result<OpenBrowser, String> {
        let window = self
            .app
            .get_webview_window(MAIN_WINDOW)
            .ok_or_else(|| "The app's window is gone.".to_string())?;
        let reopened_address = self.profile.address_to_reopen();
        let reporter = self.clone();
        let view = view::build_browser_view(
            &window,
            &self.profile,
            &reopened_address,
            move |page_event| reporter.report_page_event(page_event),
        )?;
        Ok(OpenBrowser {
            view,
            loading: true,
            title: None,
            saved_address: Some(reopened_address),
        })
    }

    /// Tells the window what the toolbar shows now that a page did something (`page_event`),
    /// and saves the page's address to reopen on. Called by wry, on the main thread.
    fn report_page_event(&self, page_event: PageEvent) {
        let navigation = OPEN_BROWSER.with(|cell| {
            // Borrowed already: the event came while the browser was being changed (built,
            // moved); the next event tells the window.
            let mut open_browser_slot = cell.try_borrow_mut().ok()?;
            let open_browser = open_browser_slot.as_mut()?;
            match page_event {
                PageEvent::Started => open_browser.loading = true,
                PageEvent::Finished => open_browser.loading = false,
                PageEvent::TitleChanged(title) => open_browser.title = Some(title),
            }
            let navigation = navigation_of(open_browser);
            self.save_address(open_browser, &navigation);
            Some(navigation)
        });
        if let Some(navigation) = navigation {
            let _ = self.app.emit(BROWSER_CHANGED, navigation);
        }
    }

    /// Saves the page's address to reopen on when it changed since the last one saved; a failure
    /// (a full disk) is only logged: the browser goes on, reopening on an older page.
    fn save_address(&self, open_browser: &mut OpenBrowser, navigation: &Navigation) {
        let Some(page_address) = &navigation.address else {
            return;
        };
        if open_browser.saved_address.as_ref() == Some(page_address) {
            return;
        }
        if let Err(error) = self.profile.save_address(page_address) {
            let context = serde_json::json!({});
            logs::record(
                logs::Level::Warn,
                "browser-address-unsaved",
                &error,
                context,
            );
        }
        open_browser.saved_address = Some(page_address.clone());
    }
}

/// What the toolbar shows of the open browser. A view that can't tell whether there is a page to
/// go back or forward to shows no such page: its button is disabled.
fn navigation_of(open_browser: &OpenBrowser) -> Navigation {
    let webview = &open_browser.view.webview;
    Navigation {
        address: webview.url().ok().filter(|address| !address.is_empty()),
        title: open_browser.title.clone(),
        back: webview.can_go_back().unwrap_or(false),
        forward: webview.can_go_forward().unwrap_or(false),
        loading: open_browser.loading,
    }
}

/// Hides the view, as wry answers it.
fn hide_view(webview: &WebView) -> Result<(), String> {
    webview
        .set_visible(false)
        .map_err(|error| error.to_string())
}
