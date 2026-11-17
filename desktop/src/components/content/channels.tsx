import type { OrgId } from "@xsocial/common";
import { Avatar, Button, EmptyState, IconButton, LinkedinIcon, Skeleton } from "@xsocial/ui";
import { ExternalLink, TriangleAlert } from "lucide-react";

import { api, type Channel, type Member, type Metrics, type Platform, toastFailure } from "@/api";
import type { Topic } from "@/changes";
import { connectionName } from "@/components/common/connection";
import { Unavailable } from "@/components/common/unavailable";
import { TileArt } from "@/components/content/art";
import { followersOf, wordsOf } from "@/components/content/drafts/figures";
import { ChannelOwner } from "@/components/content/owner";
import { BarActions } from "@/components/frame";
import { compact, count } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// Where the org's channels are connected, reconnected and removed: its Publora account.
const PUBLORA = "https://app.publora.com";

/**
 * What the org's channels (`api.channels`) change with, wherever they load: "channels", for
 * whose each is; "settings", for the Publora keys reaching them (a key added, synced or removed
 * brings or takes accounts) and their accounts' owners, which writes under `publora/` name.
 */
export const CHANNEL_TOPICS: readonly Topic[] = ["channels", "settings"];

// Each platform's name as its users know it: X for `twitter`.
export const PLATFORM_NAMES: Record<Platform, string> = {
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

// Content's Channels (docs/content.md, §4.4), as a Linear list view across the panel: the
// accounts connected to the org's Publora, which its posts go out on, read from Publora each time
// it opens, grouped by platform under a sticky header. A row names the account and its handle;
// one Publora lost the connection to says so, with the way to reconnect it; any opens its
// profile from the icon shown as it is hovered. Connecting one is done on app.publora.com, which
// the bar opens. Claude reads the same (list_channels). Without the org's Publora key, the toast
// says so and the list is unavailable.
//
//                                                                    (↗ Publora)  ← the bar
//   in LinkedIn  2
//   (JM)  Jane Mock   @jane-mock                                               ↗
//   (AM)  Acme Mock   @acme-mock
//   X  1
//   (JM)  Jane Mock   @janemock
//   Bluesky  1
//   (JM)  Jane Mock   @janemock.bsky.social                     ⚠ Reconnect on Publora
//
// Each row ends with whose the channel is (owner.tsx): the org's, a member's, or nobody's yet,
// picked from the org's members (`org`, the org this device works in; none while it is unknown).
export function Channels({ org }: { org: OrgId | null }) {
	const [channels, reload] = useCommand(api.channels, "", { topics: CHANNEL_TOPICS });
	const [members] = useCommand(() => membersOf(org), org ?? "", { topics: ["members"] });
	const owning: Owning = { members, onChanged: reload };
	return (
		<div className="flex min-h-full flex-col">
			<BarActions>
				<IconButton
					label="Manage on Publora"
					hint="Connect, reconnect or remove accounts on app.publora.com"
					icon={<ExternalLink aria-hidden="true" className="size-4" />}
					onClick={() => toastFailure(api.openLink(PUBLORA))}
				/>
			</BarActions>
			<ChannelList channels={channels} owning={owning} />
		</div>
	);
}

// The org's members to pick a channel's owner from, and what is told once one is picked.
type Owning = { members: Loaded<Member[]>; onChanged: () => Promise<void> };

// The org's members; none while the org is unknown (the server out of reach).
function membersOf(org: OrgId | null): Promise<Member[]> {
	if (org === null) return Promise.resolve([]);
	return api.orgMembers(org);
}

function ChannelList({ channels, owning }: { channels: Loaded<Channel[]>; owning: Owning }) {
	if (channels.state === "loading") return <Loading />;
	if (channels.state === "failed") return <Unavailable what="the channels" />;
	if (channels.data.length === 0) return <Empty />;
	return (
		<>
			{byPlatform(channels.data).map((group) => (
				<PlatformGroup key={group.platform} group={group} owning={owning} />
			))}
		</>
	);
}

// A platform's channels, in the order Publora gave them.
type Group = { platform: Platform; channels: Channel[] };

// The channels grouped by platform, the platforms in the order their first channel came, each
// once: LinkedIn (Jane), X (Jane), LinkedIn (Acme) → LinkedIn (Jane, Acme), X (Jane).
export function byPlatform(channels: Channel[]): Group[] {
	const groups: Group[] = [];
	for (const channel of channels) {
		const group = groups.find((each) => each.platform === channel.platform);
		if (group === undefined) groups.push({ platform: channel.platform, channels: [channel] });
		else group.channels.push(channel);
	}
	return groups;
}

// One platform's channels under their header, Linear's group row, which stays at the top as they
// scroll under it: the platform, and how many accounts are on it.
//
//   in LinkedIn  2
function PlatformGroup({ group, owning }: { group: Group; owning: Owning }) {
	const name = PLATFORM_NAMES[group.platform];
	return (
		<section aria-label={name}>
			<h2 className="sticky top-0 z-10 flex h-9 items-center gap-2 border-hairline border-b bg-hairline-soft px-6">
				<PlatformIcon platform={group.platform} />
				<span className="text-label-sm text-ink">{name}</span>
				<span className="text-body-sm text-mute tabular-nums">{count(group.channels.length)}</span>
			</h2>
			<ul className="divide-y divide-hairline border-hairline border-b">
				{group.channels.map((channel) => (
					<ChannelRow key={channel.platformId} channel={channel} owning={owning} />
				))}
			</ul>
		</section>
	);
}

// LinkedIn's mark before its name; the other platforms go by their name alone.
function PlatformIcon({ platform }: { platform: Platform }) {
	if (platform !== "linkedin") return null;
	return <LinkedinIcon className="size-3.5 shrink-0 text-mute" />;
}

// One channel, one dense line: its picture, its name, its handle in grey; at the end, how many
// follow it (and on LinkedIn, how many times its posts were shown), a channel to reconnect says
// so, whose it is, and the profile opens from the icon shown as the row is hovered.
//
//   (JM)  Jane Mock   @jane-mock    1,234 followers · 45.2K impressions   (jane@acme.com ▾)   ↗
function ChannelRow({ channel, owning }: { channel: Channel; owning: Owning }) {
	const name = connectionName(channel);
	return (
		<li className="group flex h-11 items-center gap-3 px-6 text-body-md hover:bg-hairline-soft">
			<Avatar label={name} url={channel.profileImageUrl} size="sm" />
			<span className="flex min-w-0 flex-1 items-baseline gap-2">
				<bdi className="max-w-[50%] shrink-0 truncate text-ink">{name}</bdi>
				<Handle username={channel.username} />
			</span>
			<Followers channel={channel} />
			<Reconnect channel={channel} />
			<ChannelOwner channel={channel} members={owning.members} onChanged={owning.onChanged} />
			<OpenProfile channel={channel} />
		</li>
	);
}

// The platforms Publora counts followers on; the others' rows ask for nothing.
const MEASURED: Platform[] = ["linkedin", "mastodon", "bluesky"];

// How many follow the channel, and on LinkedIn how many times its posts were shown in all, read
// from Publora as the row shows (api/src/metrics.rs), quietly: nothing while it loads, or when
// Publora can't say; every total LinkedIn gives, on hover.
//
//   1,234 followers · 45.2K impressions
function Followers({ channel }: { channel: Channel }) {
	if (!MEASURED.includes(channel.platform)) return null;
	return <Counted channel={channel.platformId} />;
}

function Counted({ channel }: { channel: string }) {
	const [stats] = useCommand(() => api.channelStats(channel), channel, {
		topics: ["channels"],
		quiet: true,
	});
	if (stats.state !== "ready" || stats.data.followers === null) return null;
	const { followers, totals } = stats.data;
	return (
		<span title={totalsTitle(totals)} className="shrink-0 text-body-sm text-faint tabular-nums">
			{followersOf(followers)}
			<Impressions totals={totals} />
		</span>
	);
}

// " · 45.2K impressions", after the followers; nothing where none were counted.
function Impressions({ totals }: { totals: Metrics | null }) {
	if (totals === null || totals.impressions === null) return null;
	return <> · {compact(totals.impressions)} impressions</>;
}

// Every total of the channel's posts, in words, for the hover; none without totals.
function totalsTitle(totals: Metrics | null): string | undefined {
	if (totals === null) return undefined;
	return `All its posts: ${wordsOf(totals).join(" · ")}`;
}

// "@jane" in grey after the name; nothing for an account Publora gives no username.
function Handle({ username }: { username: string | null }) {
	if (username === null) return null;
	return <bdi className="min-w-0 truncate text-mute">@{username}</bdi>;
}

// A channel Publora lost the connection to, which can't be posted on until it is reconnected
// there: the warning, as a button that opens app.publora.com.
function Reconnect({ channel }: { channel: Channel }) {
	if (channel.connectionStatus !== "reconnect_required") return null;
	return (
		<button
			type="button"
			onClick={() => toastFailure(api.openLink(PUBLORA))}
			className="flex shrink-0 cursor-pointer items-center gap-1.5 rounded-sm px-2 py-1 text-body-sm text-warning-deep hover:bg-warning-soft"
		>
			<TriangleAlert aria-hidden="true" className="size-3.5" />
			Reconnect on Publora
		</button>
	);
}

// Opens the account's profile on its platform, shown as the row is hovered or focused; nothing
// for one Publora gives no profile link.
function OpenProfile({ channel }: { channel: Channel }) {
	const url = channel.profileUrl;
	if (url === null) return <span aria-hidden="true" className="size-8 shrink-0" />;
	return (
		<span className="shrink-0 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
			<IconButton
				label="Open the profile"
				icon={<ExternalLink aria-hidden="true" className="size-4" />}
				onClick={() => toastFailure(api.openLink(url))}
			/>
		</span>
	);
}

// No channel yet, as Linear shows an empty screen: the app tile, where channels come from, and
// the way there.
//
//   ╭──╮
//   │◉ │┐
//   ╰──╯
//   No channels yet
//   Connect your LinkedIn, X and other accounts in your org's Publora account…
//   (↗ Connect on Publora)
function Empty() {
	return (
		<EmptyState
			art={<TileArt />}
			title="No channels yet"
			text="Connect your LinkedIn, X and other accounts in your org's Publora account. They show here, ready for your posts."
			action={
				<Button
					variant="primary"
					onClick={() => toastFailure(api.openLink(PUBLORA))}
					className="flex items-center gap-1.5"
				>
					<ExternalLink aria-hidden="true" className="size-4" />
					Connect on Publora
				</Button>
			}
		/>
	);
}

// A group's shape while Publora answers: its header, then two channels.
function Loading() {
	return (
		<div className="flex flex-col">
			<span className="sr-only">Loading the channels</span>
			<div className="flex h-9 items-center border-hairline border-b bg-hairline-soft px-6">
				<Skeleton className="h-3.5 w-20" />
			</div>
			<div className="divide-y divide-hairline">
				<ChannelSkeleton />
				<ChannelSkeleton />
			</div>
		</div>
	);
}

function ChannelSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 px-6">
			<Skeleton className="size-6 rounded-full" />
			<Skeleton className="h-4 w-40" />
			<Skeleton className="h-4 w-24" />
		</div>
	);
}
