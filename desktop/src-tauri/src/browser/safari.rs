//! The in-app browser's user agent on macOS: the one Safari sends on this Mac. (Windows keeps
//! WebView2's own, Edge's; Linux, WebKitGTK's.)
//!
//! WKWebView sends Safari's string without its end, the part naming Safari:
//!
//! ```text
//!   WKWebView  Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)
//!   Safari     Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Safari/605.1.15
//! ```
//!
//! Google refuses to sign in a browser without it (WebKit browsers like Orion add it too). WebKit
//! appends an app's name to its own string (`applicationNameForUserAgent`), so the browser
//! appends what Safari does, with the version of the Safari installed: the same string, nothing
//! else changed.

use objc2_foundation::{NSBundle, NSString, ns_string};

/// Where Safari is on every Mac, also since it moved into the system's cryptex (macOS 13).
const SAFARI_PATH: &str = "/Applications/Safari.app";

/// The engine version Safari ends its string with, frozen by WebKit since Safari 11.
const SAFARI_ENGINE_VERSION: &str = "605.1.15";

/// What the browser appends to WebKit's user agent for Safari `safari_version` (its
/// `CFBundleShortVersionString`), as Safari does.
///
/// | Safari  | appended                         |
/// | ------- | -------------------------------- |
/// | 26.1    | `Version/26.1 Safari/605.1.15`   |
/// | 17.4.1  | `Version/17.4.1 Safari/605.1.15` |
pub fn user_agent_suffix(safari_version: &str) -> String {
    format!("Version/{safari_version} Safari/{SAFARI_ENGINE_VERSION}")
}

/// The version of the Safari installed, the one About Safari shows: `26.1`. None if it can't
/// be read, when the browser sends WebKit's string alone.
///
/// A Mac app is a folder shown as one file, which Apple calls a bundle: `Safari.app`. Its
/// `Contents/Info.plist` says what the app is, its version among the rest, under Apple's key
/// `CFBundleShortVersionString`:
///
/// ```text
///   <key>CFBundleShortVersionString</key>
///   <string>26.1</string>
/// ```
///
/// It is read with Apple's own reader of bundles, `NSBundle`, rather than parsed here: Apple
/// writes a plist as XML or in a binary form, and `NSBundle` reads both. Apple's functions take
/// and give text as their own string type, `NSString`, turned from and into Rust's `String`
/// (`from_str`, `to_string`); `ns_string!` makes one from text fixed in the code.
pub fn installed_safari_version() -> Option<String> {
    let safari_bundle = NSBundle::bundleWithPath(&NSString::from_str(SAFARI_PATH))?;
    // The value under the key in its Info.plist, as Apple's generic object.
    let version_value =
        safari_bundle.objectForInfoDictionaryKey(ns_string!("CFBundleShortVersionString"))?;
    // It is text (an `NSString`); anything else (a number, a broken bundle) is no version.
    let safari_version = version_value.downcast::<NSString>().ok()?;
    Some(safari_version.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_what_safari_does() {
        assert_eq!(user_agent_suffix("26.1"), "Version/26.1 Safari/605.1.15");
        assert_eq!(
            user_agent_suffix("17.4.1"),
            "Version/17.4.1 Safari/605.1.15"
        );
    }

    #[test]
    fn reads_the_installed_safaris_version() {
        let safari_version = installed_safari_version().unwrap();
        assert!(
            safari_version
                .chars()
                .next()
                .is_some_and(|first_char| first_char.is_ascii_digit())
        );
    }
}
