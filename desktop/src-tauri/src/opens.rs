//! Hands the LinkedIn pages the app opens to the Chrome extension, so it opens them itself and
//! knows they are Xsocial's (docs/visits.md, §2).
//!
//! The app can't send the extension anything it didn't ask for: their connection is the
//! extension's requests and the app's answers. So the extension's service worker keeps one
//! request waiting, `wait_for_page_to_open` (mcp/opens.rs), which the app answers as soon as it
//! has a page to open, or after [`WAIT_FOR_PAGE`] with none, and the extension asks again at
//! once.
//!
//! ```text
//!   extension ──wait_for_page_to_open──>  app          (waits)
//!   window ──open_linkedin("…/in/sara-ali")──> app ──hands it over──> extension opens the tab
//!   extension ──wait_for_page_to_open──>  app          (waits again)
//! ```
//!
//! When no extension takes a page within [`HAND_OVER_WITHIN`] (Chrome is closed, or the
//! extension isn't installed), the caller opens it in the default browser instead, and the
//! visit isn't counted.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, oneshot};
use xsocial_core::visits::VisitOrigin;

/// How long the extension's request waits for a page before the app answers it with none, so
/// the request never outlasts what Chrome or the connection allow.
pub const WAIT_FOR_PAGE: Duration = Duration::from_secs(25);

/// How long a page waits for the extension to take it before the caller opens it in the
/// default browser: long enough for the extension to ask again after its last answer.
pub const HAND_OVER_WITHIN: Duration = Duration::from_secs(2);

/// A LinkedIn page the app asks the extension to open, and where in the app it was opened from.
///
/// ```json
/// { "url": "https://www.linkedin.com/in/sara-ali", "origin": "window" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PageToOpen {
    pub url: String,
    pub origin: VisitOrigin,
}

/// A page waiting for the extension, and how to tell its caller it was taken.
struct WaitingPage {
    /// A number of its own, to find it again if no one takes it in time.
    number: u64,
    page: PageToOpen,
    taken: oneshot::Sender<()>,
}

/// What waits between the app and the extension: the pages to open, in the order they were
/// opened, and the signal that wakes the extension's waiting request.
#[derive(Default)]
pub struct Opens {
    waiting_pages: Mutex<VecDeque<WaitingPage>>,
    /// The next waiting page's number.
    next_number: AtomicU64,
    /// Wakes the extension's request when a page arrives. One that arrives while no request
    /// waits leaves a permit, so the next request takes it at once.
    page_arrived: Notify,
}

impl Opens {
    /// Hands `page` to the extension, and returns whether it took it within
    /// [`HAND_OVER_WITHIN`]. When it didn't, the page is taken back, and the caller opens it
    /// another way.
    pub async fn hand_over(&self, page: PageToOpen) -> bool {
        let (taken_sender, taken_receiver) = oneshot::channel();
        let number = self.take_next_number();
        self.lock_waiting_pages().push_back(WaitingPage {
            number,
            page,
            taken: taken_sender,
        });
        self.page_arrived.notify_one();

        let taken_in_time = tokio::time::timeout(HAND_OVER_WITHIN, taken_receiver).await;
        if matches!(taken_in_time, Ok(Ok(()))) {
            return true;
        }
        // No one took it: it is taken back, so a later request doesn't open it late.
        self.lock_waiting_pages()
            .retain(|waiting_page| waiting_page.number != number);
        false
    }

    /// Waits up to `longest` for a page to open, and returns it, telling its caller it was
    /// taken; `None` when none came in time.
    pub async fn wait_for_page(&self, longest: Duration) -> Option<PageToOpen> {
        let waited = tokio::time::timeout(longest, async {
            loop {
                // Listening before looking, so a page that arrives in between still wakes it.
                let page_arrived = self.page_arrived.notified();
                if let Some(page) = self.take_waiting_page() {
                    return page;
                }
                page_arrived.await;
            }
        })
        .await;
        waited.ok()
    }

    /// Takes the oldest page still waiting, and tells its caller it was taken. A page whose
    /// caller already gave up is skipped.
    fn take_waiting_page(&self) -> Option<PageToOpen> {
        let mut waiting_pages = self.lock_waiting_pages();
        while let Some(waiting_page) = waiting_pages.pop_front() {
            if waiting_page.taken.send(()).is_ok() {
                return Some(waiting_page.page);
            }
        }
        None
    }

    /// Returns a number no waiting page has yet: 0, then 1, 2…
    fn take_next_number(&self) -> u64 {
        self.next_number.fetch_add(1, Ordering::Relaxed)
    }

    /// Locks the waiting pages. A lock a panicking thread left behind is still taken: the
    /// queue holds nothing a panic could leave half changed.
    fn lock_waiting_pages(&self) -> std::sync::MutexGuard<'_, VecDeque<WaitingPage>> {
        self.waiting_pages
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// Builds the page of Sara's profile, opened from the window.
    fn open_saras_profile() -> PageToOpen {
        PageToOpen {
            url: "https://www.linkedin.com/in/sara-ali".to_string(),
            origin: VisitOrigin::Window,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn hands_a_page_to_the_extension_waiting_for_one() {
        let opens = Arc::new(Opens::default());
        let extension_opens = Arc::clone(&opens);
        let extension_request =
            tokio::spawn(async move { extension_opens.wait_for_page(WAIT_FOR_PAGE).await });

        let was_taken = opens.hand_over(open_saras_profile()).await;

        assert!(was_taken);
        assert_eq!(extension_request.await.unwrap(), Some(open_saras_profile()));
    }

    #[tokio::test(start_paused = true)]
    async fn hands_a_page_to_the_extension_asking_again_soon_after() {
        let opens = Arc::new(Opens::default());
        let extension_opens = Arc::clone(&opens);
        // The extension asks again half a second after the page arrived.
        let extension_request = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            extension_opens.wait_for_page(WAIT_FOR_PAGE).await
        });

        assert!(opens.hand_over(open_saras_profile()).await);
        assert_eq!(extension_request.await.unwrap(), Some(open_saras_profile()));
    }

    #[tokio::test(start_paused = true)]
    async fn takes_a_page_back_when_no_extension_takes_it() {
        let opens = Opens::default();

        let was_taken = opens.hand_over(open_saras_profile()).await;

        assert!(!was_taken, "Chrome is closed: the default browser opens it");
        assert_eq!(
            opens.wait_for_page(Duration::from_secs(1)).await,
            None,
            "an extension asking later doesn't open it late"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn answers_the_extension_with_none_after_its_wait() {
        let opens = Opens::default();

        assert_eq!(opens.wait_for_page(WAIT_FOR_PAGE).await, None);
    }
}
