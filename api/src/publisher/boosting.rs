//! Sending boosts' parts (docs/advocacy.md, §6): each advocate's due part goes out as their
//! account, through a key of the org's reaching it, paced by that account, as a lead's part is
//! (the publisher's engine, publisher.rs: claimed, limited, retried, recovered alike). What
//! differs is where it goes and what it records:
//!
//! - **Where:** the publication's post on the part's channel, read from Publora (the pretend one
//!   when the org mocks it) through the publishing key, by core's `boosting::post_standing`: out,
//!   it goes on that post; not out yet, it waits 5 minutes and looks again, giving up 2 hours past
//!   the publication's time; gone (deleted, back to a draft, failed), it is cancelled.
//! - **What:** the advocate's engagement on the post (models/engagements.rs, `MadeOnPost`).

use futures_util::future::try_join_all;
use xsocial_core::boosting::{PostStanding, post_standing};
use xsocial_core::publications::{Ours, Publication};
use xsocial_core::publora::Target;

use super::{
    ClaimedPart, NotSent, PartToMake, Publisher, QueueOwner, Refused, Retiming, Senders, SendingAs,
    settled_changed,
};
use crate::models::engagements::MadeOnPost;
use crate::models::schedules::{BoostPart, Requeue};
use crate::publora::Publora;
use crate::random;

/// Why a boost's post can't be read: what to say when the post never went out.
const NEVER_WENT_OUT: &str = "the post did not go out within 2 hours of its time";

/// What the org has no publishing key for: the publication's post can't be read.
const NO_PUBLISHING_KEY: &str = "the org has no Publora key that publishes, to find its post";

/// A boost's part Publora made: the part, the account it went out as, what it made on LinkedIn
/// as its URN (none for a reaction), the account's pace before it, and when.
struct SentOnPost<'a> {
    boost_part: &'a BoostPart,
    account: &'a str,
    urn: Option<&'a str>,
    pace: &'a xsocial_core::limits::Pace,
    now: i64,
}

impl Publisher<'_> {
    /// Makes `org`'s boost part `id` on LinkedIn now as its advocate's account, on its
    /// publication's post, and records what came of it, as [`Publisher::send`] a lead's: an
    /// engagement on the post; failed, limited, retried later; or, as its post stands, put back
    /// to look again ([`NotSent::PostNotOut`]) or cancelled ([`NotSent::PostGone`]).
    pub async fn send_boost_part(&self, org: &str, id: &str, now: i64) -> Result<(), NotSent> {
        let schedules = self.db.schedules();
        let boost_part = schedules
            .find_boost_part(org, id)
            .await?
            .ok_or(NotSent::Taken)?;
        let advocate_senders = self
            .find_advocate_senders(org, &boost_part.advocate_id, now)
            .await?
            .ok_or(NotSent::NotSetUp)?;
        let sending_as = SendingAs {
            owner: QueueOwner::Advocate(&boost_part.advocate_id),
            account: &advocate_senders.platform,
        };
        let pace = self.db.paces().get(org, sending_as.account).await?;
        // Paused: not sent, and the advocate's queue re-timed from the pause's end.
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
            attempts: boost_part.attempts,
            pace: &pace,
            now,
        };
        // Where the post stands: out, it goes on it; else it waits, fails or is cancelled.
        let posted_id = match self.find_post_standing(org, &boost_part, now).await {
            Ok(PostStanding::Out { posted_id }) => posted_id,
            Ok(PostStanding::NotOutYet { recheck_at }) => {
                let requeue = Requeue {
                    id,
                    due_at: recheck_at,
                    now,
                };
                schedules.requeue(org, &requeue).await?;
                return Err(NotSent::PostNotOut { recheck_at });
            }
            Ok(PostStanding::NeverWentOut) => {
                let never_went_out = Refused::Failed(NEVER_WENT_OUT.to_string());
                return Err(self
                    .settle_refusal(org, &claimed_part, never_went_out)
                    .await?);
            }
            Ok(PostStanding::Gone) => {
                schedules.cancel_claimed(org, id, now).await?;
                return Err(NotSent::PostGone);
            }
            Err(refused) => return Err(self.settle_refusal(org, &claimed_part, refused).await?),
        };
        let target = Target {
            posted_id,
            parent_comment: None,
        };
        let part_to_make = PartToMake {
            senders: &advocate_senders,
            content: &boost_part.content,
            target: &target,
        };
        match self
            .make_through_first_accepted_key(org, &part_to_make, now)
            .await?
        {
            Ok(urn) => {
                let sent_on_post = SentOnPost {
                    boost_part: &boost_part,
                    account: claimed_part.sending_as.account,
                    urn: urn.as_deref(),
                    pace: &pace,
                    now: crate::now(),
                };
                self.record_on_post(org, &sent_on_post).await?;
                Ok(())
            }
            Err(refused) => Err(self.settle_refusal(org, &claimed_part, refused).await?),
        }
    }

    /// For each of `org`'s advocates with a boost part due by `now`, whose account a key reaches
    /// and whose pace allows it now, sends the part due earliest, one after another. True when
    /// anything changed.
    pub(super) async fn publish_due_boost_parts(
        &self,
        org: &str,
        now: i64,
    ) -> worker::Result<bool> {
        let schedules = self.db.schedules();
        let mut changed = false;
        for advocate in schedules.due_advocates(org, now).await? {
            let Some(account) = self.find_advocate_account(org, &advocate).await? else {
                continue;
            };
            let sending_as = SendingAs {
                owner: QueueOwner::Advocate(&advocate),
                account: &account,
            };
            if self.allowed_for(org, &sending_as, now).await? > now {
                continue;
            }
            let Some(next_part) = schedules.next_due_boost_part(org, &advocate, now).await? else {
                continue;
            };
            changed |= settled_changed(self.send_boost_part(org, &next_part.id, now).await)?;
        }
        Ok(changed)
    }

    /// For each of `org`'s advocates with a boost part overdue at `now` whose account a key
    /// reaches, when their account's pace next lets them: every advocate's read at once. None for
    /// one no key reaches, who waits for a key's change.
    pub(super) async fn boost_wakes(
        &self,
        org: &str,
        now: i64,
    ) -> worker::Result<Vec<Option<i64>>> {
        let due_advocates = self.db.schedules().due_advocates(org, now).await?;
        try_join_all(due_advocates.iter().map(|advocate| async move {
            let Some(advocate_senders) = self.find_advocate_senders(org, advocate, now).await?
            else {
                return Ok::<_, worker::Error>(None);
            };
            let sending_as = SendingAs {
                owner: QueueOwner::Advocate(advocate),
                account: &advocate_senders.platform,
            };
            Ok(Some(self.allowed_for(org, &sending_as, now).await?))
        }))
        .await
    }

    /// The account `org`'s advocate `advocate` engages as, by Publora's id ("linkedin-tom");
    /// `None` for an advocate or account no longer the org's.
    async fn find_advocate_account(
        &self,
        org: &str,
        advocate: &str,
    ) -> worker::Result<Option<String>> {
        let Some(found_advocate) = self.db.advocates().find(org, advocate).await? else {
            return Ok(None);
        };
        let account = self
            .db
            .socials()
            .find(org, &found_advocate.account_id)
            .await?;
        Ok(account.map(|account| account.platform_id))
    }

    /// How `org`'s advocate `advocate`'s parts go out at `now`: as their account, through each
    /// working key reaching it (or the pretend Publora); `None` while no key reaches it.
    async fn find_advocate_senders(
        &self,
        org: &str,
        advocate: &str,
        now: i64,
    ) -> worker::Result<Option<Senders>> {
        let Some(account) = self.find_advocate_account(org, advocate).await? else {
            return Ok(None);
        };
        self.find_account_senders(org, &account, now).await
    }

    /// Where `boost_part`'s post stands at `now`, read from `org`'s publication in Publora (the
    /// pretend one when the org mocks it, its due posts sent first, as Publora's scheduler would);
    /// or why it can't be read: Publora refused or failed in passing, or the org has no
    /// publishing key.
    async fn find_post_standing(
        &self,
        org: &str,
        boost_part: &BoostPart,
        now: i64,
    ) -> Result<PostStanding, Refused> {
        let publication = self
            .find_publication(org, &boost_part.publication_id, now)
            .await?;
        Ok(post_standing(
            publication.as_ref(),
            &boost_part.channel,
            now,
        ))
    }

    /// `org`'s publication `publication_id` as Publora has it at `now`; `None` once deleted, or in
    /// a status we can't read.
    async fn find_publication(
        &self,
        org: &str,
        publication_id: &str,
        now: i64,
    ) -> Result<Option<Publication>, Refused> {
        let broken = |error: worker::Error| Refused::Passing(error.to_string());
        let org_settings = self.db.settings().org(org).await.map_err(broken)?;
        let post_group = if org_settings.mock_publora {
            let pretend_publications = self.db.mock_publications();
            pretend_publications
                .publish_due(org, now)
                .await
                .map_err(broken)?;
            pretend_publications
                .get(org, publication_id)
                .await
                .map_err(broken)?
        } else {
            let publishing_key = self
                .key(org)
                .await
                .map_err(broken)?
                .ok_or_else(|| Refused::Failed(NO_PUBLISHING_KEY.to_string()))?;
            Publora::new(self.publora_url, publishing_key)
                .get_post(publication_id)
                .await?
        };
        Ok(post_group.and_then(|post_group| post_group.publication(Ours::default())))
    }

    /// Records that Publora made `sent_on_post`: the advocate's engagement on the post (none new
    /// when their reaction stands there or they reposted it already, the schedule `cancelled`
    /// then), the schedule `done` as it, and a clean send counted in its account's pace, in one
    /// batch.
    async fn record_on_post(&self, org: &str, sent_on_post: &SentOnPost<'_>) -> worker::Result<()> {
        let boost_part = sent_on_post.boost_part;
        let now = sent_on_post.now;
        let id = random::id().map_err(|error| worker::Error::RustError(error.to_string()))?;
        let made_on_post = MadeOnPost {
            id: &id,
            advocate: &boost_part.advocate_id,
            publication: &boost_part.publication_id,
            channel: &boost_part.channel,
            content: &boost_part.content,
            linkedin_urn: sent_on_post.urn,
            made_at: now,
        };
        self.db
            .batch(vec![
                self.db.engagements().record_on_post(org, &made_on_post)?,
                self.db.schedules().finish(org, &boost_part.id, &id, now)?,
                self.db
                    .paces()
                    .save(org, sent_on_post.account, &sent_on_post.pace.sent(), now)?,
            ])
            .await
    }
}
