//! What "@" searches in that changes rarely and is slow to read (the org's latest posts, its
//! channels, its members, its strategy), each kept a while once read, so the searches made as
//! one types (one at each pause) read it once rather than at every pause. Only the searching
//! reads these: what a message references is read afresh as it is sent (state/referable.rs), so
//! its snapshot is never a minute old.

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

use super::Error;

/// How long what was read serves "@" before it is read again: a whole message's typing reads it
/// once, and a channel connected a minute ago is found.
pub const FRESH_FOR: Duration = Duration::from_secs(60);

/// Something read for "@", and when; nothing until it is first read.
///
/// An async lock, held while it is read, so searches asked meanwhile wait for that one read and
/// find it read, rather than each making its own.
pub struct Recent<T> {
    held: Mutex<Option<(Arc<T>, Instant)>>,
}

impl<T> Default for Recent<T> {
    fn default() -> Self {
        Self {
            held: Mutex::new(None),
        }
    }
}

impl<T> Recent<T> {
    /// What was read under [`FRESH_FOR`] ago, else what `read` reads now, kept from then on. A
    /// failed read keeps nothing, so the next search tries again.
    ///
    ///   read at 10:00:00 → asked at 10:00:40: the same, not read; at 10:01:05: read again
    pub async fn get<F, Read>(&self, read: F) -> Result<Arc<T>, Error>
    where
        F: FnOnce() -> Read,
        Read: Future<Output = Result<T, Error>>,
    {
        let mut held = self.held.lock().await;
        if let Some((kept, read_at)) = held.as_ref()
            && read_at.elapsed() < FRESH_FOR
        {
            return Ok(kept.clone());
        }
        let fresh = Arc::new(read().await?);
        *held = Some((fresh.clone(), Instant::now()));
        Ok(fresh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Read once, it serves the searches after it without reading again; a failed read keeps
    // nothing, so the next one reads.
    #[tokio::test]
    async fn reads_once_then_serves_what_it_read() {
        let recent: Recent<Vec<&str>> = Recent::default();

        let failed = recent
            .get(|| async { Err(Error("Publora is down".to_string())) })
            .await;
        let first = recent.get(|| async { Ok(vec!["jane"]) }).await;
        let second = recent.get(|| async { Ok(vec!["omar"]) }).await;

        assert!(failed.is_err());
        assert_eq!(first.map(|kept| kept.to_vec()), Ok(vec!["jane"]));
        assert_eq!(second.map(|kept| kept.to_vec()), Ok(vec!["jane"]));
    }
}
