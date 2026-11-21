//! The removed browser's cookies on macOS, removed through WebKit, which keeps them outside its
//! folder (cleanup.rs), in the browser's own data store (macOS 14+). The removal is
//! asynchronous, WebKit calling back once done; only then is the folder removed, so a failure
//! keeps `store` for the next launch to try again.
//!
//! WebKit is Apple's, written in Objective-C, and reached from Rust through objc2: each call is
//! `unsafe` only because the compiler can't check an Objective-C method's rules itself. Those
//! here are kept: it runs on the main thread (proven by `MainThreadMarker`, which can only be
//! had there) with the types the method takes, and the callback is a block (block2) WebKit keeps
//! alive until it has called it.

use std::path::PathBuf;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_foundation::{NSError, NSUUID};
use objc2_web_kit::WKWebsiteDataStore;
use uuid::Uuid;

use super::{log_failure, remove_folder};

/// Removes the browser's own data store, named `store_id` (macOS 14+), then its `folder`.
pub fn remove_store(store_id: Uuid, folder: PathBuf) {
    let Some(main_thread) = MainThreadMarker::new() else {
        log_failure(
            "browser-store-not-removed",
            "not on the main thread",
            &folder,
        );
        return;
    };
    // Named stores came with macOS 14: an older Mac has none to remove (and never wrote
    // `store`, unless downgraded), and lacks the call.
    if !objc2::available!(macos = 14.0) {
        log_failure(
            "browser-store-not-removed",
            "macOS 14 or later needed",
            &folder,
        );
        return;
    }
    let identifier = NSUUID::from_bytes(store_id.into_bytes());
    // Called by WebKit once done: with null for no error, then the folder goes.
    let on_removed = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: WebKit hands the handler null or an error it keeps alive while it runs.
        let Some(error) = (unsafe { error.as_ref() }) else {
            remove_folder(&folder);
            return;
        };
        let message = error.localizedDescription().to_string();
        log_failure("browser-store-not-removed", &message, &folder);
    });
    // SAFETY: WebKit's class method, on the main thread (macOS 14+, checked above), given a
    // UUID never the nil one it refuses (`removal` names none) and a block taking an error.
    unsafe {
        WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(
            &identifier,
            &on_removed,
            main_thread,
        );
    }
}
