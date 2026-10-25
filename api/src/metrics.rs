//! Metrics (routes.rs; docs/content.md, §4.6): how the org's publications did on each channel,
//! and its channels' totals, read from its Publora each time they are asked for and never stored
//! (or, for an org developing with it, made up by the pretend Publora: src/mock.rs). Core's
//! `metrics` reads Publora's answers into one shape and links each post. Any member reads them;
//! every route enters the org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! ```text
//! GET /v1/orgs/<org>/publications/<id>/metrics   a post per channel, how each did
//! GET /v1/orgs/<org>/channels/<channel>/stats    its followers, and on LinkedIn its totals
//! ```
//!
//! What Publora can't give for one post (the post deleted, the platform not answering, a plan
//! without analytics) leaves that post `unmeasured`, saying why, beside the others; only its
//! refusing the org's key itself refuses the whole answer (502).

use worker::{Request, Response};
use xsocial_core::channels::Platform;
use xsocial_core::metrics::{
    self, ChannelStats, Metrics, PLATFORM_BATCH, PlatformFigures, PlatformStatistics, PostMetrics,
    PublicationMetrics, Unmeasured,
};
use xsocial_core::publications::{ChannelPost, Ours, Status};

use crate::Call;
use crate::http::{self, Refusal};
use crate::mock;
use crate::orgs;
use crate::posts::{Posts, posts_of, refused};
use crate::publora::{self, Publora};

/// `GET /v1/orgs/<org>/publications/<id>/metrics`: how the publication did on each of its
/// channels, in their order, each with its link once out. A 404 when Publora has none of that id.
///
/// ```json
/// { "id": "507f…", "posts": [
///   { "channel": "linkedin-Tz9W5i6ZYG", "platform": "linkedin",
///     "link": "https://www.linkedin.com/feed/update/urn:li:share:7123/",
///     "metrics": { "impressions": 15420, … }, "unmeasured": null },
///   { "channel": "twitter-123", "platform": "twitter",
///     "link": "https://x.com/i/web/status/1790…", "metrics": null, "unmeasured": "unreported" } ] }
/// ```
pub async fn publication(
    org: &str,
    id: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let posts = posts_of(call, org).await?;
    let group = posts.get(id).await?.ok_or_else(Refusal::not_found)?;
    // Only its posts are read: what D1 knows of it (its idea, tags) has no part here.
    let publication = group
        .publication(Ours::default())
        .ok_or_else(|| Refusal::new(502, "Publora answered a status Xsocial doesn't know yet."))?;
    let measured = measured(&posts, &publication.posts).await?;
    Ok(http::json(
        200,
        &PublicationMetrics {
            id: publication.id,
            posts: measured,
        },
    )?)
}

/// How each of a publication's `channel_posts` did, from where the org's posts live: its Publora,
/// or the pretend one's made-up figures. What the metrics route answers, and Insights reads
/// (src/insights.rs).
pub(crate) async fn measured(
    posts: &Posts<'_>,
    channel_posts: &[ChannelPost],
) -> Result<Vec<PostMetrics>, Refusal> {
    match posts {
        Posts::Publora(publora) => measure(publora, channel_posts).await,
        Posts::Pretend { .. } => Ok(channel_posts.iter().filter_map(pretend).collect()),
    }
}

/// `GET /v1/orgs/<org>/channels/<channel>/stats`: the channel's followers, and on LinkedIn how
/// all its posts did together over its life. A 404 for a channel the org's Publora hasn't, or on
/// a platform we don't publish to.
///
/// ```json
/// { "channel": "linkedin-Tz9W5i6ZYG", "platform": "linkedin", "followers": 1234,
///   "totals": { "impressions": 45230, … }, "unmeasured": null }
/// ```
pub async fn channel(
    org: &str,
    channel: &str,
    request: &mut Request,
    call: &Call<'_>,
) -> Result<Response, Refusal> {
    orgs::enter(request, call, org).await?;
    let platform = Platform::of(channel).ok_or_else(Refusal::not_found)?;
    let posts = posts_of(call, org).await?;
    let stats = match &posts {
        Posts::Publora(publora) => totals(publora, channel, platform).await?,
        Posts::Pretend { .. } => pretend_totals(channel, platform)?,
    };
    Ok(http::json(200, &stats)?)
}

/// What a channel's post is, to measure: its platform, and its id there once out (`None` before,
/// or where it failed); `None` for a post on a platform we don't publish to.
fn standing(post: &ChannelPost) -> Option<(Platform, Option<&str>)> {
    let platform = Platform::of(&post.platform_id)?;
    let posted = post
        .posted_id
        .as_deref()
        .filter(|_| post.status == Status::Published);
    Some((platform, posted))
}

/// How each of `posts` did, from Publora: Mastodon's and Bluesky's together in one call (a
/// publication has at most 20 channels, under its 50), then each LinkedIn post in its own.
async fn measure(publora: &Publora, posts: &[ChannelPost]) -> Result<Vec<PostMetrics>, Refusal> {
    let batched: Vec<(Platform, &str, &str)> = posts
        .iter()
        .filter_map(|post| {
            let (platform, posted) = standing(post)?;
            let batches = matches!(platform, Platform::Mastodon | Platform::Bluesky);
            batches.then_some((platform, post.platform_id.as_str(), posted?))
        })
        .take(PLATFORM_BATCH)
        .collect();
    let others = if batched.is_empty() {
        None
    } else {
        Some(match publora.post_statistics(&batched).await {
            Ok(stats) => Ok(stats),
            Err(error) => Err(why_not(error)?),
        })
    };

    let mut measured = Vec::with_capacity(posts.len());
    for post in posts {
        let Some((platform, posted)) = standing(post) else {
            continue;
        };
        let channel = post.platform_id.as_str();
        let Some(posted) = posted else {
            measured.push(PostMetrics::unmeasured(
                channel,
                platform,
                None,
                Unmeasured::NotOut,
            ));
            continue;
        };
        let link = metrics::link(platform, posted);
        let outcome = match platform {
            Platform::Linkedin => match publora.linkedin_post_statistics(channel, posted).await {
                Ok(stats) => Ok(Some(stats.metrics.metrics())),
                Err(error) => Err(why_not(error)?),
            },
            Platform::Mastodon | Platform::Bluesky => batched_figures(others.as_ref(), posted),
            _ => Err(Unmeasured::Unreported),
        };
        measured.push(post_metrics(channel, platform, link, outcome));
    }
    Ok(measured)
}

/// The post `posted`'s figures in the batch's answer: none when it had no data right now (or
/// the batch wasn't asked); why not, when the batch was refused.
fn batched_figures(
    others: Option<&Result<PlatformStatistics, Unmeasured>>,
    posted: &str,
) -> Result<Option<Metrics>, Unmeasured> {
    match others {
        Some(Ok(stats)) => Ok(stats
            .stats
            .get(posted)
            .and_then(Option::as_ref)
            .map(PlatformFigures::metrics)),
        Some(Err(why)) => Err(*why),
        None => Ok(None),
    }
}

/// A post's metrics from what was found: its figures; none, which is unavailable for now; or
/// why there are none.
fn post_metrics(
    channel: &str,
    platform: Platform,
    link: Option<String>,
    outcome: Result<Option<Metrics>, Unmeasured>,
) -> PostMetrics {
    match outcome {
        Ok(Some(figures)) => PostMetrics::measured(channel, platform, link, figures),
        Ok(None) => PostMetrics::unmeasured(channel, platform, link, Unmeasured::Unavailable),
        Err(why) => PostMetrics::unmeasured(channel, platform, link, why),
    }
}

/// What Publora's refusing a statistics call means for what it was about:
///
/// | Publora answered               | means                          |
/// | ------------------------------ | ------------------------------ |
/// | 401, the org's key             | the whole answer refused, 502  |
/// | 403 `ANALYTICS_PLAN_REQUIRED`  | `plan`                         |
/// | anything else                  | `unavailable`, for now         |
fn why_not(error: publora::Error) -> Result<Unmeasured, Refusal> {
    if error.is_key_refused() {
        return Err(refused(error));
    }
    if error.is_plan_without_analytics() {
        return Ok(Unmeasured::Plan);
    }
    Ok(Unmeasured::Unavailable)
}

/// The channel `channel`'s totals, from Publora: on LinkedIn its posts' together and its
/// followers (two calls); on Mastodon and Bluesky its followers; elsewhere, none reported.
async fn totals(
    publora: &Publora,
    channel: &str,
    platform: Platform,
) -> Result<ChannelStats, Refusal> {
    let mut stats = ChannelStats {
        channel: channel.to_string(),
        platform,
        followers: None,
        totals: None,
        unmeasured: None,
    };
    match platform {
        Platform::Linkedin => {
            match publora.linkedin_account_statistics(channel).await {
                Ok(answer) => stats.totals = Some(answer.metrics.metrics()),
                Err(error) => return unmeasured_channel(stats, error),
            }
            match publora.linkedin_followers(channel).await {
                Ok(answer) => stats.followers = metrics::count(answer.followers_count),
                Err(error) => return unmeasured_channel(stats, error),
            }
        }
        Platform::Mastodon | Platform::Bluesky => {
            match publora.profile_statistics(platform, channel).await {
                Ok(answer) => {
                    stats.followers = answer
                        .profile
                        .and_then(|profile| metrics::count(profile.followers));
                }
                Err(error) => return unmeasured_channel(stats, error),
            }
        }
        _ => stats.unmeasured = Some(Unmeasured::Unreported),
    }
    Ok(stats)
}

/// `stats` with nothing measured, as Publora's refusing says: a 404 for a channel it hasn't (its
/// "LinkedIn connection not found"), else as [`why_not`] reads it.
fn unmeasured_channel(stats: ChannelStats, error: publora::Error) -> Result<ChannelStats, Refusal> {
    if error.is_missing() {
        return Err(Refusal::not_found());
    }
    Ok(ChannelStats {
        followers: None,
        totals: None,
        unmeasured: Some(why_not(error)?),
        ..stats
    })
}

/// A post's metrics on the pretend Publora (mock.rs): made up from its id, the same each time;
/// none reported on X, as on Publora.
fn pretend(post: &ChannelPost) -> Option<PostMetrics> {
    let (platform, posted) = standing(post)?;
    let channel = post.platform_id.as_str();
    let Some(posted) = posted else {
        return Some(PostMetrics::unmeasured(
            channel,
            platform,
            None,
            Unmeasured::NotOut,
        ));
    };
    let link = metrics::link(platform, posted);
    let outcome = mock::metrics(platform, posted)
        .map(Some)
        .ok_or(Unmeasured::Unreported);
    Some(post_metrics(channel, platform, link, outcome))
}

/// A pretend channel's totals: its followers, and on LinkedIn, figures made up from its id as a
/// post's are; a 404 for a channel the pretend Publora hasn't.
fn pretend_totals(channel: &str, platform: Platform) -> Result<ChannelStats, Refusal> {
    let followers = mock::followers(channel).ok_or_else(Refusal::not_found)?;
    let totals = (platform == Platform::Linkedin)
        .then(|| mock::metrics(platform, channel))
        .flatten();
    let unmeasured = (!metrics::measured(platform)).then_some(Unmeasured::Unreported);
    Ok(ChannelStats {
        channel: channel.to_string(),
        platform,
        followers: unmeasured.is_none().then_some(followers),
        totals,
        unmeasured,
    })
}
