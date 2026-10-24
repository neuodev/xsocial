import { Avatar, Notice, Skeleton } from "@xsocial/ui";

import { api, type Channel, type Platform } from "@/api";
import { connectionName } from "@/components/common/connection";
import { Unavailable } from "@/components/common/unavailable";
import { type Loaded, useCommand } from "@/hooks/command";

// Content's Channels section: the accounts connected to the org's Publora, which its posts go
// out on, read from Publora each time it opens (docs/content.md, §4.4). Connecting one is done
// on app.publora.com. Claude reads the same (list_channels). Without the org's Publora key,
// the toast says so and the list is unavailable.
//
//   (J)  Jane Doe                     LinkedIn · @jane
//   (J)  jane                         X · @jane
//        Reconnect it on app.publora.com to post on it.
export function Channels() {
	const [channels] = useCommand(api.channels);
	return <ChannelList channels={channels} />;
}

const PLATFORM_NAMES: Record<Platform, string> = {
	linkedin: "LinkedIn",
	twitter: "X",
	threads: "Threads",
	bluesky: "Bluesky",
	mastodon: "Mastodon",
	instagram: "Instagram",
	facebook: "Facebook",
	tiktok: "TikTok",
	youtube: "YouTube",
	pinterest: "Pinterest",
	telegram: "Telegram",
};

function ChannelList({ channels }: { channels: Loaded<Channel[]> }) {
	if (channels.state === "loading") return <Loading />;
	if (channels.state === "failed") return <Unavailable what="the channels" />;
	if (channels.data.length === 0) return <Empty />;
	return (
		<ul className="divide-y divide-hairline rounded-md border border-hairline bg-canvas-elevated">
			{channels.data.map((channel) => (
				<ChannelItem key={channel.platformId} channel={channel} />
			))}
		</ul>
	);
}

// One channel: its picture, its name, its platform and handle, and whether to reconnect it.
function ChannelItem({ channel }: { channel: Channel }) {
	const name = connectionName(channel);
	return (
		<li className="flex items-center gap-3 px-4 py-3">
			<Avatar label={name} url={channel.profileImageUrl} size="md" />
			<div className="min-w-0 flex-1">
				<p className="truncate text-label-sm text-ink">
					<bdi>{name}</bdi>
				</p>
				<Reconnect channel={channel} />
			</div>
			<p className="shrink-0 text-body-sm text-mute">
				{PLATFORM_NAMES[channel.platform]}
				<Handle username={channel.username} />
			</p>
		</li>
	);
}

// " · @jane" after the platform's name; nothing for an account Publora gives no username.
function Handle({ username }: { username: string | null }) {
	if (username === null) return null;
	return <bdi> · @{username}</bdi>;
}

function Reconnect({ channel }: { channel: Channel }) {
	if (channel.connectionStatus !== "reconnect_required") return null;
	return (
		<p className="text-body-sm text-warning-deep">Reconnect it on app.publora.com to post on it.</p>
	);
}

// No channel yet: where they come from.
function Empty() {
	return (
		<Notice tone="info" title="No channels yet">
			Connect your LinkedIn, X and other accounts on app.publora.com, in the org's Publora account.
			They show here, ready for your posts.
		</Notice>
	);
}

// Two channels' shape while Publora answers: a picture, a name, a platform.
function Loading() {
	return (
		<div className="flex flex-col divide-y divide-hairline rounded-md border border-hairline bg-canvas-elevated">
			<span className="sr-only">Loading the channels</span>
			<ChannelSkeleton />
			<ChannelSkeleton />
		</div>
	);
}

function ChannelSkeleton() {
	return (
		<div className="flex items-center gap-3 px-4 py-3">
			<Skeleton className="size-9 rounded-full" />
			<Skeleton className="h-4 w-40" />
			<Skeleton className="ms-auto h-4 w-24" />
		</div>
	);
}
