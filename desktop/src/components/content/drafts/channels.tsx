import { Avatar, LinkedinIcon, Skeleton } from "@xsocial/ui";
import { TriangleAlert } from "lucide-react";

import { api, attempt, type Channel } from "@/api";
import { connectionName } from "@/components/common/connection";
import { PLATFORM_NAMES } from "@/components/content/channels";
import { toggled } from "@/components/content/drafts/draft";
import type { Loaded } from "@/hooks/command";

// Where the org's channels are connected: its Publora account.
const PUBLORA = "https://app.publora.com";

// Where a draft goes, at the top of the composer, as Buffer picks its channels: each of the
// org's channels a chip, its picture, name and platform, pressed to pick it or leave it out.
// One picked stands out (ink, its picture in colour); the others stay quiet, greyed, until
// hovered. One Publora lost the connection to says so; it can be picked, but posts only once
// it is reconnected on Publora.
//
//   [(JM) Jane Mock  LinkedIn]  [(JM) Jane Mock  X]  [(AM) Acme  LinkedIn ⚠]
//    ↑ picked: ink               ↑ left out: grey
export function ChannelPicker({
	channels,
	picked,
	onPick,
}: {
	channels: Loaded<Channel[]>;
	// The channels picked, by `platformId`.
	picked: string[];
	onPick: (picked: string[]) => void;
}) {
	if (channels.state === "loading") return <Loading />;
	if (channels.state === "failed") {
		return <p className="text-body-sm text-mute">The channels couldn't be read from Publora.</p>;
	}
	if (channels.data.length === 0) return <NoChannels />;
	return (
		<fieldset className="flex flex-wrap gap-1.5">
			<legend className="sr-only">Where it goes</legend>
			{channels.data.map((channel) => (
				<ChannelChip
					key={channel.platformId}
					channel={channel}
					picked={picked.includes(channel.platformId)}
					onPress={() => onPick(toggled(picked, channel.platformId))}
				/>
			))}
		</fieldset>
	);
}

// A chip picked stands out in ink; one left out stays grey until hovered.
function chip(picked: boolean): string {
	const base =
		"flex h-8 cursor-pointer items-center gap-2 rounded-full border ps-1 pe-3 text-body-sm transition-colors focus-visible:outline-2 focus-visible:outline-primary";
	if (picked) return `${base} border-ink bg-hairline-soft text-ink`;
	return `${base} border-hairline text-mute hover:bg-hairline-soft hover:text-ink`;
}

// Its picture, greyed and faint while it is left out.
function picture(picked: boolean): string {
	if (picked) return "flex transition";
	return "flex opacity-50 grayscale transition";
}

// One channel, as a chip to press: its picture, its name, its platform in grey.
//
//   [(JM) Jane Mock  LinkedIn]
function ChannelChip({
	channel,
	picked,
	onPress,
}: {
	channel: Channel;
	picked: boolean;
	onPress: () => void;
}) {
	const name = connectionName(channel);
	return (
		<button type="button" aria-pressed={picked} onClick={onPress} className={chip(picked)}>
			<span className={picture(picked)}>
				<Avatar label={name} url={channel.profileImageUrl} size="sm" />
			</span>
			<bdi className="max-w-40 truncate">{name}</bdi>
			<span className="flex items-center gap-1 text-faint">
				<PlatformMark channel={channel} />
				{PLATFORM_NAMES[channel.platform]}
			</span>
			<Lost channel={channel} />
		</button>
	);
}

// LinkedIn's mark before its name; the other platforms go by their name alone.
function PlatformMark({ channel }: { channel: Channel }) {
	if (channel.platform !== "linkedin") return null;
	return <LinkedinIcon className="size-3 shrink-0" />;
}

// A channel Publora lost the connection to: a warning, named for screen readers.
function Lost({ channel }: { channel: Channel }) {
	if (channel.connectionStatus !== "reconnect_required") return null;
	return (
		<TriangleAlert
			role="img"
			aria-label="Reconnect it on Publora to post"
			className="size-3.5 shrink-0 text-warning-deep"
		/>
	);
}

// No channel connected yet: where they come from.
function NoChannels() {
	return (
		<p className="text-body-sm text-mute">
			No channels yet.{" "}
			<button
				type="button"
				onClick={() => attempt(() => api.openLink(PUBLORA))}
				className="cursor-pointer text-link hover:underline"
			>
				Connect your accounts on Publora
			</button>
			, and they show here.
		</p>
	);
}

// The chips' shape while Publora answers.
function Loading() {
	return (
		<div className="flex gap-1.5">
			<span className="sr-only">Loading the channels</span>
			<Skeleton className="h-8 w-40 rounded-full" />
			<Skeleton className="h-8 w-32 rounded-full" />
		</div>
	);
}
