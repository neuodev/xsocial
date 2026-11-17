import { Avatar, IconButton, Skeleton, Unavailable } from "@xsocial/ui";
import { ExternalLink, Eye, Heart, MessageCircle } from "lucide-react";
import type { ReactNode } from "react";

import { api, type Channel, type PostMetrics, toastFailure } from "@/api";
import { connectionName } from "@/components/common/connection";
import { PLATFORM_NAMES } from "@/components/content/channels";
import { reasonOf, totalsOf, wordsOf } from "@/components/content/drafts/figures";
import { compact, count } from "@/format";
import { useCommand } from "@/hooks/command";

// How a published post did, read from Publora as it shows (api/src/metrics.rs), never kept: in a
// row of Published, its posts' figures added up; on its page, each channel's own. Each loads
// quietly: a figure Publora can't give leaves its place empty rather than raising a toast per
// row.

// A row's figures: the impressions, reactions and comments of its posts together, compact, each
// named on hover; a dash while they load, nothing for none counted.
//
//   👁 1.2K   ♡ 78   💬 3
export function RowFigures({ id }: { id: string }) {
	const [metrics] = useCommand(() => api.publicationMetrics(id), id, {
		topics: ["publications"],
		quiet: true,
	});
	if (metrics.state === "loading") {
		return <Skeleton className="h-3.5 w-28 shrink-0" label="Loading how it did" />;
	}
	if (metrics.state === "failed") return <span className="w-28 shrink-0" />;
	const totals = totalsOf(metrics.data.posts);
	return (
		<span className="flex w-28 shrink-0 items-center justify-end gap-3 text-body-sm text-faint tabular-nums">
			<Figure value={totals.impressions} named="impressions" icon={<Eye />} />
			<Figure value={totals.reactions} named="reactions" icon={<Heart />} />
			<Figure value={totals.comments} named="comments" icon={<MessageCircle />} />
		</span>
	);
}

// One figure: its icon and its count, compact ("1.2K"); in full on hover ("1,240 impressions").
function Figure({ value, named, icon }: { value: number | null; named: string; icon: ReactNode }) {
	if (value === null) return null;
	return (
		<span title={`${count(value)} ${named}`} className="flex items-center gap-1 [&_svg]:size-3.5">
			<span aria-hidden="true" className="flex">
				{icon}
			</span>
			{compact(value)}
			<span className="sr-only">{named}</span>
		</span>
	);
}

// The post's page's results, a channel at a time, in its channels' order: the account, its
// platform, the post's link once out; under them, each figure counted, or why there are none.
//
//   (JM) Jane Mock  LinkedIn                       ↗
//        1,240 impressions · 800 reached · 36 reactions · 4 reposts
//   (JM) janemock  X                               ↗
//        Publora reports no figures for X
export function ChannelResults({ id, channels }: { id: string; channels: Channel[] }) {
	const [metrics] = useCommand(() => api.publicationMetrics(id), id, {
		topics: ["publications"],
		quiet: true,
	});
	if (metrics.state === "loading") return <ResultsSkeleton />;
	if (metrics.state === "failed") return <Unavailable what="its figures" />;
	return (
		<ul className="flex flex-col gap-3">
			{metrics.data.posts.map((post) => (
				<ChannelResult key={post.channel} post={post} channels={channels} />
			))}
		</ul>
	);
}

function ChannelResult({ post, channels }: { post: PostMetrics; channels: Channel[] }) {
	const name = nameOf(post.channel, channels);
	return (
		<li className="flex flex-col gap-1 px-2">
			<span className="flex h-6 items-center gap-2">
				<Avatar label={name} url={pictureOf(post.channel, channels)} size="sm" />
				<bdi className="min-w-0 truncate text-body-md text-ink">{name}</bdi>
				<span className="shrink-0 text-body-sm text-faint">{PLATFORM_NAMES[post.platform]}</span>
				<OpenPost post={post} />
			</span>
			<Said post={post} />
		</li>
	);
}

// The post's figures in words, or why it has none.
function Said({ post }: { post: PostMetrics }) {
	const reason = reasonOf(post, PLATFORM_NAMES[post.platform]);
	if (reason !== null || post.metrics === null) {
		return <p className="ps-8 text-body-sm text-faint">{reason}</p>;
	}
	return (
		<p className="ps-8 text-body-sm text-mute tabular-nums">{wordsOf(post.metrics).join(" · ")}</p>
	);
}

// Opens the post on its platform; nothing before it is out, or where its id can't say where.
function OpenPost({ post }: { post: PostMetrics }) {
	const link = post.link;
	if (link === null) return null;
	return (
		<span className="ms-auto">
			<IconButton
				label={`Open on ${PLATFORM_NAMES[post.platform]}`}
				size="sm"
				icon={<ExternalLink aria-hidden="true" />}
				onClick={() => toastFailure(api.openLink(link))}
			/>
		</span>
	);
}

// The channel's name as the org's channels give it; its id for one since removed from Publora.
// Insights names its best times' channels by it too.
export function nameOf(id: string, channels: Channel[]): string {
	const channel = channels.find((each) => each.platformId === id);
	if (channel === undefined) return id;
	return connectionName(channel);
}

// The channel's picture; none for one since removed, or without one.
export function pictureOf(id: string, channels: Channel[]): string | null {
	const channel = channels.find((each) => each.platformId === id);
	if (channel === undefined) return null;
	return channel.profileImageUrl;
}

// Two channels' shape while their figures load.
function ResultsSkeleton() {
	return (
		<div className="flex flex-col gap-3 px-2">
			<span className="sr-only">Loading how it did</span>
			<Skeleton className="h-10 w-full" />
			<Skeleton className="h-10 w-full" />
		</div>
	);
}
