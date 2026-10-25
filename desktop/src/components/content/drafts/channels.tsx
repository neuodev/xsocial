import { Avatar, LinkedinIcon, Skeleton } from "@xsocial/ui";
import { Check, TriangleAlert } from "lucide-react";

import { api, attempt, type Channel } from "@/api";
import { connectionName } from "@/components/common/connection";
import { PLATFORM_NAMES } from "@/components/content/channels";
import { toggled } from "@/components/content/drafts/draft";
import type { Loaded } from "@/hooks/command";

// Where the org's channels are connected: its Publora account.
const PUBLORA = "https://app.publora.com";

// The channels to show posts by: none until they load, or if they failed (their toast says why).
export function loadedChannels(channels: Loaded<Channel[]>): Channel[] {
	if (channels.state !== "ready") return [];
	return channels.data;
}

// Where a draft goes, in the draft's properties, as Linear lists a label picker: each of the
// org's channels one row, its picture, name and platform, pressed to pick it or leave it out, a
// check at its end once picked. One left out stays quiet (its picture greyed) until hovered. One
// Publora lost the connection to says so; it can be picked, but posts only once reconnected.
//
//   (JM) Jane Mock   LinkedIn       ✓
//   (AM) Acme Mock   LinkedIn
//   (JM) Jane Mock   X              ✓
//   (JM) Jane Mock   Bluesky  ⚠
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
		return (
			<p className="px-2 text-body-sm text-mute">The channels couldn't be read from Publora.</p>
		);
	}
	if (channels.data.length === 0) return <NoChannels />;
	return (
		<ul aria-label="Where it goes" className="flex flex-col">
			{channels.data.map((channel) => (
				<ChannelRow
					key={channel.platformId}
					channel={channel}
					picked={picked.includes(channel.platformId)}
					onPress={() => onPick(toggled(picked, channel.platformId))}
				/>
			))}
		</ul>
	);
}

// A row picked reads in ink; one left out in grey, until hovered.
function row(picked: boolean): string {
	const base =
		"flex h-8 w-full cursor-pointer items-center gap-2 rounded-sm px-2 text-start text-body-md transition-colors hover:bg-hairline-soft focus-visible:bg-hairline-soft focus-visible:outline-none";
	if (picked) return `${base} text-ink`;
	return `${base} text-mute hover:text-ink`;
}

// Its picture, greyed and faint while it is left out.
function picture(picked: boolean): string {
	if (picked) return "flex shrink-0 transition";
	return "flex shrink-0 opacity-50 grayscale transition";
}

// One channel: its picture, its name, its platform in grey, and a check once picked.
//
//   (JM) Jane Mock   LinkedIn       ✓
function ChannelRow({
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
		<li>
			<button type="button" aria-pressed={picked} onClick={onPress} className={row(picked)}>
				<span className={picture(picked)}>
					<Avatar label={name} url={channel.profileImageUrl} size="sm" />
				</span>
				<bdi className="min-w-0 truncate">{name}</bdi>
				<span className="flex shrink-0 items-center gap-1 text-body-sm text-faint">
					<PlatformMark channel={channel} />
					{PLATFORM_NAMES[channel.platform]}
				</span>
				<Lost channel={channel} />
				<Picked picked={picked} />
			</button>
		</li>
	);
}

// The check at the row's end, once picked; its room kept otherwise, so names line up.
function Picked({ picked }: { picked: boolean }) {
	if (!picked) return <span aria-hidden="true" className="ms-auto size-4 shrink-0" />;
	return <Check aria-hidden="true" className="ms-auto size-4 shrink-0 text-ink" />;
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
		<p className="px-2 text-body-sm text-mute">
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

// The rows' shape while Publora answers.
function Loading() {
	return (
		<div className="flex flex-col gap-2 px-2">
			<span className="sr-only">Loading the channels</span>
			<Skeleton className="h-6 w-full" />
			<Skeleton className="h-6 w-4/5" />
		</div>
	);
}
