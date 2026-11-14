//! The Browser page's profile: its own cookies and storage, apart from the app window's, and the
//! address it reopens on, in a folder of the copy's data folder. Each channel and each dev
//! account copy has its own data folder (channel.rs, copies.rs), so each has its own profile:
//!
//! ```text
//!   ~/…/net.neuodev.xsocial/browser/                  the installed app
//!   ~/…/net.neuodev.xsocial.dev/browser/              the dev app
//!   ~/…/net.neuodev.xsocial.dev/accounts/2/browser/   the dev app's account 2
//!     address    the last page open: https://www.linkedin.com/in/jane/
//!     store      macOS: the UUID of its WebKit data store (cookies, storage)
//!     webview/   Windows and Linux: the webview's own data folder (cookies, storage)
//! ```
//!
//! On macOS the cookies live in a WebKit data store, which an app names by a UUID
//! (`WKWebsiteDataStore(forIdentifier:)`, macOS 14+): the UUID is made once and saved in
//! `store`. Below macOS 14 there are no named stores, and the browser shares the app's default
//! one. On Windows and Linux the webview is given its own folder, `webview/`.

use std::fs;
use std::path::{Path, PathBuf};

use super::address;

/// The browser's folder, in the copy's data folder.
const BROWSER_FOLDER: &str = "browser";

/// The file holding the last address open.
const ADDRESS_FILE: &str = "address";

/// The file holding the UUID of the browser's WebKit data store (macOS).
#[cfg(target_os = "macos")]
const DATA_STORE_FILE: &str = "store";

/// The webview's own data folder (Windows, Linux).
#[cfg(not(target_os = "macos"))]
const WEBVIEW_DATA_FOLDER: &str = "webview";

/// The browser's folder, `<copy's data folder>/browser`.
#[derive(Debug, Clone)]
pub struct Profile {
    browser_folder: PathBuf,
}

impl Profile {
    /// The profile of the copy whose data folder is `copy_dir`. Nothing is made on disk until
    /// it is used.
    pub fn of_copy(copy_dir: &Path) -> Self {
        Profile {
            browser_folder: copy_dir.join(BROWSER_FOLDER),
        }
    }

    /// The address to open the browser on: the last one saved, or LinkedIn's feed the first
    /// time (and when what is saved is no web page's).
    pub fn address_to_reopen(&self) -> String {
        let saved_address = fs::read_to_string(self.browser_folder.join(ADDRESS_FILE));
        match saved_address {
            Ok(text) if address::is_reopenable(text.trim()) => text.trim().to_string(),
            _ => address::FIRST_ADDRESS.to_string(),
        }
    }

    /// Saves `loaded_address` as the address to reopen on, when it is a web page's; a blank page
    /// leaves the last one saved.
    pub fn save_address(&self, loaded_address: &str) -> Result<(), String> {
        if !address::is_reopenable(loaded_address) {
            return Ok(());
        }
        fs::create_dir_all(&self.browser_folder).map_err(|error| error.to_string())?;
        fs::write(self.browser_folder.join(ADDRESS_FILE), loaded_address)
            .map_err(|error| error.to_string())
    }

    /// The UUID of the browser's WebKit data store, as its 16 bytes: the one saved in `store`, or
    /// a new one, saved there, the first time (and when the file holds no UUID).
    #[cfg(target_os = "macos")]
    pub fn data_store_id(&self) -> Result<[u8; 16], String> {
        let data_store_file = self.browser_folder.join(DATA_STORE_FILE);
        if let Ok(text) = fs::read_to_string(&data_store_file)
            && let Ok(saved_id) = uuid::Uuid::parse_str(text.trim())
        {
            return Ok(saved_id.into_bytes());
        }
        let new_id = uuid::Uuid::new_v4();
        fs::create_dir_all(&self.browser_folder).map_err(|error| error.to_string())?;
        fs::write(&data_store_file, new_id.to_string()).map_err(|error| error.to_string())?;
        Ok(new_id.into_bytes())
    }

    /// The webview's own data folder, made if missing (Windows, Linux).
    #[cfg(not(target_os = "macos"))]
    pub fn webview_data_folder(&self) -> Result<PathBuf, String> {
        let webview_data_folder = self.browser_folder.join(WEBVIEW_DATA_FOLDER);
        fs::create_dir_all(&webview_data_folder).map_err(|error| error.to_string())?;
        Ok(webview_data_folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty data folder of a copy, for one test: `name` keeps each test's apart.
    fn empty_copy_dir(name: &str) -> PathBuf {
        let copy_dir = std::env::temp_dir().join(format!(
            "xsocial-browser-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&copy_dir);
        copy_dir
    }

    #[test]
    fn opens_on_the_feed_until_an_address_is_saved() {
        let copy_dir = empty_copy_dir("address");
        let profile = Profile::of_copy(&copy_dir);
        assert_eq!(profile.address_to_reopen(), address::FIRST_ADDRESS);

        profile
            .save_address("https://www.linkedin.com/in/jane/")
            .unwrap();
        assert_eq!(
            profile.address_to_reopen(),
            "https://www.linkedin.com/in/jane/"
        );

        // A blank page leaves the last address saved.
        profile.save_address("about:blank").unwrap();
        assert_eq!(
            profile.address_to_reopen(),
            "https://www.linkedin.com/in/jane/"
        );
        let _ = fs::remove_dir_all(&copy_dir);
    }

    #[test]
    fn keeps_each_copys_profile_in_its_own_folder() {
        let first_copy_dir = Path::new("/data/net.neuodev.xsocial.dev");
        let second_copy_dir = first_copy_dir.join("accounts").join("2");
        assert_eq!(
            Profile::of_copy(first_copy_dir).browser_folder,
            first_copy_dir.join("browser")
        );
        assert_eq!(
            Profile::of_copy(&second_copy_dir).browser_folder,
            second_copy_dir.join("browser")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn keeps_the_same_data_store_once_made() {
        let first_copy_dir = empty_copy_dir("store");
        let second_copy_dir = empty_copy_dir("other-store");
        let profile = Profile::of_copy(&first_copy_dir);
        let first_id = profile.data_store_id().unwrap();
        assert_eq!(profile.data_store_id().unwrap(), first_id);
        let second_id = Profile::of_copy(&second_copy_dir).data_store_id().unwrap();
        assert_ne!(second_id, first_id);
        let _ = fs::remove_dir_all(&first_copy_dir);
        let _ = fs::remove_dir_all(&second_copy_dir);
    }
}
