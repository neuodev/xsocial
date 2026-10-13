import { Avatar, Clamped, IconButton } from "@xsocial/ui";
import { ExternalLink, Sparkles } from "lucide-react";
import { type ReactNode, useRef } from "react";

import type { Activity, Kind, Target as TargetData } from "@/api";
import { api, attempt } from "@/api";
import { Engagement } from "@/components/feed/engagement";
import { postUrl } from "@/components/feed/link";
import { Media } from "@/components/feed/media";
import { ago, leadLabel } from "@/format";
import { useSeen } from "@/hooks/seen";

const KIND_LABELS: Record<Kind, string> = {
	post: "Posted",
	comment: "Commented",
};

// What the lead did: "Posted", "Commented", or "Reposted" for a post with a target, which is
// how a repost is stored (its target is the original post).
function action(activity: Activity): string {
	if (activity.kind === "post" && activity.target !== null) return "Reposted";
	return KIND_LABELS[activity.kind];
}

// One activity, read like a post on LinkedIn: the lead's picture and name, what they did and
// when, then, for a post, what it is about in Arabic, what they wrote and what it shows (its
// pictures, the card of its link), or, inset, the post it was on with its author's picture and
// what that shows, and for a post how it is doing (reactions by kind, comments,
// reposts). The
// LinkedIn button is an icon in the corner. What people wrote is in any language, so its
// blocks take `dir="auto"` (right to left when they start in Arabic) and names sit in <bdi>,
// so an Arabic name cannot reorder the words around it.
//
// A card new to the user is marked "New" and counts as seen once it has been on screen
// (hooks/seen.ts); the mark stays until the feed is next opened.
//
// `children` goes below the content, inside the card: the feed puts Claude's proposal there.
export function ActivityCard({ activity, children }: { activity: Activity; children?: ReactNode }) {
	const card = useRef<HTMLElement>(null);
	const isNew = useSeen(card, activity);
	return (
		<article
			ref={card}
			className="rounded-md border border-hairline bg-canvas-elevated p-5 shadow-whisper"
		>
			<ActivityBody activity={activity} isNew={isNew} />
			{children}
		</article>
	);
}

// The card's content without its frame, for a card that shows more below it (a proposal, where
// `isNew` is false: only the feed tells what is new).
export function ActivityBody({ activity, isNew }: { activity: Activity; isNew: boolean }) {
	return (
		<>
			<Header activity={activity} isNew={isNew} />
			<Summary summary={activity.summary} />
			<Text text={activity.text} />
			<OwnMedia activity={activity} />
			<Target activity={activity} />
			<Engagement engagement={activity.engagement} repost={activity.target !== null} />
		</>
	);
}

// What the post is about, in Arabic, so the user grasps it before reading it: written by Xsocial
// with the post's suggested comments, so a post without them yet (or a comment) has none. Right
// to left. Set apart from what the lead wrote, so the two never read as one: headed "Summary"
// with the sparkle the suggestions use for what Xsocial wrote, in the smaller grey body type,
// behind a hairline rule on its starting (right) side. Not the grey box, which the feed keeps
// for the post an activity was on (`Target`).
function Summary({ summary }: { summary: string | null }) {
	if (summary === null) return null;
	return (
		<div dir="rtl" className="mt-3 border-hairline border-s-2 ps-3">
			<p className="flex items-center gap-1 text-eyebrow text-mute">
				<Sparkles aria-hidden="true" className="size-3.5 shrink-0" />
				<span dir="ltr">Summary</span>
			</p>
			<p lang="ar" className="mt-1 text-body-sm text-body">
				{summary}
			</p>
		</div>
	);
}

// "[photo] Mohamed Hatem / ● New · Commented · 6 hr ago            [↗]". The photo and the name
// open the lead's profile; the icon opens the post (for a comment, the post it is on). A failure
// to open shows as a toast.
function Header({ activity, isNew }: { activity: Activity; isNew: boolean }) {
	const label = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	const openProfile = () => attempt(() => api.openLinkedin(activity.leadUrl));
	return (
		<div className="flex items-center gap-3">
			<button
				type="button"
				aria-hidden="true"
				tabIndex={-1}
				className="shrink-0 cursor-pointer rounded-full"
				onClick={openProfile}
			>
				<Avatar label={label} url={activity.leadPicture} size="md" />
			</button>
			<div className="min-w-0">
				<button
					type="button"
					title="Open their LinkedIn profile"
					className="block cursor-pointer text-label-sm text-ink hover:text-link hover:underline"
					onClick={openProfile}
				>
					<bdi>{label}</bdi>
				</button>
				<p className="flex items-center gap-1 text-body-sm text-mute">
					<New isNew={isNew} />
					{action(activity)} · <When activity={activity} />
				</p>
			</div>
			<IconButton
				label="Open the post on LinkedIn"
				icon={<ExternalLink className="size-4" aria-hidden="true" />}
				className="ms-auto"
				onClick={() => openPost(activity)}
			/>
		</div>
	);
}

// "● New ·" in the accent blue, which DESIGN.md keeps for what is active.
function New({ isNew }: { isNew: boolean }) {
	if (!isNew) return null;
	return (
		<span className="flex items-center gap-1 text-link">
			<span aria-hidden="true" className="size-2 rounded-full bg-link" />
			New ·
		</span>
	);
}

// When they did it, or, for the rare post or comment without a date, when we found it.
function When({ activity }: { activity: Activity }) {
	const now = Date.now();
	if (activity.occurredAt === null) return <span>found {ago(activity.createdAt, now)}</span>;
	return <span>{ago(activity.occurredAt, now)}</span>;
}

function Text({ text }: { text: string | null }) {
	if (text === null) return null;
	return (
		<div className="mt-3">
			<Clamped text={text} lines={6} className="text-body-md text-ink" />
		</div>
	);
}

// What the lead's own post shows besides its text, under it. A comment's or a repost's media
// are the post it is on, so they go in that post's inset (`Target`) instead.
function OwnMedia({ activity }: { activity: Activity }) {
	if (activity.target !== null) return null;
	return <Media media={activity.media} onOpen={() => openPost(activity)} />;
}

// The post a comment was made on, or the original of a repost, inset, headed by its author, with
// what it shows.
function Target({ activity }: { activity: Activity }) {
	const { target } = activity;
	if (target === null) return null;
	return (
		<div className="mt-3 rounded-sm bg-hairline-soft p-3">
			<TargetAuthor target={target} />
			<TargetText text={target.text} />
			<Media media={activity.media} onOpen={() => openPost(activity)} />
		</div>
	);
}

function openPost(activity: Activity) {
	attempt(() => api.openLinkedin(postUrl(activity)));
}

// "[photo] Mahmoud Soliman, MSc's post", or "On a post" when the author is unknown. The photo and
// the name open the author's page when it is known.
function TargetAuthor({ target }: { target: TargetData }) {
	if (target.author === null) return <p className="text-body-sm text-mute">On a post</p>;
	return (
		<div className="flex items-center gap-2">
			<AuthorLink url={target.authorUrl} hidden>
				<Avatar label={target.author} url={target.authorPicture} size="sm" />
			</AuthorLink>
			<p className="min-w-0 truncate text-body-sm text-mute">
				<AuthorLink url={target.authorUrl}>
					<bdi className="text-label-sm text-ink hover:text-link hover:underline">
						{target.author}
					</bdi>
				</AuthorLink>
				's post
			</p>
		</div>
	);
}

// Opens the author's LinkedIn page; just its content when the page is not known (activities
// collected before the app stored it may lack one). `hidden` leaves a duplicate of the name, the
// photo, out of the tab order and screen readers.
function AuthorLink({
	url,
	hidden = false,
	children,
}: {
	url: string | null;
	hidden?: boolean;
	children: ReactNode;
}) {
	if (url === null) return children;
	return (
		<button
			type="button"
			title="Open their LinkedIn page"
			aria-hidden={hidden}
			tabIndex={hidden ? -1 : 0}
			className="shrink-0 cursor-pointer"
			onClick={() => attempt(() => api.openLinkedin(url))}
		>
			{children}
		</button>
	);
}

function TargetText({ text }: { text: string | null }) {
	if (text === null) return null;
	return (
		<div className="mt-2">
			<Clamped text={text} lines={3} className="text-body-md text-body" />
		</div>
	);
}
