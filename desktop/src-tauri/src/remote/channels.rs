//! The org's channels on the API (api/src/channels.rs): the accounts connected to its Publora on
//! every platform we publish to, read from Publora each time (docs/content.md, §4.4). The
//! answer's `Channel` is packages/core's, as the API writes it.

use serde::Deserialize;
use xsocial_core::channels::Channel;
use xsocial_core::metrics::ChannelStats;

use crate::cloud::segment;
use crate::remote::Remote;
use crate::state::Error;

#[derive(Deserialize)]
struct Channels {
    channels: Vec<Channel>,
}

impl Remote {
    /// The org's channels, in the order Publora lists them. Refused (409) until an admin saves
    /// the org's Publora key, and (502) when Publora refuses it.
    pub async fn channels(&self) -> Result<Vec<Channel>, Error> {
        let list: Channels = self.get("/channels").await?;
        Ok(list.channels)
    }

    /// The channel `channel`'s followers, and on LinkedIn how all its posts did together, read
    /// from Publora now (api/src/metrics.rs); `None` for a channel the org's Publora hasn't.
    pub async fn channel_stats(&self, channel: &str) -> Result<Option<ChannelStats>, Error> {
        self.maybe(&format!("/channels/{}/stats", segment(channel)))
            .await
    }
}

#[cfg(test)]
mod tests {
    use crate::cloud::Role;
    use crate::remote::tests::Test;
    use xsocial_core::channels::Platform;

    // A member reads the org's channels once its admin saved the Publora key: those of the
    // shared Publora stand-in (packages/testing/src/publora.rs) on platforms we publish to.
    #[tokio::test]
    async fn reads_the_channels_once_the_org_has_a_publora_key() {
        let test = Test::new();
        let jane = test.admin("jane").await;
        let omar = test.member(&jane, "omar", Role::Member).await;
        let as_omar = omar.remote().unwrap();

        assert!(as_omar.channels().await.is_err(), "no key yet");

        jane.remote()
            .unwrap()
            .set_secret("publora-key", "key-desktop-channels")
            .await
            .unwrap();
        let read: Vec<(Platform, String)> = as_omar
            .channels()
            .await
            .unwrap()
            .into_iter()
            .map(|channel| (channel.platform, channel.connection.platform_id))
            .collect();
        assert_eq!(
            read,
            [
                (Platform::Linkedin, "linkedin-jane".to_string()),
                (Platform::Twitter, "twitter-jane".to_string()),
            ]
        );
    }
}
