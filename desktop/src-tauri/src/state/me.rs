//! The actions on the signed-in user's own details: their name, and their picture, which the org
//! sees them by (an issue's assignee, a comment's writer, the members). Each lives once, here, on
//! `AppState`; the window's commands (commands/me.rs) and the MCP tools (mcp.rs) are thin
//! wrappers over them, and the window shows a member's picture through `xsocial://` (protocol.rs:
//! `xsocial://localhost/pictures/<user>?v=<pictureAt>`).
//!
//! A picture is picked from disk (in the window's picker, or a path Claude gives), read and made
//! a 512 px square JPEG here (pictures.rs), then sent: the API never sees the original.
//!
//! Each change tells the window its account (`settings`) and the org's members changed; the API
//! tells the org's other desktops the same.

use std::path::Path;

use super::{AppState, Error, Topic};
use crate::cloud::{AccountChange, Fetched, User};
use crate::pictures;

impl AppState {
    /// Changes what `change` gives of the user's details (their name), and the account as it is
    /// now: `{ name: Some("Jane Doe") }` renames them; `{}` changes nothing.
    pub async fn update_account(&self, change: &AccountChange) -> Result<User, Error> {
        let user = self.account.update_me(change).await?;
        self.told_of_me();
        Ok(user)
    }

    /// Sets the user's picture to the image at `path` (a PNG, JPEG, GIF or WebP, up to 25 MB),
    /// made a square of at most 512 px, and the account as it is now.
    pub async fn set_picture_file(&self, path: &Path) -> Result<User, Error> {
        let bytes = read_picked(path).await?;

        // Decoding and resampling a 12-megapixel photo takes a few hundred milliseconds of CPU:
        // done on a thread meant for it, so the app's async work never waits behind it.
        let jpeg = tokio::task::spawn_blocking(move || pictures::square(&bytes))
            .await
            .map_err(|error| Error(format!("The picture couldn't be made: {error}")))??;

        let user = self.account.set_picture(jpeg).await?;
        self.told_of_me();
        Ok(user)
    }

    /// Takes the user's picture off, so their initials show, and the account as it is now.
    pub async fn remove_picture(&self) -> Result<User, Error> {
        let user = self.account.remove_picture().await?;
        self.told_of_me();
        Ok(user)
    }

    /// The picture of `user`, a member of the org this device works in: what `xsocial://`
    /// answers the window with.
    pub async fn member_picture(&self, user: &str) -> Result<Fetched, Error> {
        let remote = self.account.remote()?;
        self.account.member_picture(remote.org(), user).await
    }

    /// Tells the window the user's account (shown in Settings) and the org's members changed.
    fn told_of_me(&self) {
        (self.notify)(&[Topic::Settings, Topic::Members]);
    }
}

/// The bytes of the image picked at `path`: refused past [`pictures::MAX_PICKED`] before a byte
/// is read, so a 2 GB video picked by mistake is never loaded.
async fn read_picked(path: &Path) -> Result<Vec<u8>, Error> {
    let shown = path.display();
    let size = tokio::fs::metadata(path)
        .await
        .map_err(|error| Error(format!("{shown} can't be read: {error}")))?
        .len();
    if size > pictures::MAX_PICKED {
        return Err(Error("A picture is at most 25 MB.".to_string()));
    }
    tokio::fs::read(path)
        .await
        .map_err(|error| Error(format!("{shown} can't be read: {error}")))
}
