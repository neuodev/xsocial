import { postUrl } from "@xsocial/common";
import { Avatar, Clamped, IconButton, Labels } from "@xsocial/ui";
import { Bookmark, BookmarkCheck, ExternalLink } from "lucide-react";
import { type ReactNode, useState } from "react";

import type { Activity, Kind, Target as TargetData } from "@/api";
import { api, attempt } from "@/api";
import { Engagement } from "@/components/feed/engagement";
import { Media } from "@/components/feed/media";
import { ago, date, leadLabel } from "@/format";

const KIND_LABELS: Record<Kind, string> = {
	post: "Posted",
	comment: "Commented",
};

// What the lead did: "Posted", "Commented", or "Reposted" for a post with a target, which is
// how a repost is stored (its target is the original post).
export function action(activity: Activity): string {
	if (activity.kind === "post" && activity.target !== null) return "Reposted";
	return KIND_LABELS[activity.kind];
}

// One activity, quiet and dense, Linear-style, as the extension's panel draws it:
//
//   (MH) Mohamed Hatem · posted 6 hr. ago  [High] [Hiring]                        🔖  ↗
//   What it is about, in a line or two (Xsocial's summary)
//   Show post                       ← folds out what they wrote, what it shows, the post it was
//                                     on, and how it is doing; the post itself with no summary
//
// What people wrote is in any language, so its blocks take `dir="auto"` (right to left when they
// start in Arabic) and names sit in <bdi>, so an Arabic name cannot reorder the words around it.
//
// `children` goes below the content, inside the card: the feed puts Claude's proposal there.
export function ActivityCard({ activity, children }: { activity: Activity; children?: ReactNode }) {
	return (
		<article className="rounded-md border border-hairline bg-canvas-elevated px-5 py-4">
			<ActivityBody activity={activity} />
			{children}
		</article>
	);
}

// The card's content without its frame, for a card that shows more below it (a proposal).
export function ActivityBody({ activity }: { activity: Activity }) {
	return (
		<>
			<Header activity={activity} />
			<Gist activity={activity} />
		</>
	);
}

// What the card says of the activity, as short as it can: the line Xsocial wrote on what it is
// about, in ink, with "Show post" folding the post out beneath it; the post itself, as it is,
// when Xsocial wrote no such line (a comment, or a post not proposed for yet).
function Gist({ activity }: { activity: Activity }) {
	const [open, setOpen] = useState(false);
	if (activity.summary === null) return <Post activity={activity} />;
	return (
		<div className="mt-2.5 flex flex-col gap-1.5">
			<p dir="auto" className="text-body-md text-ink">
				{activity.summary}
			</p>
			<button
				type="button"
				aria-expanded={open}
				onClick={() => setOpen(!open)}
				className="cursor-pointer self-start text-body-sm text-mute hover:text-ink"
			>
				{postToggle(open)}
			</button>
			<Folded open={open} activity={activity} />
		</div>
	);
}

// What the toggle under the summary says: "Show post" while the post is folded away.
function postToggle(open: boolean): string {
	if (open) return "Hide post";
	return "Show post";
}

// The post under its summary, once shown, set off by a hairline at its side.
function Folded({ open, activity }: { open: boolean; activity: Activity }) {
	if (!open) return null;
	return (
		<div className="border-hairline border-s-2 ps-3">
			<Post activity={activity} />
		</div>
	);
}

// The post itself: what the lead wrote, what their own post shows (its pictures, the card of its
// link), or, inset, the post it was on with what that shows; and, for a post, how it is doing.
function Post({ activity }: { activity: Activity }) {
	return (
		<>
			<Text text={activity.text} />
			<OwnMedia activity={activity} />
			<Target activity={activity} />
			<Engagement engagement={activity.engagement} repost={activity.target !== null} />
		</>
	);
}

// One line: the lead's small picture and name, which open their profile, then what they did and
// how long ago in grey (the full time on hover), how much it matters and its tags (`Labels`),
// and at the far side the bookmark, which saves the post as a ref, and the arrow, which opens
// the post (for a comment, the post it is on), as small ghost icons. A failure shows as a toast.
//
//   (MH) Mohamed Hatem · commented 6 hr. ago  [High] [Hiring]                     🔖  ↗
function Header({ activity }: { activity: Activity }) {
	const label = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	const openProfile = () => attempt(() => api.openLinkedin(activity.leadUrl));
	return (
		<div className="flex items-center gap-2">
			<button
				type="button"
				aria-hidden="true"
				tabIndex={-1}
				className="shrink-0 cursor-pointer rounded-full"
				onClick={openProfile}
			>
				<Avatar label={label} url={activity.leadPicture} size="sm" />
			</button>
			<p className="flex min-w-0 items-baseline gap-1.5 text-body-sm">
				<button
					type="button"
					title="Open their LinkedIn profile"
					className="min-w-0 cursor-pointer truncate text-label-sm text-ink hover:underline"
					onClick={openProfile}
				>
					<bdi>{label}</bdi>
				</button>
				<span className="shrink-0 text-mute">
					· {action(activity).toLowerCase()} <When activity={activity} />
				</span>
			</p>
			<Labels importance={activity.importance} tags={activity.tags} className="shrink-0" />
			<div className="ms-auto flex shrink-0 items-center gap-0.5">
				<SaveAsRef activity={activity} />
				<IconButton
					label="Open the post on LinkedIn"
					icon={<ExternalLink aria-hidden="true" />}
					size="sm"
					onClick={() => openPost(activity)}
				/>
			</div>
		</div>
	);
}

// Saves the post as one of the org's refs, to learn from (Content's Refs): a post as itself, a
// comment as the post it was on, the comment its note. Once saved, it says so with a check;
// saving again brings the ref up to date.
function SaveAsRef({ activity }: { activity: Activity }) {
	const [saved, setSaved] = useState(false);
	async function save() {
		const done = await attempt(() =>
			api.addRefs({
				activities: [{ id: activity.id, note: null }],
				links: [],
				texts: [],
				tagIds: [],
			}),
		);
		if (done) setSaved(true);
	}
	if (saved) {
		return (
			<IconButton
				label="Saved as a ref"
				hint="It's in Content's Refs, for you and Claude to learn from."
				icon={<BookmarkCheck className="text-link" aria-hidden="true" />}
				size="sm"
				onClick={save}
			/>
		);
	}
	return (
		<IconButton
			label="Save as ref"
			hint="Keep the post in Content's Refs, to learn from for your own."
			icon={<Bookmark aria-hidden="true" />}
			size="sm"
			onClick={save}
		/>
	);
}

// When they did it, the full time on hover, or, for the rare post or comment without a date,
// when we found it.
function When({ activity }: { activity: Activity }) {
	const now = Date.now();
	if (activity.occurredAt === null) {
		return <span title={date(activity.createdAt)}>found {ago(activity.createdAt, now)}</span>;
	}
	return <span title={date(activity.occurredAt)}>{ago(activity.occurredAt, now)}</span>;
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
