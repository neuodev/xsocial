//! Insights (routes.rs; docs/content.md, §4.7): what the org's posts that went out in a period
//! say, read from its Publora (or the pretend one) each time they are asked for, never stored,
//! and computed by core's pure `insights`, in the asking member's time zone. Any member reads
//! them; the route enters the org first (orgs.rs, `enter`): a 404 for anyone outside it.
//!
//! ```text
//! GET /v1/orgs/<org>/insights?after=1790000000000&before=1792600000000
//! ```
//!
//! A period's publications are listed (published, and out on some channels only), each read
//! whole and measured as the metrics route measures one (metrics.rs), all at once: a period of
//! 30 publications on LinkedIn asks Publora about 60 times. At most 100 publications are read,
//! the latest out first.

use std::collections::BTreeMap;

use futures_util::future::{join_all, try_join};
use worker::{Request, Response};
use xsocial_core::insights::answer::insights;
use xsocial_core::insights::measured::{Format, Measured};
use xsocial_core::publications::{Ours, iso_of};

use crate::Call;
use crate::http::{self, Refusal};
use crate::ids::build_membership;
use crate::metrics;
use crate::orgs;
use crate::posts::{Posts, posts_of};
use crate::publora::Span;

/// The longest period read: a quarter and a day, 92 days.
const LONGEST_MS: i64 = 92 * 24 * 60 * 60 * 1000;

/// The most publications a period reads, and how many Publora lists a page.
const MOST: usize = 100;

/// Publora's words for a publication that went out, on every channel or on some.
const OUT: [&str; 2] = ["published", "partially_published"];

/// `GET /v1/orgs/<org>/insights?after=&before=`: answers the insights (core's `Insights`) of
/// the publications that went out between `after` and `before`.
///
/// Both are moments in milliseconds, and both ends are included. A period missing either end,
/// running backwards, or longer than 92 days is refused with a 400.
pub async fn get(org: &str, request: &mut Request, call: &Call<'_>) -> Result<Response, Refusal> {
    let entered = orgs::enter(request, call, org).await?;
    let (after, before) = period_of(request)?;
    // Where the org's posts live, and the member's settings (their time zone, which the
    // insights' days are counted in), read at the same time.
    let membership = build_membership(org, &entered.user)?;
    let (posts, member_settings) = try_join(posts_of(call, org), async {
        Ok::<_, Refusal>(call.db.settings().read_member(&membership).await?)
    })
    .await?;
    let published_ids = out_within(&posts, (after, before)).await?;

    // What the database knows of those publications (their tags and refs), in one query. Then
    // each is read in full from where it lives and measured, all at the same time.
    let ours_by_id: BTreeMap<String, Ours> = call
        .db
        .publications()
        .ours(org, &published_ids)
        .await?
        .into_iter()
        .collect();
    let measured_answers = join_all(published_ids.iter().map(|id| {
        let known = ours_by_id.get(id).cloned().unwrap_or_default();
        measured_of(&posts, id, known)
    }))
    .await;
    let measured: Vec<Measured> = measured_answers
        .into_iter()
        .collect::<Result<Vec<_>, Refusal>>()?
        .into_iter()
        .flatten()
        .collect();

    let zone = member_settings.parse_zone();
    Ok(http::json(
        200,
        &insights(&measured, (after, before), &zone, call.now),
    )?)
}

/// The period asked for: `after` and `before`, in milliseconds, both given, forward, 92 days at
/// most.
fn period_of(request: &Request) -> Result<(i64, i64), Refusal> {
    let moment = |name: &str| -> Result<i64, Refusal> {
        http::query(request, name)?
            .ok_or_else(|| Refusal::bad_request("Give the period: `after` and `before`."))?
            .parse::<i64>()
            .map_err(|_| Refusal::bad_request(format!("`{name}` isn't a moment.")))
    };
    let (after, before) = (moment("after")?, moment("before")?);
    if before <= after {
        return Err(Refusal::bad_request("`before` must come after `after`."));
    }
    if before - after > LONGEST_MS {
        return Err(Refusal::bad_request("A period covers 92 days at most."));
    }
    Ok((after, before))
}

/// The ids of the publications that went out within the period, on every channel or on some,
/// the latest out first, 100 at most: Publora's pages of each, read until they end.
async fn out_within(
    posts: &Posts<'_>,
    (after, before): (i64, i64),
) -> Result<Vec<String>, Refusal> {
    let written =
        |at: i64| iso_of(at).ok_or_else(|| Refusal::bad_request(format!("{at} isn't a moment.")));
    let span = Span {
        from: written(after)?,
        to: written(before)?,
    };
    let limit = u32::try_from(MOST).unwrap_or(u32::MAX);
    let mut ids = Vec::new();
    for status in OUT {
        let mut page = 1;
        while ids.len() < MOST {
            let listed = posts.list(Some(status), (page, limit), Some(&span)).await?;
            ids.extend(listed.posts.into_iter().map(|post| post.post_group_id));
            if !listed.pagination.has_next_page {
                break;
            }
            page += 1;
        }
    }
    ids.truncate(MOST);
    Ok(ids)
}

/// The publication `id`'s posts that Publora measured, as core's insights read them: one per
/// channel it went out on with figures; none for one Publora no longer has, or with no time.
async fn measured_of(posts: &Posts<'_>, id: &str, ours: Ours) -> Result<Vec<Measured>, Refusal> {
    let Some(group) = posts.get(id).await? else {
        return Ok(Vec::new());
    };
    let Some(publication) = group.publication(ours) else {
        return Ok(Vec::new());
    };
    let Some(at) = publication.scheduled_at else {
        return Ok(Vec::new());
    };
    let figures = metrics::measured(posts, &publication.posts).await?;

    // What every one of its posts shares: what it carried, its tags, where it came from.
    let kinds: Vec<_> = publication
        .media
        .iter()
        .filter_map(|medium| medium.kind)
        .collect();
    let format = Format::of(&kinds);
    let tags: Vec<String> = publication
        .tags
        .iter()
        .map(|tag| tag.name.clone())
        .collect();
    let from_ref = !publication.ref_ids.is_empty();

    Ok(figures
        .into_iter()
        .filter_map(|post| {
            Some(Measured {
                publication_id: publication.id.clone(),
                content: publication.content.clone(),
                channel: post.channel,
                at,
                format,
                tags: tags.clone(),
                from_ref,
                metrics: post.metrics?,
            })
        })
        .collect())
}
