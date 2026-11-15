//! Sends the org's schedules on LinkedIn through Publora (docs/cloud.md, §4): each reaction,
//! repost and comment a member scheduled on their leads, and those the app planned on their
//! settings, every one as the member's identity (docs/publora.md, §4); and each part of a boost,
//! as its advocate's account (docs/advocacy.md, §6; publisher/boosting.rs). Always through a key
//! of the org's reaching the account, which never leaves the API. Run by the org's Durable Object
//! (src/object.rs): its alarm calls [`Publisher::publish_due`], then sets itself for
//! [`Publisher::next_wake`].
//!
//! Each time, for each member with a part due: if they have scheduling on and their LinkedIn
//! connection chosen, and its pace allows it now ([`allowed_from`]: not paused after a limit,
//! a gap after their last, room under its ceiling; `xsocial_core::limits`), and their daily
//! limit lets the lead have it today in their time zone (`Schedules::hold_back`), the part due
//! earliest is sent. One part per member each time: the gap keeps the next at least 10 minutes
//! away anyway. Then the same for each advocate with a boost's part due. "Post now" sends a
//! lead's part at once through [`Publisher::send`], past the queue and the gap, but never while
//! LinkedIn has the account paused.
//!
//! A pace is the account's, not the member's (models/paces.rs): LinkedIn limits an account, so
//! whoever sends as it shares its pause, its gaps and its ceiling, counted from what went out as
//! it (`Schedules::sent_since`, by the account each part was claimed as).
//!
//! A part goes out in four steps:
//!
//! 1. its schedule is claimed (`sending`), so it is sent once, however many senders reach it;
//! 2. where it goes is read: a lead's activity from its Apify item
//!    (`xsocial_core::publora::target`), a boosted post from its publication in Publora;
//! 3. Publora makes it on LinkedIn;
//! 4. it is recorded as an engagement (source `schedule`), its schedule `done` and a clean send
//!    counted in its account's pace; or, when LinkedIn limited the account (429), it goes back in
//!    the queue, the pace learns the limit and the queue it is in is re-timed from the end of
//!    the pause ([`Publisher::limited`]); or, when it failed in passing (Publora unreachable, a
//!    timeout, its 5xx), back in the queue, tried again 5, 15 then 45 minutes later
//!    ([`retry_delay_ms`]) before failing; or, when Publora refused it otherwise, its schedule
//!    `failed`, with why, to retry or cancel.
//!
//! A sender that stops between 1 and 4 leaves its schedule `sending`: past [`SENDING_FOR`], the
//! next run queues a reaction again (giving it twice changes nothing) and fails anything else, as
//! it may or may not be on LinkedIn (`models::schedules::INTERRUPTED`).

mod boosting;

use futures_util::future::{join, try_join, try_join_all, try_join3};
use serde_json::{Map, Value};
use worker::Bucket;
use xsocial_core::engagements::{Content, Source};
use xsocial_core::limits::{DAY, Pace};
use xsocial_core::pacing;
use xsocial_core::publora::{Target, target};

use crate::cipher::Cipher;
use crate::collection::{bundle_key, item_key};
use crate::models::Db;
use crate::models::engagements::Made;
use crate::models::keys::SealedKey;
use crate::models::schedules::Schedule;
use crate::publora::Publora;
use crate::random;

/// How long a part may be `sending` before it is taken to be cut short: Publora takes at most a
/// minute a request, and a reaction takes three at most.
pub const SENDING_FOR: i64 = 5 * 60 * 1000;

/// What sending needs, from the Worker's environment: the database, the bucket the Apify items
/// are in, the key the org's secrets are sealed under, and where Publora is.
pub struct Publisher<'a> {
    pub db: &'a Db,
    pub files: &'a Bucket,
    pub secrets_key: Option<&'a str>,
    pub publora_url: &'a str,
}

/// Why [`Publisher::send`] did not make a part.
#[derive(Debug)]
pub enum NotSent {
    /// The org has no Publora key, or the member no LinkedIn connection chosen; the part stays
    /// due.
    NotSetUp,
    /// It is no longer waiting: another sender holds it, or it was cancelled.
    Taken,
    /// LinkedIn has the account paused, from a limit now or before: the part waits in the queue,
    /// re-timed with the rest of it to go from `until` (milliseconds) on.
    Limited { until: i64 },
    /// It failed in passing, for `reason`, and went back in the queue, to be tried again at
    /// `retry_at` (milliseconds).
    Retrying { retry_at: i64, reason: String },
    /// A boost's part whose post is not out yet: back in the queue, to look again at
    /// `recheck_at` (milliseconds).
    PostNotOut { recheck_at: i64 },
    /// A boost's part whose post is gone (deleted, back to a draft, failed): cancelled.
    PostGone,
    /// It could not be made, for this reason, which its schedule records as failed.
    Failed(String),
    /// The database, the bucket or the key failed; the part stays as it was, unless claimed.
    Broken(worker::Error),
}

impl From<worker::Error> for NotSent {
    fn from(error: worker::Error) -> Self {
        Self::Broken(error)
    }
}

/// Why [`make`] did not make a part: LinkedIn limited the account, asking it to wait this long
/// (milliseconds; `None` when it did not say); Publora refused the key it went through (401), for
/// the next key reaching the account to try; or it refused for this reason, in words to show.
enum Refused {
    Limited(Option<i64>),
    KeyRejected,
    /// It failed in passing (`publora::Error::is_passing`), for this reason: tried again later.
    Passing(String),
    Failed(String),
}

/// The most times a part is tried again after failing in passing, before it fails for good.
pub const MOST_ATTEMPTS: u32 = 3;

/// How long a part waits before its next try after failing in passing, by how many tries it has
/// had: 5, 15, then 45 minutes, in milliseconds.
const RETRY_DELAYS_MS: [i64; MOST_ATTEMPTS as usize] = [5 * 60_000, 15 * 60_000, 45 * 60_000];

/// How long a part that failed in passing after `attempts` earlier tries waits before the next;
/// `None` once it has had [`MOST_ATTEMPTS`]: it fails for good then.
///
/// | attempts | waits      |
/// | -------- | ---------- |
/// | 0        | 5 minutes  |
/// | 1        | 15 minutes |
/// | 2        | 45 minutes |
/// | 3        | none       |
pub fn retry_delay_ms(attempts: u32) -> Option<i64> {
    let index = usize::try_from(attempts).ok()?;
    RETRY_DELAYS_MS.get(index).copied()
}

/// One way a part can go out: a Publora client, and the org's key it holds (`None` for the
/// pretend Publora, which takes none), to mark refused should Publora refuse it.
pub struct Sender {
    pub publora: Publora,
    pub key_id: Option<String>,
}

/// What a queue's parts go out as: the account's Publora id ("linkedin-jane"), and the ways to
/// send as it, in the order to try them (never empty).
pub struct Senders {
    pub platform: String,
    pub senders: Vec<Sender>,
}

/// Whose queue a part is in: a member's, of their leads' parts; or an advocate's, of their
/// boosts' parts. What a limit re-times, and whose last act by hand a gap keeps after.
#[derive(Debug, Clone, Copy)]
enum QueueOwner<'a> {
    Member(&'a str),
    Advocate(&'a str),
}

/// Who sends a queue's parts: whose queue it is, and the account it goes out as.
struct SendingAs<'a> {
    owner: QueueOwner<'a>,
    account: &'a str,
}

/// A part claimed to go out: its schedule's id, who sends it, its tries so far, the account's
/// pace before it went, and when it was claimed.
struct ClaimedPart<'a> {
    id: &'a str,
    sending_as: SendingAs<'a>,
    attempts: u32,
    pace: &'a Pace,
    now: i64,
}

/// What to make on LinkedIn: the ways to send as the account, what, and where.
struct PartToMake<'a> {
    senders: &'a Senders,
    content: &'a Content,
    target: &'a Target,
}

/// A queue re-timed by a pace: whose queue, sent as which account, by what pace, and when.
struct Retiming<'a> {
    sending_as: &'a SendingAs<'a>,
    pace: &'a Pace,
    now: i64,
}

/// A lead's part Publora made: its schedule, the account it went out as ("linkedin-jane"), what
/// it made on LinkedIn as its URN (none for a reaction), the account's pace before it, and when.
struct Sent<'a> {
    schedule: &'a Schedule,
    account: &'a str,
    urn: Option<&'a str>,
    pace: &'a Pace,
    now: i64,
}

impl From<String> for Refused {
    fn from(reason: String) -> Self {
        Self::Failed(reason)
    }
}

impl From<crate::publora::Error> for Refused {
    /// A 429 is a limit, with how long LinkedIn asks to wait; a 401, the key refused; anything
    /// else, a refusal in words.
    fn from(error: crate::publora::Error) -> Self {
        if error.is_key_refused() {
            return Self::KeyRejected;
        }
        if error.is_passing() {
            return Self::Passing(error.to_string());
        }
        match error.limited() {
            Some(wait) => Self::Limited(wait),
            None => Self::Failed(error.to_string()),
        }
    }
}

/// The first moment from `now` on a member may send by their account's `pace`, given when they
/// last acted on LinkedIn (`last`, by hand or through the publisher) and when the publisher sent
/// as the account in the last 24 hours (`recent`, oldest first): what the pace allows
/// (`Pace::next_allowed`: after a pause, a gap after its last send, room under its ceiling),
/// and a shortest gap after anything they did by hand too. At 12:00, with the base pace, sent at
/// 11:40 and a like by hand at 11:55: 12:05.
pub fn allowed_from(pace: &Pace, now: i64, last: Option<i64>, recent: &[i64]) -> i64 {
    let by_pace = pace.next_allowed(now, recent);
    let after_last = last.map_or(now, |last| last + pace.gaps().min);
    by_pace.max(after_last)
}

impl Publisher<'_> {
    /// Makes `org`'s lead's part `id` on LinkedIn now, past the queue and the gap, as its member's
    /// identity through the first key reaching it that Publora takes
    /// ([`Publisher::find_member_senders`]), and records what came of it: an engagement, the
    /// schedule failed with why ([`NotSent::Failed`]), or, when LinkedIn limited the account,
    /// back in the queue ([`NotSent::Limited`]). While the account is paused, nothing is sent:
    /// the part waits for the pause's end with the rest. When Publora refuses every key reaching
    /// it, the part waits too ([`NotSent::NotSetUp`]), for a key to be saved again.
    pub async fn send(&self, org: &str, id: &str, now: i64) -> Result<(), NotSent> {
        let schedules = self.db.schedules();
        // The part, and the account it goes out as: refused while not set up.
        let schedule = schedules.find(org, id).await?.ok_or(NotSent::Taken)?;
        let member = schedule.member_id.as_str();
        // The ways to send as the member's identity, then that account's pace.
        let member_senders = self
            .find_member_senders(org, member, now)
            .await?
            .ok_or(NotSent::NotSetUp)?;
        let sending_as = SendingAs {
            owner: QueueOwner::Member(member),
            account: &member_senders.platform,
        };
        let pace = self.db.paces().get(org, sending_as.account).await?;
        // Paused (until 13:00, at 12:00): not sent, and the queue, this part in it, re-timed
        // from 13:00, so what the member sees is when it really goes.
        if let Some(until) = pace.paused_until.filter(|until| *until > now) {
            let retiming = Retiming {
                sending_as: &sending_as,
                pace: &pace,
                now,
            };
            self.retime(org, &retiming).await?;
            return Err(NotSent::Limited { until });
        }
        if !schedules.claim(org, id, sending_as.account, now).await? {
            return Err(NotSent::Taken);
        }
        let claimed_part = ClaimedPart {
            id,
            sending_as,
            attempts: schedule.attempts,
            pace: &pace,
            now,
        };
        // Where it goes, then made: made, refused for good, limited, or no key Publora takes,
        // each recorded as such.
        let target = match self.target(org, &schedule.activity_id).await {
            Ok(target) => target,
            Err(reason) => {
                return Err(self
                    .settle_refusal(org, &claimed_part, Refused::Failed(reason))
                    .await?);
            }
        };
        let part_to_make = PartToMake {
            senders: &member_senders,
            content: &schedule.content,
            target: &target,
        };
        match self
            .make_through_first_accepted_key(org, &part_to_make, now)
            .await?
        {
            Ok(urn) => {
                // Made as Publora answered, after `now`: the clock moved while it was asked.
                let sent = Sent {
                    schedule: &schedule,
                    account: claimed_part.sending_as.account,
                    urn: urn.as_deref(),
                    pace: &pace,
                    now: crate::now(),
                };
                self.record(org, &sent).await?;
                Ok(())
            }
            Err(refused) => Err(self.settle_refusal(org, &claimed_part, refused).await?),
        }
    }

    /// Records what `refused` came to for `claimed_part`, a lead's or a boost's alike, and
    /// answers it:
    ///
    /// | refused          | the part                                     | answer      |
    /// | ---------------- | -------------------------------------------- | ----------- |
    /// | limited (429)    | back in the queue, re-timed after the pause  | `Limited`   |
    /// | in passing       | tried again in 5, 15, 45 minutes, then fails | `Retrying`  |
    /// | for good         | failed, with why                             | `Failed`    |
    /// | every key        | back in the queue, never sent                | `NotSetUp`  |
    async fn settle_refusal(
        &self,
        org: &str,
        claimed_part: &ClaimedPart<'_>,
        refused: Refused,
    ) -> worker::Result<NotSent> {
        let schedules = self.db.schedules();
        let (id, now) = (claimed_part.id, claimed_part.now);
        match refused {
            Refused::Limited(wait) => {
                let until = self.limited(org, claimed_part, wait).await?;
                Ok(NotSent::Limited { until })
            }
            Refused::Failed(reason) => {
                schedules.fail(org, id, &reason, now).await?;
                Ok(NotSent::Failed(reason))
            }
            Refused::Passing(reason) => match retry_delay_ms(claimed_part.attempts) {
                Some(delay_ms) => {
                    let retry_at = now + delay_ms;
                    schedules.retry_later(org, id, retry_at, now).await?;
                    Ok(NotSent::Retrying { retry_at, reason })
                }
                None => {
                    schedules.fail(org, id, &reason, now).await?;
                    Ok(NotSent::Failed(reason))
                }
            },
            Refused::KeyRejected => {
                schedules.unclaim(org, id, now).await?;
                Ok(NotSent::NotSetUp)
            }
        }
    }

    /// Makes `part_to_make` through each of its senders in turn until Publora takes one: a key it
    /// refuses (401) is marked refused at `now` (models/keys.rs) and the next is tried.
    /// `KeyRejected` once every one was; any other answer is the first's that gave one.
    async fn make_through_first_accepted_key(
        &self,
        org: &str,
        part_to_make: &PartToMake<'_>,
        now: i64,
    ) -> worker::Result<Result<Option<String>, Refused>> {
        for sender in &part_to_make.senders.senders {
            let made = make(&sender.publora, part_to_make).await;
            let Err(Refused::KeyRejected) = made else {
                return Ok(made);
            };
            if let Some(key_id) = &sender.key_id {
                self.db.keys().mark_refused(org, key_id, now).await?;
            }
        }
        Ok(Err(Refused::KeyRejected))
    }

    /// The publisher's run at `now`: recovers what was cut short mid-send (a reaction queued
    /// again, anything else failed), then sends, for each of the org's members with a part due,
    /// the one due earliest, if their account's pace allows it now; then the same for each
    /// advocate (publisher/boosting.rs). True when anything changed (sent, failed, retried later,
    /// held back, re-timed after a limit, or cancelled), for the desktops to be told.
    pub async fn publish_due(&self, org: &str, now: i64) -> worker::Result<bool> {
        let schedules = self.db.schedules();
        // Parts claimed over 5 minutes ago (`SENDING_FOR`) were cut short mid-send.
        let mut changed = schedules
            .recover_interrupted_sends(org, now - SENDING_FOR, MOST_ATTEMPTS, now)
            .await?
            > 0;
        for member in schedules.due_members(org, now).await? {
            // A member who has not set up sending (scheduling off, no identity), or whose
            // account's pace does not allow it yet (paused, in the gap after its last, at its
            // ceiling), is left for a later run. The members go one after another, each send its
            // own.
            let member_settings = self.db.settings().member(org, &member).await?;
            let Some(account) = member_settings
                .publora_platform
                .as_deref()
                .filter(|_| member_settings.scheduling)
            else {
                continue;
            };
            let sending_as = SendingAs {
                owner: QueueOwner::Member(&member),
                account,
            };
            if self.allowed_for(org, &sending_as, now).await? > now {
                continue;
            }
            // Parts of leads at their daily limit today, in the member's time zone, move on to
            // a later day before the next is picked.
            if let Some(daily_limit) = member_settings.daily_limit {
                let today = pacing::day_of(now, &member_settings.zone());
                changed |= schedules
                    .hold_back(org, &member, now, daily_limit, today)
                    .await?
                    > 0;
            }
            // The part due earliest goes; anything else waits for the gap after it.
            let Some(next_part) = schedules.next_due(org, &member, now).await? else {
                continue;
            };
            changed |= settled_changed(self.send(org, &next_part.id, now).await)?;
        }
        changed |= self.publish_due_boost_parts(org, now).await?;
        Ok(changed)
    }

    /// When the publisher should run next, after `now`: the earliest of when the next part falls
    /// due, when a part being sent would be taken to be cut short, and, for each member and each
    /// advocate who can send and has a part due already, when their account's pace next lets
    /// them ([`allowed_from`], e.g. 12:05 at 12:00 after one at 11:55, or 14:00 when paused until
    /// then). `None` when nothing waits. One who cannot send (scheduling off, no connection, no
    /// key) waits for the change that lets them, which runs the publisher again.
    pub async fn next_wake(&self, org: &str, now: i64) -> worker::Result<Option<i64>> {
        let schedules = self.db.schedules();
        // The next part to fall due, when the oldest part being sent would be cut short
        // (claimed at 12:00 → 12:05), and who has a part overdue: read at once, as this runs
        // after every change to the org's data.
        let (next_due, oldest_sending, due_members) = try_join3(
            schedules.next_due_after(org, now),
            schedules.oldest_sending(org),
            schedules.due_members(org, now),
        )
        .await?;
        let mut wakes = vec![
            next_due,
            oldest_sending.map(|claimed| claimed + SENDING_FOR),
        ];
        // For each member who can send (scheduling on, and some key sending as their identity)
        // and has a part overdue, when their account's pace next allows: every member's read at
        // once.
        let member_wakes = try_join_all(due_members.iter().map(|member| async move {
            let (member_settings, member_senders) = try_join(
                self.db.settings().member(org, member),
                self.find_member_senders(org, member, now),
            )
            .await?;
            let Some(member_senders) = member_senders.filter(|_| member_settings.scheduling) else {
                return Ok::<_, worker::Error>(None);
            };
            let sending_as = SendingAs {
                owner: QueueOwner::Member(member),
                account: &member_senders.platform,
            };
            Ok(Some(self.allowed_for(org, &sending_as, now).await?))
        }))
        .await?;
        wakes.extend(member_wakes);
        wakes.extend(self.boost_wakes(org, now).await?);
        Ok(wakes.into_iter().flatten().min())
    }

    /// How `member`'s parts go out (docs/publora.md, §4): as their identity, the account they
    /// chose (`publora_platform`), through each working key of the org's reaching it, the
    /// publishing key first, then the oldest; the pretend Publora when the org mocks it. An
    /// account no synced key reaches yet (chosen before keys came) goes through the publishing
    /// key, as it always did. `None` until they chose an identity and some key can send as it.
    ///
    /// | org mocks it | identity | keys reaching it      | senders                |
    /// | ------------ | -------- | --------------------- | ---------------------- |
    /// | yes          | chosen   | any                   | the mock               |
    /// | no           | none     | any                   | none                   |
    /// | no           | chosen   | Acme ✓, Agency        | Acme, then Agency      |
    /// | no           | chosen   | none (not synced yet) | the publishing key     |
    /// | no           | chosen   | none, nor publishing  | none                   |
    pub async fn find_member_senders(
        &self,
        org: &str,
        member: &str,
        now: i64,
    ) -> worker::Result<Option<Senders>> {
        let member_settings = self.db.settings().member(org, member).await?;
        let Some(platform) = member_settings.publora_platform else {
            return Ok(None);
        };
        if let Some(account_senders) = self.find_account_senders(org, &platform, now).await? {
            return Ok(Some(account_senders));
        }
        let Some(publishing_key) = self.db.keys().find_publishing(org).await? else {
            return Ok(None);
        };
        Ok(Some(Senders {
            platform,
            senders: vec![self.key_sender(&publishing_key)?],
        }))
    }

    /// How a part goes out as the account `platform` ("linkedin-jane"): the pretend Publora when
    /// the org mocks it, else through each working key of the org's reaching it, the publishing
    /// key first, then the oldest. `None` when no working key reaches it.
    async fn find_account_senders(
        &self,
        org: &str,
        platform: &str,
        now: i64,
    ) -> worker::Result<Option<Senders>> {
        let org_settings = self.db.settings().org(org).await?;
        if org_settings.mock_publora {
            let mock_sender = Sender {
                publora: Publora::mock(now),
                key_id: None,
            };
            return Ok(Some(Senders {
                platform: platform.to_string(),
                senders: vec![mock_sender],
            }));
        }
        let sending_keys = self
            .db
            .keys()
            .list_working_keys_reaching_account(org, platform)
            .await?;
        if sending_keys.is_empty() {
            return Ok(None);
        }
        let mut key_senders = Vec::with_capacity(sending_keys.len());
        for sending_key in &sending_keys {
            key_senders.push(self.key_sender(sending_key)?);
        }
        Ok(Some(Senders {
            platform: platform.to_string(),
            senders: key_senders,
        }))
    }

    /// A way to send through `sealed_key`: Publora with its value, unsealed.
    fn key_sender(&self, sealed_key: &SealedKey) -> worker::Result<Sender> {
        Ok(Sender {
            publora: Publora::new(self.publora_url, self.open_key(sealed_key)?),
            key_id: Some(sealed_key.key.id.clone()),
        })
    }

    /// The org's Publora account, at `now`: the pretend one when the org mocks it (src/mock.rs;
    /// only a local API lets it, `mock::allowed_at`), else the real one with the org's key; `None`
    /// until an admin saves the key.
    ///
    /// | org mocks it | key saved | client   |
    /// | ------------ | --------- | -------- |
    /// | yes          | any       | the mock |
    /// | no           | yes       | Publora  |
    /// | no           | no        | none     |
    pub async fn client(&self, org: &str, now: i64) -> worker::Result<Option<Publora>> {
        // Whether it mocks Publora, and its key, read at once; the key, and whether it could be
        // read, matter only when it doesn't mock.
        let (settings, key) = join(self.db.settings().org(org), self.key(org)).await;
        if settings?.mock_publora {
            return Ok(Some(Publora::mock(now)));
        }
        Ok(key?.map(|key| Publora::new(self.publora_url, key)))
    }

    /// The org's publishing Publora key (docs/publora.md, §2), unsealed under its own place;
    /// `None` until the org has one.
    pub async fn key(&self, org: &str) -> worker::Result<Option<String>> {
        let Some(publishing_key) = self.db.keys().find_publishing(org).await? else {
            return Ok(None);
        };
        Ok(Some(self.open_key(&publishing_key)?))
    }

    /// `sealed_key`'s value, unsealed under its own place.
    fn open_key(&self, sealed_key: &SealedKey) -> worker::Result<String> {
        let cipher = Cipher::new(self.secrets_key)
            .map_err(|error| worker::Error::RustError(error.to_string()))?;
        cipher
            .open(&sealed_key.sealed, &sealed_key.place)
            .map_err(|error| worker::Error::RustError(error.to_string()))
    }

    /// When `sending_as` may next send in `org`, from `now` on, as [`allowed_from`] reads the
    /// account's pace, the last act by hand on LinkedIn of a member's queue (an advocate's is not
    /// known), and what the publisher sent as the account in the last 24 hours.
    async fn allowed_for(
        &self,
        org: &str,
        sending_as: &SendingAs<'_>,
        now: i64,
    ) -> worker::Result<i64> {
        let schedules = self.db.schedules();
        let last_acted = async {
            match sending_as.owner {
                QueueOwner::Member(member) => schedules.last_acted(org, member).await,
                QueueOwner::Advocate(_) => Ok(None),
            }
        };
        // The three read at once.
        let (pace, last, recent) = try_join3(
            self.db.paces().get(org, sending_as.account),
            last_acted,
            schedules.sent_since(org, sending_as.account, now - DAY),
        )
        .await?;
        Ok(allowed_from(&pace, now, last, &recent))
    }

    /// Records that LinkedIn limited `claimed_part`'s account as it went out, asking it to wait
    /// `wait` (milliseconds; `None` when it did not say): the part back in the queue, the pace
    /// that learned the limit (`Pace::limited`: paused, its gaps stretched, a ceiling at 80% of
    /// what went out in the last 24 hours) kept, and the queue it is in re-timed from the end of
    /// the pause. Answers when the pause ends.
    async fn limited(
        &self,
        org: &str,
        claimed_part: &ClaimedPart<'_>,
        wait: Option<i64>,
    ) -> worker::Result<i64> {
        let schedules = self.db.schedules();
        let now = claimed_part.now;
        // Back in the queue, to be re-timed with the rest: it was never made.
        schedules.unclaim(org, claimed_part.id, now).await?;
        // What went out as the account in the 24 hours before (20 → at most 16 from now on),
        // then the pace that learned it.
        let recent = schedules
            .sent_since(org, claimed_part.sending_as.account, now - DAY)
            .await?;
        let sent_count = u32::try_from(recent.len()).unwrap_or(u32::MAX);
        let learned_pace = claimed_part.pace.limited(now, wait, sent_count);
        let retiming = Retiming {
            sending_as: &claimed_part.sending_as,
            pace: &learned_pace,
            now,
        };
        self.retime(org, &retiming).await?;
        Ok(learned_pace.paused_until.unwrap_or(now))
    }

    /// Keeps `retiming`'s pace as its account's, and re-times its queue by it (`Pace::retime`: in
    /// order, from the end of its pause, its stretched gaps apart, under its ceiling, none earlier
    /// than it was), in one batch.
    async fn retime(&self, org: &str, retiming: &Retiming<'_>) -> worker::Result<()> {
        let schedules = self.db.schedules();
        let account = retiming.sending_as.account;
        let now = retiming.now;
        let waiting = match retiming.sending_as.owner {
            QueueOwner::Member(member) => schedules.waiting(org, member).await?,
            QueueOwner::Advocate(advocate) => schedules.waiting_for_advocate(org, advocate).await?,
        };
        let recent = schedules.sent_since(org, account, now - DAY).await?;
        // One draw for each part's gap, as the planning draws them.
        let mut random_fractions = Vec::with_capacity(waiting.len());
        for _ in &waiting {
            random_fractions.push(
                random::fraction().map_err(|error| worker::Error::RustError(error.to_string()))?,
            );
        }
        // Each part with its new time, in the queue's order.
        let due_times: Vec<i64> = waiting.iter().map(|(_, due_at)| *due_at).collect();
        let new_times = retiming
            .pace
            .retime(&due_times, &recent, now, &random_fractions);
        let moves: Vec<(String, i64)> = waiting
            .into_iter()
            .map(|(id, _)| id)
            .zip(new_times)
            .collect();
        self.db
            .batch(vec![
                self.db.paces().save(org, account, retiming.pace, now)?,
                schedules.move_all(org, &moves, now)?,
            ])
            .await
    }

    /// Where `org`'s activity `activity` is on LinkedIn, read from its link and its Apify item
    /// in R2; or why that cannot be told, in words for the member.
    async fn target(&self, org: &str, activity: &str) -> Result<Target, String> {
        // The activity's item, and the bundle of its scrape it is kept in.
        let broken = |error: worker::Error| format!("its activity could not be read: {error}");
        let item = self
            .db
            .activities()
            .item(org, activity)
            .await
            .map_err(broken)?
            .ok_or("its activity is no longer collected")?;
        let bundle = self
            .files
            .get(bundle_key(org, &item.scrape_id))
            .execute()
            .await
            .map_err(broken)?;
        let text = match bundle.as_ref().and_then(|object| object.body()) {
            Some(body) => body.text().await.map_err(broken)?,
            None => String::new(),
        };
        // A bundle that is missing or not JSON is read as empty: a comment's target is in its
        // link anyway.
        let items: Map<String, Value> = serde_json::from_str(&text).unwrap_or_default();
        let raw = items
            .get(&item_key(item.kind, &item.external_id))
            .cloned()
            .unwrap_or_default();
        target(item.kind, &item.url, &raw).ok_or_else(|| {
            "could not tell where it is on LinkedIn from what Apify collected".to_string()
        })
    }

    /// Records that Publora made `sent`: the member's engagement on its activity, in place of any
    /// reaction standing, the schedule `done` as it, and a clean send counted in its account's
    /// pace (`Pace::sent`), in one batch. When the member made the same by hand meanwhile (the
    /// reaction stands, the post is reposted), nothing new is recorded, and the schedule is
    /// `cancelled`.
    async fn record(&self, org: &str, sent: &Sent<'_>) -> worker::Result<()> {
        let schedule = sent.schedule;
        let now = sent.now;
        let engagements = self.db.engagements();
        let id = random::id().map_err(|error| worker::Error::RustError(error.to_string()))?;
        let made = Made {
            id: &id,
            member: &schedule.member_id,
            activity: &schedule.activity_id,
            content: &schedule.content,
            linkedin_urn: sent.urn,
            source: Source::Schedule,
            made_at: now,
            now,
        };
        // The engagement: a reaction replaces the one standing, unless it is the same.
        let mut statements = Vec::new();
        if let Content::Reaction { reaction } = &schedule.content {
            let standing = engagements
                .standing_reaction(org, &schedule.member_id, &schedule.activity_id)
                .await?;
            if standing != Some(*reaction) {
                statements.push(engagements.undo_reaction(
                    org,
                    &schedule.member_id,
                    &schedule.activity_id,
                    now,
                )?);
                statements.push(engagements.record(org, &made)?);
            }
        } else {
            statements.push(engagements.record(org, &made)?);
        }
        // The schedule finished, and the clean send counted.
        statements.push(self.db.schedules().finish(org, &schedule.id, &id, now)?);
        statements.push(
            self.db
                .paces()
                .save(org, sent.account, &sent.pace.sent(), now)?,
        );
        self.db.batch(statements).await
    }
}

/// Makes `part_to_make` through `publora`: its reaction, its repost, or its comment, as its
/// senders' account. What it made, as its URN on LinkedIn (none for a reaction), or why it could
/// not ([`Refused`]: a limit, or a refusal in words).
async fn make(publora: &Publora, part_to_make: &PartToMake<'_>) -> Result<Option<String>, Refused> {
    let platform = part_to_make.senders.platform.as_str();
    let posted_id = part_to_make.target.posted_id.as_str();
    match part_to_make.content {
        Content::Reaction { reaction } => {
            publora.react(platform, posted_id, *reaction).await?;
            Ok(None)
        }
        Content::Repost => Ok(Some(publora.repost(platform, posted_id).await?)),
        Content::Comment { text } => Ok(Some(
            publora.comment(platform, part_to_make.target, text).await?,
        )),
    }
}

/// Whether a send's outcome changed anything for the desktops to be told (sent, failed,
/// retried later, re-timed, cancelled, put back to wait for its post), or the database's error.
/// A part another sender holds, or one not set up, changed nothing.
fn settled_changed(outcome: Result<(), NotSent>) -> worker::Result<bool> {
    match outcome {
        Ok(())
        | Err(
            NotSent::Failed(_)
            | NotSent::Limited { .. }
            | NotSent::Retrying { .. }
            | NotSent::PostNotOut { .. }
            | NotSent::PostGone,
        ) => Ok(true),
        Err(NotSent::NotSetUp | NotSent::Taken) => Ok(false),
        Err(NotSent::Broken(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xsocial_core::limits::Pace;

    const MINUTE: i64 = 60 * 1000;

    // `retry_delay_ms`'s table, row by row.
    #[test]
    fn waits_longer_before_each_retry_then_gives_up() {
        assert_eq!(retry_delay_ms(0), Some(5 * MINUTE));
        assert_eq!(retry_delay_ms(1), Some(15 * MINUTE));
        assert_eq!(retry_delay_ms(2), Some(45 * MINUTE));
        assert_eq!(retry_delay_ms(MOST_ATTEMPTS), None);
    }

    #[test]
    fn waits_for_the_pace_and_a_gap_after_what_was_done_by_hand() {
        let noon = 12 * 60 * MINUTE;
        let paused = Pace {
            paused_until: Some(noon + 2 * 60 * MINUTE),
            ..Pace::default()
        };

        assert_eq!(
            allowed_from(
                &Pace::default(),
                noon,
                Some(noon - 5 * MINUTE),
                &[noon - 20 * MINUTE]
            ),
            noon + 5 * MINUTE
        );
        assert_eq!(allowed_from(&Pace::default(), noon, None, &[]), noon);
        assert_eq!(
            allowed_from(&paused, noon, Some(noon - 5 * MINUTE), &[]),
            noon + 2 * 60 * MINUTE
        );
    }
}
