//! The actions reading how the org's content did (docs/content.md, §4.6, §4.7): a publication's
//! metrics on each of its channels, a channel's followers and totals, and a period's insights,
//! read from Publora
//! through the API each time they are asked for (api/src/metrics.rs), never kept. Each lives once,
//! here, on `AppState`; the window's commands (commands/metrics.rs) and the MCP tools (among the
//! publications', mcp/publications.rs) are thin wrappers over them.

use xsocial_core::insights::answer::Insights;
use xsocial_core::metrics::{ChannelStats, PublicationMetrics};
use xsocial_core::publications::Span;

use super::{AppState, Error};

impl AppState {
    /// How the publication `id` did on each of its channels, in their order, each post linked
    /// once out. A post with none says why (`unmeasured`): not out yet, a platform Publora
    /// reports nothing for (X), none just now, or a Publora plan without analytics. Refused for
    /// a publication Publora has none of.
    pub async fn publication_metrics(&self, id: &str) -> Result<PublicationMetrics, Error> {
        self.account
            .remote()?
            .publication_metrics(id)
            .await?
            .ok_or_else(|| {
                Error("there is no such publication: list_publications gives the org's".to_string())
            })
    }

    /// What the org's posts that went out within `span` say (core's `insights`): impressions,
    /// interactions and their rate by week, each channel's best weekday and hour, the median rate
    /// by format, tag, length and source, and the best publications, in the user's time zone.
    /// Refused for a span over 92 days.
    pub async fn content_insights(&self, span: Span) -> Result<Insights, Error> {
        self.account.remote()?.insights(span).await
    }

    /// The channel `channel`'s followers ("linkedin-Tz9W5i6ZYG"), and on LinkedIn how all its
    /// posts did together over its life; on a platform Publora reports nothing for, neither, and
    /// `unmeasured` says why. Refused for a channel the org's Publora hasn't.
    pub async fn channel_stats(&self, channel: &str) -> Result<ChannelStats, Error> {
        self.account
            .remote()?
            .channel_stats(channel)
            .await?
            .ok_or_else(|| {
                Error("there is no such channel: list_channels gives the org's".to_string())
            })
    }
}

#[cfg(test)]
mod tests {
    use xsocial_core::channels::Platform;
    use xsocial_core::metrics::Unmeasured;
    use xsocial_core::publications::{NewPublication, Span};

    use crate::db::now;
    use crate::state::tests::cloud_app;

    // On the pretend Publora (the dev build's), a post published on LinkedIn and X: LinkedIn's
    // made-up figures, none on X, which Publora doesn't measure; a LinkedIn channel's followers
    // and totals; none of a publication or channel it hasn't.
    #[tokio::test]
    async fn reads_a_publications_metrics_and_a_channels_totals() {
        let (app, _) = cloud_app().await;
        app.set_mock_publora(true).await.unwrap();
        let draft = app
            .draft_publication(&NewPublication {
                content: "Hiring is a team sport.".to_string(),
                channels: vec![
                    "linkedin-mock-jane".to_string(),
                    "twitter-mock-jane".to_string(),
                ],
                first_comment: None,
                idea_id: None,
                ref_ids: Vec::new(),
                tag_ids: Vec::new(),
                asset_ids: Vec::new(),
            })
            .await
            .unwrap();
        app.publish_now(&draft.id).await.unwrap();

        let read = app.publication_metrics(&draft.id).await.unwrap();
        let platforms: Vec<(Platform, bool, Option<Unmeasured>)> = read
            .posts
            .iter()
            .map(|post| (post.platform, post.metrics.is_some(), post.unmeasured))
            .collect();
        assert_eq!(
            platforms,
            [
                (Platform::Linkedin, true, None),
                (Platform::Twitter, false, Some(Unmeasured::Unreported)),
            ]
        );
        assert!(app.publication_metrics("missing").await.is_err());

        let stats = app.channel_stats("linkedin-mock-jane").await.unwrap();
        assert!(stats.followers.is_some_and(|count| count >= 100));
        assert!(stats.totals.is_some());
        assert!(app.channel_stats("linkedin-elsewhere").await.is_err());

        // The last day's insights hold it, its LinkedIn post measured (X's isn't); a span over
        // 92 days is refused.
        let day = 24 * 60 * 60 * 1000;
        let span = Span {
            after: now() - day,
            before: now() + 60_000,
        };
        let insights = app.content_insights(span).await.unwrap();
        assert_eq!((insights.publications, insights.posts), (1, 1));
        let long = Span {
            after: now() - 100 * day,
            before: now(),
        };
        assert!(app.content_insights(long).await.is_err());
    }
}
