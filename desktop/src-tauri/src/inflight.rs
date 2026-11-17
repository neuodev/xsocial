//! Reads asked again while the same read is still on its way share its answer, rather than each
//! asking the API anew. A change to the org reloads what shows it, and several things often show
//! the same (the window's chat, its panel's, MCP's): before, one "changed" asked the API for the
//! same chat three times at once, and the account (`/v1/me`, `/v1/orgs`) twice.
//!
//! Only reads go through it (`GET`, cloud.rs): two of the same write are meant to happen twice.
//! A read that starts once the first answered asks the API again: only reads at the same moment
//! share.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Mutex, PoisonError};

use tokio::sync::oneshot;

/// The reads on their way, by what they ask (a path and who asks), each with the readers waiting
/// for its answer.
pub struct ReadsInFlight<A> {
    followers_by_key: Mutex<HashMap<String, Vec<oneshot::Sender<A>>>>,
}

impl<A: Clone> ReadsInFlight<A> {
    /// No read on its way.
    pub fn new() -> Self {
        Self {
            followers_by_key: Mutex::new(HashMap::new()),
        }
    }

    /// The answer of `request`, which reads what `key` names: run now, unless the same `key` is
    /// being read already, whose answer it then waits for and shares. Should the read it waits for
    /// be given up (its caller dropped it), it runs `request` itself.
    ///
    /// | being read for `key` | `request` | answer                  |
    /// | -------------------- | --------- | ----------------------- |
    /// | none                 | runs      | its own                 |
    /// | one                  | not run   | the one being read's    |
    /// | one, then given up   | runs      | its own                 |
    pub async fn read_or_join(&self, key: String, request: impl Future<Output = A>) -> A {
        match self.lead_or_follow(&key) {
            Role::Follower(answer) => match answer.await {
                Ok(answer) => answer,
                // The read it waited for was given up before answering.
                Err(_) => request.await,
            },
            Role::Leader => {
                let running = RunningRead {
                    reads: self,
                    key: Some(key),
                };
                let answer = request.await;
                running.answer_followers(&answer);
                answer
            }
        }
    }

    /// Whether this read leads `key` (none on its way: it runs, the others wait for it) or
    /// follows the one on its way (the receiver its answer comes on). A panic elsewhere while
    /// holding the map leaves it as it was ([`PoisonError::into_inner`]), never unusable.
    fn lead_or_follow(&self, key: &str) -> Role<A> {
        let mut followers_by_key = self
            .followers_by_key
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(followers) = followers_by_key.get_mut(key) {
            let (sender, receiver) = oneshot::channel();
            followers.push(sender);
            return Role::Follower(receiver);
        }
        followers_by_key.insert(key.to_string(), Vec::new());
        Role::Leader
    }
}

impl<A: Clone> Default for ReadsInFlight<A> {
    fn default() -> Self {
        Self::new()
    }
}

/// What a read does for its key: runs it, or waits for the one on its way.
enum Role<A> {
    Leader,
    Follower(oneshot::Receiver<A>),
}

/// The read running for `key`, until it answers its followers. Dropped before (its caller gave
/// it up mid-way), it takes the key off the map: the followers' receivers then close, and each
/// runs its own read rather than waiting for an answer that never comes.
struct RunningRead<'a, A: Clone> {
    reads: &'a ReadsInFlight<A>,
    /// The key it runs for; `None` once it answered.
    key: Option<String>,
}

impl<A: Clone> RunningRead<'_, A> {
    /// Gives `answer` to every follower waiting, and takes the key off the map, so the next read
    /// of it asks anew.
    fn answer_followers(mut self, answer: &A) {
        for follower in self.take_followers() {
            // A follower given up meanwhile has no one to tell.
            let _ = follower.send(answer.clone());
        }
    }

    /// The followers waiting, the key taken off the map; none once taken.
    fn take_followers(&mut self) -> Vec<oneshot::Sender<A>> {
        let Some(key) = self.key.take() else {
            return Vec::new();
        };
        let mut followers_by_key = self
            .reads
            .followers_by_key
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        followers_by_key.remove(&key).unwrap_or_default()
    }
}

impl<A: Clone> Drop for RunningRead<'_, A> {
    /// Given up before answering: its followers' senders are dropped, which closes their
    /// receivers.
    fn drop(&mut self) {
        drop(self.take_followers());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::Notify;

    use super::*;

    /// A read that counts its runs and answers `answer` once `go` is notified.
    async fn counted_read(runs: &AtomicUsize, go: &Notify, answer: &str) -> String {
        runs.fetch_add(1, Ordering::SeqCst);
        go.notified().await;
        answer.to_string()
    }

    #[tokio::test]
    async fn reads_of_the_same_key_at_once_share_one_answer() {
        let reads = ReadsInFlight::<String>::new();
        let runs = AtomicUsize::new(0);
        let go = Notify::new();

        let first = reads.read_or_join("GET /me".into(), counted_read(&runs, &go, "jane"));
        let second = reads.read_or_join("GET /me".into(), counted_read(&runs, &go, "omar"));
        let answers = tokio::join!(first, second, async {
            tokio::task::yield_now().await;
            go.notify_waiters();
        });

        assert_eq!((answers.0.as_str(), answers.1.as_str()), ("jane", "jane"));
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn reads_of_different_keys_each_run() {
        let reads = ReadsInFlight::<String>::new();
        let runs = AtomicUsize::new(0);
        let go = Notify::new();

        let me = reads.read_or_join("GET /me".into(), counted_read(&runs, &go, "jane"));
        let orgs = reads.read_or_join("GET /orgs".into(), counted_read(&runs, &go, "acme"));
        let answers = tokio::join!(me, orgs, async {
            tokio::task::yield_now().await;
            go.notify_waiters();
        });

        assert_eq!((answers.0.as_str(), answers.1.as_str()), ("jane", "acme"));
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_read_after_the_first_answered_asks_again() {
        let reads = ReadsInFlight::<String>::new();

        let first = reads
            .read_or_join("GET /me".into(), async { "jane".to_string() })
            .await;
        let later = reads
            .read_or_join("GET /me".into(), async { "jane, renamed".to_string() })
            .await;

        assert_eq!((first.as_str(), later.as_str()), ("jane", "jane, renamed"));
    }

    #[tokio::test]
    async fn a_follower_runs_its_own_read_when_the_leader_is_given_up() {
        let reads = Arc::new(ReadsInFlight::<String>::new());
        let never = Arc::new(Notify::new());

        // The leader waits forever, then is given up (dropped) while the follower waits on it.
        let leading = {
            let reads = Arc::clone(&reads);
            let never = Arc::clone(&never);
            tokio::spawn(async move {
                reads
                    .read_or_join("GET /me".into(), async move {
                        never.notified().await;
                        "never".to_string()
                    })
                    .await
            })
        };
        tokio::task::yield_now().await;
        let following = {
            let reads = Arc::clone(&reads);
            tokio::spawn(async move {
                reads
                    .read_or_join("GET /me".into(), async { "its own".to_string() })
                    .await
            })
        };
        tokio::task::yield_now().await;
        leading.abort();

        assert_eq!(following.await.unwrap(), "its own");
    }
}
