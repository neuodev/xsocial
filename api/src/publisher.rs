//! Sends the org's schedules on LinkedIn through Publora (docs/cloud.md, §4): each reaction,
//! repost and comment a member scheduled, and those the app planned on their settings, every one
//! as the member's own LinkedIn connection, with the org's Publora key, which never leaves the
//! API. The desktop's publisher.rs, run by the org's Durable Object (src/object.rs) instead of a
//! loop on the desktop: its alarm calls [`Publisher::publish_due`], then sets itself for
//! [`Publisher::next_wake`].
//!
//! Each time, for each member with a part due: if they have scheduling on and their LinkedIn
//! connection chosen, and pacing allows it now (a gap after the last, at any hour;
//! `xsocial_core::pacing`), and their daily limit lets the lead have it today in their time
//! zone ([`Schedules::hold_back`]), the part due earliest is sent. One part per member each
//! time: the gap keeps the next at least 10 minutes away anyway. "Post now" sends at once
//! through [`Publisher::send`], skipping all of that.
//!
//! A part goes out in four steps:
//!
//! 1. its schedule is claimed (`sending`), so it is sent once, however many senders reach it;
//! 2. where it goes is read from the Apify item of its activity (`xsocial_core::publora::target`);
//! 3. Publora makes it on LinkedIn;
//! 4. it is recorded as the member's engagement (source `schedule`), and its schedule `done`; or,
//!    when Publora refused it, its schedule `failed`, with why, for the member to retry or cancel.
//!
//! A sender that stops between 1 and 4 leaves its schedule `sending`: past [`SENDING_FOR`], the
//! next run fails it, as it may or may not be on LinkedIn (`models::schedules::INTERRUPTED`).

use serde_json::{Map, Value};
use worker::Bucket;
use xsocial_core::engagements::{Content, Source};
use xsocial_core::pacing;
use xsocial_core::publora::{Target, target};

use crate::cipher::Cipher;
use crate::collection::{bundle_key, item_key};
use crate::models::Db;
use crate::models::engagements::Made;
use crate::models::schedules::Schedule;
use crate::models::settings::Secret;
use crate::publora::Publora;
use crate::random;
use crate::settings::place;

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

impl Publisher<'_> {
    /// Makes `org`'s schedule `id` on LinkedIn now, whatever pacing says, and records what came
    /// of it: an engagement, or the schedule failed with why ([`NotSent::Failed`]).
    pub async fn send(&self, org: &str, id: &str, now: i64) -> Result<(), NotSent> {
        let schedules = self.db.schedules();
        let schedule = schedules.find(org, id).await?.ok_or(NotSent::Taken)?;
        let (publora, platform) = self
            .account(org, &schedule.member_id, now)
            .await?
            .ok_or(NotSent::NotSetUp)?;
        if !schedules.claim(org, id, now).await? {
            return Err(NotSent::Taken);
        }
        match self.make(org, &publora, &platform, &schedule).await {
            Ok(urn) => {
                // Made as Publora answered, after `now`: the clock moved while it was asked.
                self.record(org, &schedule, urn.as_deref(), crate::now())
                    .await?;
                Ok(())
            }
            Err(reason) => {
                schedules.fail(org, id, &reason, now).await?;
                Err(NotSent::Failed(reason))
            }
        }
    }

    /// The publisher's run at `now`: fails what was cut short mid-send, then sends, for each of
    /// the org's members with a part due, the one due earliest, if pacing allows it now. True
    /// when anything changed (sent, failed or held back), for the desktops to be told.
    pub async fn publish_due(&self, org: &str, now: i64) -> worker::Result<bool> {
        let schedules = self.db.schedules();
        // Parts claimed over 5 minutes ago (`SENDING_FOR`) were cut short mid-send: failed.
        let mut changed = schedules
            .fail_interrupted(org, now - SENDING_FOR, now)
            .await?
            > 0;
        for member in schedules.due_members(org, now).await? {
            // A member who has not set up sending, or still in the gap after their last part
            // (12:00 after 11:55: not before 12:05), is left for a later run.
            let settings = self.db.settings().member(org, &member).await?;
            if !settings.scheduling || settings.publora_platform.is_none() {
                continue;
            }
            let last = schedules.last_acted(org, &member).await?;
            if !pacing::may_publish(now, last) {
                continue;
            }
            // Parts of leads at their daily limit today, in the member's time zone, move on to
            // a later day before the next is picked.
            if let Some(limit) = settings.daily_limit {
                let today = pacing::day_of(now, &settings.zone());
                changed |= schedules.hold_back(org, &member, now, limit, today).await? > 0;
            }
            // The part due earliest goes; anything else waits for the gap after it.
            let Some(next) = schedules.next_due(org, &member, now).await? else {
                continue;
            };
            match self.send(org, &next.id, now).await {
                Ok(()) | Err(NotSent::Failed(_)) => changed = true,
                Err(NotSent::NotSetUp | NotSent::Taken) => {}
                Err(NotSent::Broken(error)) => return Err(error),
            }
        }
        Ok(changed)
    }

    /// When the publisher should run next, after `now`: the earliest of when the next part falls
    /// due, when a part being sent would be taken to be cut short, and, for each member who can
    /// send and has a part due already, when pacing next lets them (`pacing::next_allowed`,
    /// e.g. 12:05 at 12:00 after one at 11:55). `None` when nothing waits. A member who cannot
    /// send (scheduling off, no connection, no key) waits for the change that lets them, which
    /// runs the publisher again.
    pub async fn next_wake(&self, org: &str, now: i64) -> worker::Result<Option<i64>> {
        let schedules = self.db.schedules();
        // The next part to fall due, and when the oldest part being sent would be cut short
        // (claimed at 12:00 → 12:05).
        let mut wakes = vec![
            schedules.next_due_after(org, now).await?,
            schedules
                .oldest_sending(org)
                .await?
                .map(|claimed| claimed + SENDING_FOR),
        ];
        // For each member who can send and has a part overdue, the end of their gap.
        if self.key(org).await?.is_some() {
            for member in schedules.due_members(org, now).await? {
                let settings = self.db.settings().member(org, &member).await?;
                if !settings.scheduling || settings.publora_platform.is_none() {
                    continue;
                }
                let last = schedules.last_acted(org, &member).await?;
                wakes.push(Some(pacing::next_allowed(now, last)));
            }
        }
        Ok(wakes.into_iter().flatten().min())
    }

    /// The org's Publora account and `member`'s LinkedIn connection in it; `None` until both
    /// are set (Settings).
    pub async fn account(
        &self,
        org: &str,
        member: &str,
        now: i64,
    ) -> worker::Result<Option<(Publora, String)>> {
        let Some(publora) = self.client(org, now).await? else {
            return Ok(None);
        };
        let settings = self.db.settings().member(org, member).await?;
        Ok(settings
            .publora_platform
            .map(|platform| (publora, platform)))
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
        if self.db.settings().org(org).await?.mock_publora {
            return Ok(Some(Publora::mock(now)));
        }
        let key = self.key(org).await?;
        Ok(key.map(|key| Publora::new(self.publora_url, key)))
    }

    /// The org's Publora key, unsealed; `None` until an admin sets it.
    pub async fn key(&self, org: &str) -> worker::Result<Option<String>> {
        let Some(sealed) = self.db.settings().secret(org, Secret::PubloraKey).await? else {
            return Ok(None);
        };
        let cipher = Cipher::new(self.secrets_key)
            .map_err(|error| worker::Error::RustError(error.to_string()))?;
        let key = cipher
            .open(&sealed.sealed, &place(org, Secret::PubloraKey))
            .map_err(|error| worker::Error::RustError(error.to_string()))?;
        Ok(Some(key))
    }

    /// Makes what `schedule` holds through Publora: its reaction, its repost, or its comment.
    /// What it made, as its URN on LinkedIn (none for a reaction), or why it could not, in words
    /// for the member.
    async fn make(
        &self,
        org: &str,
        publora: &Publora,
        platform: &str,
        schedule: &Schedule,
    ) -> Result<Option<String>, String> {
        let target = self.target(org, &schedule.activity_id).await?;
        match &schedule.content {
            Content::Reaction { reaction } => {
                publora
                    .react(platform, &target.posted_id, *reaction)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(None)
            }
            Content::Repost => publora
                .repost(platform, &target.posted_id)
                .await
                .map(Some)
                .map_err(|error| error.to_string()),
            Content::Comment { text } => publora
                .comment(platform, &target, text)
                .await
                .map(Some)
                .map_err(|error| error.to_string()),
        }
    }

    /// Where `org`'s activity `activity` is on LinkedIn, read from its link and its Apify item
    /// in R2; or why that cannot be told, in words for the member.
    async fn target(&self, org: &str, activity: &str) -> Result<Target, String> {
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

    /// Records that Publora made `schedule` at `now`, as `urn` on LinkedIn (none for a
    /// reaction): the member's engagement on its activity, in place of any reaction standing,
    /// and the schedule `done` as it, in one batch. When the member made the same by hand
    /// meanwhile (the reaction stands, the post is reposted), nothing new is recorded, and the
    /// schedule is `cancelled`.
    async fn record(
        &self,
        org: &str,
        schedule: &Schedule,
        urn: Option<&str>,
        now: i64,
    ) -> worker::Result<()> {
        let engagements = self.db.engagements();
        let id = random::id().map_err(|error| worker::Error::RustError(error.to_string()))?;
        let made = Made {
            id: &id,
            member: &schedule.member_id,
            activity: &schedule.activity_id,
            content: &schedule.content,
            linkedin_urn: urn,
            source: Source::Schedule,
            made_at: now,
            now,
        };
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
        statements.push(self.db.schedules().finish(org, &schedule.id, &id, now)?);
        self.db.batch(statements).await
    }
}
