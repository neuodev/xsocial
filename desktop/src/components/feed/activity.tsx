import { postUrl } from "@xsocial/common";
import {
	Avatar,
	Clamped,
	IconButton,
	IMPORTANCE_NAMES,
	type Importance,
	ImportanceBars,
} from "@xsocial/ui";
import { cva } from "class-variance-authority";
import { Bookmark, BookmarkCheck, ExternalLink } from "lucide-react";
import { type ReactNode, useState } from "react";

import type { Activity, Kind, Target as TargetData } from "@/api";
import { api, toastFailure } from "@/api";
import { Engagement } from "@/components/feed/engagement";
import { Media } from "@/components/feed/media";
import { ago, date, leadLabel } from "@/format";

/** What the lead did, by the kind of activity: a post "Posted", a comment "Commented". */
const LABEL_BY_KIND: Record<Kind, string> = {
	post: "Posted",
	comment: "Commented",
};

/**
 * What the lead did: "Posted", "Commented", or "Reposted" for a post with a target, which is
 * how a repost is stored (its target is the original post).
 *
 *   a post, no target   → "Posted"
 *   a post, a target    → "Reposted"
 *   a comment           → "Commented"
 */
export function action(activity: Activity): string {
	if (activity.kind === "post" && activity.target !== null) return "Reposted";
	return LABEL_BY_KIND[activity.kind];
}

/**
 * The space a card's lines keep at their start, under the name rather than the picture: the
 * small avatar (24px) and the gap after it (8px), 24 + 8 = 32px = 2rem.
 */
const INDENT = "ps-8";

/** How many lines of what someone wrote show before "Show more": the lead's words, a post's. */
const CLAMPED_LINES = 3;

/**
 * One activity as Linear draws an issue: one flat surface, its properties as chips on the header
 * line, Xsocial's summary as its title, and whatever it quotes in a single hairline box, never a
 * frame inside a frame inside a frame.
 *
 *   ┌────────────────────────────────────────────────────────────────────┐
 *   │ (MN) Mayar Nagy · reposted 5 days ago   (▂ Low) (Job Posting)  🔖 ↗ │  who, when, properties
 *   │      A repost of a Sales Account Manager opening at Amjaad.        │  Xsocial's summary
 *   │      What they wrote, in grey, three lines until "Show more"       │  the lead's words
 *   │      ┌──────────────────────────────────────────────────────────┐  │
 *   │      │ (ME) Mayar Elessawy's post                               │  │  the post it is on
 *   │      │ I'm #hiring. Know anyone who might be interested?        │  │  (a repost's
 *   │      │ [logo] Sales Account Manager · Job by Amjaad             │  │  original), with
 *   │      │ 👍 4  💬 0  ⟳ 3                         counted 5d ago │  │  its counts
 *   │      └──────────────────────────────────────────────────────────┘  │
 *   ├────────────────────────────────────────────────────────────────────┤
 *   │ ✦ Xsocial suggests reacting with Like: …                           │  `children`
 *   └────────────────────────────────────────────────────────────────────┘
 *
 * What people wrote is in any language, so its blocks take `dir="auto"` (an Arabic summary sits
 * at the right) and names sit in <bdi>, so an Arabic name cannot reorder the words around it.
 * `children` goes below, inside the card: the feed puts the suggestion there, a lead's page what
 * was done on it.
 */
export function ActivityCard({ activity, children }: { activity: Activity; children?: ReactNode }) {
	return (
		<article className="rounded-md border border-hairline bg-canvas-elevated px-5 py-4">
			<ActivityBody activity={activity} />
			{children}
		</article>
	);
}

/**
 * The card's content without its frame, for where it shows inside something else: the review's
 * activity open, a proposal, a schedule, the agent's card. Each part keeps its own top margin
 * and renders nothing when it has nothing to show, so a comment without a summary starts at its
 * words.
 */
export function ActivityBody({ activity }: { activity: Activity }) {
	return (
		<div className="group">
			<Header activity={activity} />
			<div className={`flex flex-col ${INDENT}`}>
				<Title summary={activity.summary} />
				<Text text={activity.text} lead={activity.summary === null} />
				<OwnMedia activity={activity} />
				<Target activity={activity} />
				<OwnEngagement activity={activity} />
			</div>
		</div>
	);
}

/**
 * One line: the lead's small picture and name, which open their profile, then what they did and
 * how long ago (the full time on hover); at the far side its properties, then, shown on hover,
 * the bookmark, which saves the post as a ref, and the arrow, which opens the post (for a
 * comment, the post it is on). The hover actions keep their room while hidden, so nothing shifts
 * as they show. A failure shows as a toast.
 *
 *   (MH) Mohamed Hatem · commented 6 hr. ago              (▂▄▆ High) (Hiring)  🔖 ↗
 */
function Header({ activity }: { activity: Activity }) {
	const label = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });

	/** Opens the lead's LinkedIn profile, from their picture or their name. */
	const openProfile = () => toastFailure(api.openLinkedin(activity.leadUrl));

	return (
		<div className="flex h-7 items-center gap-2">
			<button
				type="button"
				aria-hidden="true"
				tabIndex={-1}
				className="shrink-0 cursor-pointer rounded-full"
				onClick={openProfile}
			>
				<Avatar label={label} url={activity.leadPicture} size="sm" />
			</button>
			<p className="flex min-w-0 flex-1 items-baseline gap-1.5 text-body-sm">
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
			<Properties importance={activity.importance} tags={activity.tags} />
			<div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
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

/**
 * How much it matters and its tags, as Linear shows an issue's priority and labels: small
 * hairline chips, the level first with its bars; nothing for one neither ranked nor tagged. The
 * level never shrinks; a long tag is cut at 10rem with an ellipsis, its whole name on hover.
 *
 *   (▂▄▆ High) (Hiring) (Funding)
 */
function Properties({ importance, tags }: { importance: Importance | null; tags: string[] }) {
	if (importance === null && tags.length === 0) return null;
	return (
		<ul aria-label="Importance and tags" className="flex min-w-0 items-center gap-1">
			<Level importance={importance} />
			{tags.map((tag) => (
				<Tag key={tag} tag={tag} />
			))}
		</ul>
	);
}

/** A property's chip: 24px tall, a full pill, a hairline around the body grey. */
const CHIP = "flex h-6 items-center gap-1.5 rounded-full border border-hairline px-2 text-body-sm";

/** The activity's importance as a chip, its bars then its name: "(▂▄▆ High)"; none unranked. */
function Level({ importance }: { importance: Importance | null }) {
	if (importance === null) return null;
	return (
		<li className={`${CHIP} shrink-0 text-body`}>
			<ImportanceBars importance={importance} />
			{IMPORTANCE_NAMES[importance]}
			<span className="sr-only"> importance</span>
		</li>
	);
}

/** One of the activity's tags as a chip, "(Hiring)", cut short with "…" past 10rem. */
function Tag({ tag }: { tag: string }) {
	return (
		<li title={tag} className={`${CHIP} min-w-0 text-body`}>
			<span dir="auto" className="max-w-40 truncate">
				{tag}
			</span>
		</li>
	);
}

/**
 * What the activity is about, as Xsocial summed it up, as the card's title: in ink at the label
 * weight; nothing for one it has not summed up yet (a comment, a post being written).
 */
function Title({ summary }: { summary: string | null }) {
	if (summary === null) return null;
	return (
		<p dir="auto" className="mt-1.5 text-label-sm text-ink">
			{summary}
		</p>
	);
}

/**
 * Saves the post as one of the org's refs, to learn from (Content's Refs): a post as itself, a
 * comment as the post it was on, the comment its note. Once saved, it says so with a check;
 * saving again brings the ref up to date. Optimistic: the check shows at once, and a refusal
 * toasts and takes it back.
 */
function SaveAsRef({ activity }: { activity: Activity }) {
	const [saved, setSaved] = useState(false);

	/** Shows the check at once, then saves the post as a ref. */
	async function save() {
		setSaved(true);
		const done = await toastFailure(
			api.addRefs({
				activities: [{ id: activity.id, note: null }],
				links: [],
				texts: [],
				tagIds: [],
			}),
		);

		/** A refusal takes the check back, even on saving again: the ref may be out of date. */
		if (!done) setSaved(false);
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

/**
 * When they did it, the full time on hover, or, for the rare post or comment without a date,
 * when we found it.
 *
 *   occurred 6 hours ago            → "6 hr. ago"
 *   no date, found 2 days ago       → "found 2 days ago"
 */
function When({ activity }: { activity: Activity }) {
	const now = Date.now();
	if (activity.occurredAt === null) {
		return <span title={date(activity.createdAt)}>found {ago(activity.createdAt, now)}</span>;
	}
	return <span title={date(activity.occurredAt)}>{ago(activity.occurredAt, now)}</span>;
}

/**
 * What the lead wrote: in the body grey under Xsocial's title, or in ink when it leads the card
 * (`lead`), with no title above it.
 */
const words = cva("text-body-md", {
	variants: {
		lead: {
			true: "text-ink",
			false: "text-body",
		},
	},
});

/** What the lead wrote, three lines until "Show more", in its tone (`words`). */
function Text({ text, lead }: { text: string | null; lead: boolean }) {
	if (text === null) return null;
	return (
		<div className="mt-1.5">
			<Clamped text={text} lines={CLAMPED_LINES} className={words({ lead })} />
		</div>
	);
}

/**
 * What the lead's own post shows besides its text, under it. A comment's or a repost's media
 * are the post it is on, so they go in that post's box (`Target`) instead.
 */
function OwnMedia({ activity }: { activity: Activity }) {
	if (activity.target !== null) return null;
	return <Media media={activity.media} onOpen={() => openPost(activity)} />;
}

/**
 * How the lead's own post is doing, under it. A repost's counts are the original's, so they go
 * in its box (`Target`); a comment has none.
 */
function OwnEngagement({ activity }: { activity: Activity }) {
	if (activity.target !== null) return null;
	return <Engagement engagement={activity.engagement} />;
}

/**
 * The post a comment was made on, or the original of a repost, in one hairline box: headed by
 * its author, with what it says and shows, and how it is doing.
 */
function Target({ activity }: { activity: Activity }) {
	if (activity.target === null) return null;
	return (
		<div className="mt-3 rounded-md border border-hairline p-3">
			<TargetAuthor target={activity.target} />
			<TargetText text={activity.target.text} />
			<Media media={activity.media} onOpen={() => openPost(activity)} />
			<Engagement engagement={activity.engagement} />
		</div>
	);
}

/** Opens the post on LinkedIn (for a comment, the post it is on); a failure toasts. */
function openPost(activity: Activity) {
	toastFailure(api.openLinkedin(postUrl(activity)));
}

/**
 * "[photo] Mahmoud Soliman, MSc's post", or "On a post" when the author is unknown. The photo and
 * the name open the author's page when it is known.
 */
function TargetAuthor({ target }: { target: TargetData }) {
	if (target.author === null) return <p className="text-body-sm text-mute">On a post</p>;
	return (
		<div className="flex items-center gap-2">
			<AuthorLink url={target.authorUrl} hidden>
				<Avatar label={target.author} url={target.authorPicture} size="sm" />
			</AuthorLink>
			<p className="min-w-0 truncate text-body-sm text-mute">
				<AuthorLink url={target.authorUrl}>
					<bdi className="text-label-sm text-ink hover:underline">{target.author}</bdi>
				</AuthorLink>
				's post
			</p>
		</div>
	);
}

/**
 * Opens the author's LinkedIn page; just its content when the page is not known (activities
 * collected before the app stored it may lack one). `hidden` leaves a duplicate of the name, the
 * photo, out of the tab order and screen readers.
 */
function AuthorLink({
	url,
	hidden = false,
	children,
}: {
	/** The author's LinkedIn page; null when not known. */
	url: string | null;
	/** Whether it duplicates another link to the same page (the photo beside the name). */
	hidden?: boolean;
	/** What opens the page: the photo, or the name. */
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
			onClick={() => toastFailure(api.openLinkedin(url))}
		>
			{children}
		</button>
	);
}

/** What the post it is on says, three lines until "Show more"; nothing for one without text. */
function TargetText({ text }: { text: string | null }) {
	if (text === null) return null;
	return (
		<div className="mt-2">
			<Clamped text={text} lines={CLAMPED_LINES} className="text-body-md text-body" />
		</div>
	);
}
