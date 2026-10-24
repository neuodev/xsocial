import type { Post, RefMedia } from "@xsocial/common";
import { FileText, Play } from "lucide-react";
import { type ReactNode, useState } from "react";

import { Avatar } from "@/avatar";
import { Clamped } from "@/clamped";
import { ago } from "@/time";

// A LinkedIn post as a page showed it, read top to bottom, in the extension's panel beside the
// page (to save it as a ref) and on the window's Refs screen (once saved). `action` sits beside
// the author: the panel's Save, the window's Open and Remove; `children`, if any, close the card:
// the window's note on the ref.
//
//   RECRUITERA REPOSTED THIS
//   (avatar) Huda Elshwadfy                                   [action]
//            Product Marketing Manager at Recruitera
//            1 week ago
//   One thing product marketing keeps teaching me: building a great…
//   Show more
//   [photo]
//   26 reactions · 2 comments · 2 reposts
//   [children]
//
// It reads only how a post shows (`ShownPost`), so a post on a page and a saved ref are drawn
// alike.
export function PostCard({
	post,
	now,
	action,
	children,
}: {
	post: ShownPost;
	now: number;
	action: ReactNode;
	children?: ReactNode;
}) {
	return (
		<article className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<Context context={post.context} />
			<div className="flex items-start gap-2">
				<Author post={post} now={now} />
				{action}
			</div>
			<Words text={post.text} />
			<Shows media={post.media} />
			<Counted counts={post.counts} />
			{children}
		</article>
	);
}

// Why the page showed the post, as an eyebrow over it: "RECRUITERA REPOSTED THIS".
function Context({ context }: { context: string | null }) {
	if (context === null) return null;
	return <p className="font-mono text-eyebrow text-mute uppercase">{context}</p>;
}

// What a post card shows of a post: who wrote it, why the page showed it, its words, media and
// counts, and when.
export type ShownPost = Pick<Post, "author" | "context" | "text" | "media" | "counts" | "posted">;

function Author({ post, now }: { post: ShownPost; now: number }) {
	const name = post.author.name ?? "Someone on LinkedIn";
	return (
		<div className="flex min-w-0 flex-1 items-center gap-3">
			<Avatar label={name} url={post.author.pictureUrl} size="md" />
			<div className="min-w-0 flex-1">
				<p className="truncate text-label-sm text-ink">
					<bdi>{name}</bdi>
				</p>
				<Headline headline={post.author.headline} />
				<Posted posted={post.posted} now={now} />
			</div>
		</div>
	);
}

function Headline({ headline }: { headline: string | null }) {
	if (headline === null) return null;
	return (
		<p dir="auto" className="truncate text-body-sm text-mute">
			{headline}
		</p>
	);
}

function Posted({ posted, now }: { posted: Post["posted"]; now: number }) {
	if (posted === null) return null;
	return <p className="text-body-sm text-mute">{ago(posted.at, now)}</p>;
}

function Words({ text }: { text: string | null }) {
	if (text === null) return null;
	return <Clamped text={text} lines={3} className="text-body-sm text-body" />;
}

// What the post shows besides its words: the first of them, as LinkedIn leads with it, and how
// many more ("+ 3 more").
function Shows({ media }: { media: RefMedia[] }) {
	const [first, ...rest] = media;
	if (first === undefined) return null;
	return (
		<div className="flex flex-col gap-1">
			<MediaItem media={first} />
			<More count={rest.length} />
		</div>
	);
}

function More({ count }: { count: number }) {
	if (count === 0) return null;
	return <p className="text-body-sm text-mute">+ {count} more</p>;
}

function MediaItem({ media }: { media: RefMedia }) {
	if (media.kind === "image") return <Picture url={media.url} alt={media.alt} />;
	if (media.kind === "video") return <Video coverUrl={media.coverUrl} />;
	return (
		<Labelled
			icon={<FileText className="size-4" aria-hidden="true" />}
			label={documentLabel(media.title)}
		/>
	);
}

// "Document · Swipe", or "Document" when it shows no title.
function documentLabel(title: string | null): string {
	if (title === null) return "Document";
	return `Document · ${title}`;
}

// A photo, or nothing once it fails to load: LinkedIn's links expire after a few weeks.
function Picture({ url, alt }: { url: string; alt: string | null }) {
	const [failed, setFailed] = useState(false);
	if (failed) return null;
	return (
		<img
			src={url}
			alt={alt ?? "A photo in the post"}
			onError={() => setFailed(true)}
			className="max-h-56 w-full rounded-md border border-hairline object-cover"
		/>
	);
}

// A video by its cover, marked as one; a line saying so when its cover is not known or no longer
// loads.
function Video({ coverUrl }: { coverUrl: string | null }) {
	const [failed, setFailed] = useState(false);
	const icon = <Play className="size-4" aria-hidden="true" />;
	if (coverUrl === null || failed) return <Labelled icon={icon} label="Video" />;
	return (
		<div className="relative">
			<img
				src={coverUrl}
				alt="The video's cover"
				onError={() => setFailed(true)}
				className="max-h-56 w-full rounded-md border border-hairline object-cover"
			/>
			<span className="absolute start-2 bottom-2 flex size-8 items-center justify-center rounded-full bg-canvas-elevated text-ink">
				{icon}
			</span>
		</div>
	);
}

function Labelled({ icon, label }: { icon: ReactNode; label: string }) {
	return (
		<p className="flex items-center gap-2 rounded-md border border-hairline px-3 py-2 text-body-sm text-body">
			{icon}
			<span className="truncate">{label}</span>
		</p>
	);
}

function Counted({ counts }: { counts: Post["counts"] }) {
	const line = countsLine(counts);
	if (line === null) return null;
	return <p className="text-body-sm text-mute">{line}</p>;
}

// The counts under a post, those it showed, in LinkedIn's order; null when it showed none.
//
//   { reactions: 26, comments: 2, reposts: 2 }       → "26 reactions · 2 comments · 2 reposts"
//   { reactions: 1, comments: null, reposts: 1 }     → "1 reaction · 1 repost"
//   { reactions: null, comments: null, reposts: null } → null
export function countsLine(counts: Post["counts"]): string | null {
	const parts = [
		counted(counts.reactions, "reaction"),
		counted(counts.comments, "comment"),
		counted(counts.reposts, "repost"),
	].filter((part) => part !== null);
	if (parts.length === 0) return null;
	return parts.join(" · ");
}

function counted(count: number | null, noun: string): string | null {
	if (count === null) return null;
	if (count === 1) return `1 ${noun}`;
	return `${count.toLocaleString()} ${noun}s`;
}
