import type { AssetId } from "@xsocial/common";
import { Avatar } from "@xsocial/ui";
import {
	BarChart3,
	FileText,
	Heart,
	MessageCircle,
	Play,
	Repeat2,
	Send,
	ThumbsUp,
} from "lucide-react";
import { type ReactNode, useLayoutEffect, useRef, useState } from "react";

import { assetUrl, type Channel, type Platform } from "@/api";
import { connectionName } from "@/components/common/connection";
import { AssetVideo } from "@/components/content/assets/video";
import { PLATFORM_NAMES } from "@/components/content/channels";
import { overflowOf } from "@/components/content/drafts/draft";

// How many files a preview shows; past it, the last one says how many more.
const SHOWN_FILES = 4;

// A file as a preview shows it: an image by its picture, a video playing, a PDF by a tile.
export type Shown = {
	key: string;
	kind: "image" | "video" | "document" | "file";
	// The library's asset it is; null for one put in on Publora's own app, shown as a tile.
	assetId: AssetId | null;
	name: string;
};

// What a preview shows: the text and first comment as written, the files, and how many
// characters the platform takes (null until checked), past which its text is marked.
export type Previewed = {
	content: string;
	firstComment: string;
	files: Shown[];
	takes: number | null;
};

// The draft as `channel`'s platform would show it in a feed, from the account posting it, now:
// LinkedIn's post, cut after three lines with "…more"; a short post of X, Threads, Bluesky or
// Mastodon, the characters past its limit marked as X marks them; a picture-first post of
// Instagram, TikTok, YouTube or Pinterest; else a post of a feed (Facebook, Telegram). Close to
// how each looks, not a copy of it: the platform has the last word.
export function Preview({ channel, previewed }: { channel: Channel; previewed: Previewed }) {
	const style = STYLES[channel.platform];
	if (style === "linkedin") return <LinkedinPost channel={channel} previewed={previewed} />;
	if (style === "short") return <ShortPost channel={channel} previewed={previewed} />;
	if (style === "picture") return <PicturePost channel={channel} previewed={previewed} />;
	return <FeedPost channel={channel} previewed={previewed} />;
}

// Which kind of post each platform shows.
const STYLES: Record<Platform, "linkedin" | "short" | "picture" | "feed"> = {
	linkedin: "linkedin",
	twitter: "short",
	threads: "short",
	bluesky: "short",
	mastodon: "short",
	instagram: "picture",
	tiktok: "picture",
	youtube: "picture",
	pinterest: "picture",
	facebook: "feed",
	telegram: "feed",
};

// LinkedIn's post: the account and "Now · 🌐", the text cut after three lines, the files, its
// buttons; and the first comment under it, from the same account.
//
//   (JM) Jane Mock
//        Now · 🌐
//   Hiring is a team sport, and most teams play it alone. Here is what
//   we changed…                                              …more
//   [photo]
//   ─────────────────────────────────────────────
//   👍 Like   💬 Comment   🔁 Repost   ➤ Send
//   (JM) Jane Mock · Author
//        The guide: https://acme.com
function LinkedinPost({ channel, previewed }: { channel: Channel; previewed: Previewed }) {
	const name = connectionName(channel);
	return (
		<div className="flex flex-col gap-3">
			<Card>
				<header className="flex items-center gap-2.5 px-4 pt-4">
					<Avatar label={name} url={channel.profileImageUrl} size="md" />
					<span className="flex min-w-0 flex-col">
						<bdi className="truncate text-label-sm text-ink">{name}</bdi>
						<span className="text-body-sm text-faint">Now · 🌐</span>
					</span>
				</header>
				<Words content={previewed.content} className="px-4 py-3 text-body-md text-body" />
				<Files files={previewed.files} />
				<footer className="mx-4 flex justify-between border-hairline border-t py-2 text-body-sm text-mute">
					<Button icon={<ThumbsUp aria-hidden="true" className="size-4" />} label="Like" />
					<Button icon={<MessageCircle aria-hidden="true" className="size-4" />} label="Comment" />
					<Button icon={<Repeat2 aria-hidden="true" className="size-4" />} label="Repost" />
					<Button icon={<Send aria-hidden="true" className="size-4" />} label="Send" />
				</footer>
			</Card>
			<FirstComment channel={channel} comment={previewed.firstComment} />
		</div>
	);
}

// A short post (X, Threads, Bluesky, Mastodon): the picture beside, the name, @handle and "now",
// the text whole, the characters past the platform's limit marked, the files, its counters.
//
//   (JM) Jane Mock @janemock · now
//        Hiring is a team sport, and most teams play it alone…[past 280, marked]
//        [photo] [photo]
//        💬  🔁  ♥  📊
function ShortPost({ channel, previewed }: { channel: Channel; previewed: Previewed }) {
	const name = connectionName(channel);
	return (
		<div className="flex flex-col gap-3">
			<Card>
				<div className="flex gap-3 p-4">
					<Avatar label={name} url={channel.profileImageUrl} size="md" />
					<div className="flex min-w-0 flex-1 flex-col gap-1">
						<p className="flex min-w-0 items-baseline gap-1.5 text-body-md">
							<bdi className="truncate text-label-sm text-ink">{name}</bdi>
							<Handle username={channel.username} />
							<span className="shrink-0 text-faint">· now</span>
						</p>
						<Marked content={previewed.content} takes={previewed.takes} />
						<Files files={previewed.files} rounded />
						<footer className="mt-1 flex justify-between pe-8 text-mute">
							<MessageCircle aria-label="Reply" role="img" className="size-4" />
							<Repeat2 aria-label="Repost" role="img" className="size-4" />
							<Heart aria-label="Like" role="img" className="size-4" />
							<BarChart3 aria-label="Views" role="img" className="size-4" />
						</footer>
					</div>
				</div>
			</Card>
			<FirstComment channel={channel} comment={previewed.firstComment} />
		</div>
	);
}

// A picture-first post (Instagram, TikTok, YouTube, Pinterest): the account, the first file
// filling the card, then the caption, cut after three lines.
function PicturePost({ channel, previewed }: { channel: Channel; previewed: Previewed }) {
	const name = connectionName(channel);
	return (
		<Card>
			<header className="flex items-center gap-2.5 p-3">
				<Avatar label={name} url={channel.profileImageUrl} size="sm" />
				<bdi className="truncate text-label-sm text-ink">{name}</bdi>
			</header>
			<Cover files={previewed.files} platform={channel.platform} />
			<Words content={previewed.content} className="p-3 text-body-md text-body" />
		</Card>
	);
}

// A post of a feed (Facebook, Telegram): the account, the text cut after three lines, the files.
function FeedPost({ channel, previewed }: { channel: Channel; previewed: Previewed }) {
	const name = connectionName(channel);
	return (
		<Card>
			<header className="flex items-center gap-2.5 px-4 pt-4">
				<Avatar label={name} url={channel.profileImageUrl} size="md" />
				<span className="flex min-w-0 flex-col">
					<bdi className="truncate text-label-sm text-ink">{name}</bdi>
					<span className="text-body-sm text-faint">Now</span>
				</span>
			</header>
			<Words content={previewed.content} className="px-4 py-3 text-body-md text-body" />
			<Files files={previewed.files} />
		</Card>
	);
}

// The card a post is drawn on: the canvas, as a feed is, a hairline round it.
function Card({ children }: { children: ReactNode }) {
	return (
		<article className="overflow-hidden rounded-md border border-hairline bg-canvas">
			{children}
		</article>
	);
}

// The text, cut after three lines as a feed cuts it, "…more" at the end of the third line; a
// faint word for nothing written yet.
function Words({ content, className }: { content: string; className: string }) {
	if (content.trim() === "") return <Nothing className={className} />;
	return <FeedText text={content} className={className} />;
}

// A post's text as LinkedIn's feed shows it: three lines, then, when there is more, "…more" in
// grey at the end of the third line (its left in Arabic, its right in English), over the words
// it covers; a click on it opens the whole text, which stays open, as LinkedIn's does. Whether
// the text runs past three lines is measured once laid out: a short post shows no "…more".
//
//   Hiring is a team sport, and most teams play it alone. Here is
//   what we changed in how we hire, step by step, after a year of
//   getting it wrong, and what it did for our first ninety…  …more
function FeedText({ text, className }: { text: string; className: string }) {
	const ref = useRef<HTMLParagraphElement>(null);
	const [open, setOpen] = useState(false);
	const [cut, setCut] = useState(false);

	// Measured while cut: taller content than its three lines means lines are hidden.
	useLayoutEffect(() => {
		const element = ref.current;
		if (element === null || open) return;
		setCut(element.scrollHeight > element.clientHeight + 1);
	}, [open]);

	return (
		<div dir="auto" className={className}>
			<div className="relative">
				<p ref={ref} dir="auto" className={openness(open)}>
					{text}
				</p>
				<MoreWords shown={cut && !open} onOpen={() => setOpen(true)} />
			</div>
		</div>
	);
}

// Cut after three lines until opened; its line breaks kept either way.
function openness(open: boolean): string {
	if (open) return "whitespace-pre-line break-words";
	return "line-clamp-3 whitespace-pre-line break-words";
}

// "…more", grey, over the end of the third line, the card's colour behind it so it reads clean.
function MoreWords({ shown, onOpen }: { shown: boolean; onOpen: () => void }) {
	if (!shown) return null;
	return (
		<button
			type="button"
			onClick={onOpen}
			className="absolute end-0 bottom-0 cursor-pointer bg-canvas ps-1.5 text-mute hover:text-ink hover:underline"
		>
			…more
		</button>
	);
}

function Nothing({ className }: { className: string }) {
	return <p className={`${className} text-faint`}>Nothing written yet</p>;
}

// The text whole, the characters past `takes` marked in red, as X marks what won't fit.
//
//   takes 10, "Hiring is a team sport" → "Hiring is " then "a team sport" marked
function Marked({ content, takes }: { content: string; takes: number | null }) {
	if (content.trim() === "") return <Nothing className="text-body-md" />;
	const { within, past } = overflowOf(content, takes);
	return (
		<p dir="auto" className="whitespace-pre-line break-words text-body-md text-ink">
			{within}
			<Past text={past} />
		</p>
	);
}

function Past({ text }: { text: string }) {
	if (text === "") return null;
	return <mark className="rounded-sm bg-error/15 text-error-deep">{text}</mark>;
}

// "@janemock" in grey; nothing for an account with no username.
function Handle({ username }: { username: string | null }) {
	if (username === null) return null;
	return <bdi className="min-w-0 truncate text-faint">@{username}</bdi>;
}

// One of a post's buttons, drawn, not pressed.
function Button({ icon, label }: { icon: ReactNode; label: string }) {
	return (
		<span className="flex items-center gap-1.5 px-2 py-1">
			{icon}
			{label}
		</span>
	);
}

// The first comment, under the post, from the account posting it; nothing without one.
function FirstComment({ channel, comment }: { channel: Channel; comment: string }) {
	if (comment.trim() === "") return null;
	const name = connectionName(channel);
	return (
		<div className="flex gap-2.5 ps-4">
			<Avatar label={name} url={channel.profileImageUrl} size="sm" />
			<div className="flex min-w-0 flex-col gap-0.5 rounded-md bg-hairline-soft px-3 py-2">
				<span className="text-label-sm text-ink">
					<bdi>{name}</bdi> <span className="font-normal text-faint">· Author</span>
				</span>
				<p dir="auto" className="whitespace-pre-line break-words text-body-md text-body">
					{comment}
				</p>
			</div>
		</div>
	);
}

// The files, under the text: one filling the width at 4:5, two side by side, more in a grid of
// two columns, the fourth saying how many more there are.
function Files({ files, rounded = false }: { files: Shown[]; rounded?: boolean }) {
	if (files.length === 0) return null;
	const shown = files.slice(0, SHOWN_FILES);
	const more = files.length - shown.length;
	return (
		<div className={grid(shown.length, rounded)}>
			{shown.map((file) => (
				<File
					key={file.key}
					file={file}
					more={moreOn(file, shown, more)}
					tall={shown.length === 1}
				/>
			))}
		</div>
	);
}

// The grid the files sit in: edge to edge in a feed's card, rounded in a short post's.
//
// | files | rounded | grid                                    |
// | ----- | ------- | --------------------------------------- |
// | 1     | no      | one column, edge to edge, under the text |
// | 3     | yes     | two columns, rounded, inside the text's column |
function grid(count: number, rounded: boolean): string {
	const columns = count === 1 ? "grid-cols-1" : "grid-cols-2";
	if (rounded)
		return `mt-2 grid ${columns} gap-0.5 overflow-hidden rounded-md border border-hairline`;
	return `grid ${columns} gap-0.5`;
}

// How many more files there are, on the last one shown; none on the others.
function moreOn(file: Shown, shown: Shown[], more: number): number {
	if (more <= 0 || shown.at(-1) !== file) return 0;
	return more;
}

// One file: an image's picture, cropped to fill its cell; a video, playable; a PDF's tile. A
// post's one file stands 4:5, the portrait shape a phone's feed shows whole and largest (1080 ×
// 1350); with more, each cell is square.
function File({ file, more, tall }: { file: Shown; more: number; tall: boolean }) {
	const size = tall ? "aspect-[4/5] w-full" : "aspect-square w-full";
	return (
		<div className="relative">
			<Face file={file} size={size} />
			<More count={more} />
		</div>
	);
}

function Face({ file, size }: { file: Shown; size: string }) {
	if (file.assetId !== null && file.kind === "video") {
		return <AssetVideo assetId={file.assetId} label={file.name} className={size} look="filling" />;
	}
	if (file.assetId !== null && file.kind === "image") {
		return <img src={assetUrl(file.assetId)} alt={file.name} className={`${size} object-cover`} />;
	}
	if (file.kind === "video") {
		return (
			<span className={`${size} flex min-h-40 items-center justify-center bg-ink text-canvas`}>
				<Play aria-label={file.name} role="img" className="size-8" />
			</span>
		);
	}
	return (
		<span
			className={`${size} flex min-h-40 flex-col items-center justify-center gap-2 bg-hairline-soft text-mute`}
		>
			<FileText aria-hidden="true" className="size-8" />
			<span className="max-w-[80%] truncate text-body-sm">{file.name}</span>
		</span>
	);
}

// "+2" over the last file shown, for the files past it.
function More({ count }: { count: number }) {
	if (count === 0) return null;
	return (
		<span className="absolute inset-0 flex items-center justify-center bg-scrim/60 text-heading-md text-white">
			+{count}
		</span>
	);
}

// A picture-first post's cover: its first file filling the card, square; a quiet tile saying the
// platform needs one, for none.
function Cover({ files, platform }: { files: Shown[]; platform: Platform }) {
	const first = files.at(0);
	if (first === undefined) {
		return (
			<span className="flex aspect-square w-full items-center justify-center bg-hairline-soft text-body-sm text-mute">
				{PLATFORM_NAMES[platform]} needs an image or a video
			</span>
		);
	}
	return <Face file={first} size="aspect-square w-full" />;
}
