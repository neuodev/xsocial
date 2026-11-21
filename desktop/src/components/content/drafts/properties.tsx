import { TextEditor, Tooltip } from "@xsocial/ui";
import { cva } from "class-variance-authority";
import type { ReactNode } from "react";

import type { Channel, ContentTag, Publication, PublicationStatus } from "@/api";
import { ChannelPicker, loadedChannels } from "@/components/content/drafts/channels";
import { Files } from "@/components/content/drafts/files";
import { type Live, sharedOf } from "@/components/content/drafts/live";
import { ChannelResults } from "@/components/content/drafts/results";
import type { Draft } from "@/components/content/drafts/saving";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { ago, ahead, date } from "@/format";
import type { Loaded } from "@/hooks/command";
import type { Uploading } from "@/hooks/optimistic/uploads";

/**
 * A draft's properties, in a column along the page's right edge, as a blog editor lays out a
 * post's: each under its name, small and grey, written where it shows and saved with the draft.
 *
 *   Status          ● Draft      (● Scheduled, ● Published, as it goes)
 *   Goes out        tomorrow     ← while scheduled; the date and time in its tooltip
 *
 *   Channels
 *   (JM) Jane Mock   LinkedIn  ✓
 *   (JM) Jane Mock   X         ✓
 *
 *   Files
 *   [▣] team.png  Image
 *   📎 Add files
 *
 *   First comment
 *   Add a link, posted under it
 *
 *   Tags
 *   (Hiring) 🏷
 *
 * The column's line runs the page's height; what is in it stays at the top as a long post or its
 * previews scroll by.
 */
export function Properties({
	draft,
	uploading,
	channels,
	tags,
	live,
	pick,
}: {
	draft: Draft;
	/** Its files on their way, shown under its own in Files. */
	uploading: Uploading;
	channels: Loaded<Channel[]>;
	tags: ContentTag[];
	/**
	 * The draft's room when it is written live (live.ts): its first comment is shared, and its
	 * channels are picked in the room (`pick`), which tells the draft back.
	 */
	live: Live | null;
	pick: (picked: string[]) => void;
}) {
	return (
		<aside aria-label="Its properties" className="w-80 shrink-0 border-hairline border-s">
			<div className="sticky top-0 flex flex-col gap-7 px-4 py-6">
				<div className="flex flex-col gap-1">
					<Row name="Status">
						<StatusOf saved={draft.saved} />
					</Row>
					<GoesOut saved={draft.saved} />
				</div>
				<Section name="Channels">
					<ChannelPicker channels={channels} picked={draft.written.channels} onPick={pick} />
				</Section>
				<Section name="Files">
					<Files draft={draft} uploading={uploading} />
				</Section>
				<Section name="First comment">
					<div className="rounded-sm px-2 py-1.5 focus-within:bg-hairline-soft hover:bg-hairline-soft">
						<TextEditor
							value={draft.written.firstComment}
							onChange={(firstComment) => draft.write({ firstComment })}
							label="First comment"
							placeholder="Add a link, posted under it"
							format="post"
							className="text-body-md text-ink"
							shared={sharedOf(live, "firstComment")}
						/>
					</div>
				</Section>
				<Section name="Tags">
					<div className="flex flex-wrap items-center gap-1.5 px-2">
						{hasOf(draft, tags).map((tag) => (
							<TagLabel key={tag.id} tag={tag} />
						))}
						<TagMenu has={hasOf(draft, tags)} tags={tags} onTag={draft.tag} size="sm" />
					</div>
				</Section>
			</div>
		</aside>
	);
}

/**
 * A sent post's properties, the same column read-only: it went out (or is going out, or
 * failed), and Publora takes no change to it. Where it stands and when it went out, how it did on
 * each channel, its first comment and its tags.
 *
 *   Status          ● Published
 *   Went out        2 days ago   ← hovered: Oct 22, 2026, 9:00 AM
 *
 *   Results
 *   (JM) Jane Mock  LinkedIn                       ↗
 *        1,240 impressions · 800 reached · 36 reactions
 *
 *   First comment
 *   The guide: https://acme.com
 *
 *   Tags
 *   (Hiring)
 */
export function SentProperties({
	publication,
	channels,
}: {
	publication: Publication;
	channels: Loaded<Channel[]>;
}) {
	return (
		<aside aria-label="Its properties" className="w-80 shrink-0 border-hairline border-s">
			<div className="sticky top-0 flex flex-col gap-7 px-4 py-6">
				<div className="flex flex-col gap-1">
					<Row name="Status">
						<StatusOf saved={publication} />
					</Row>
					<WentOut publication={publication} />
				</div>
				<Results publication={publication} channels={channels} />
				<FirstComment text={publication.firstComment} />
				<SentTags tags={publication.tags} />
			</div>
		</aside>
	);
}

/**
 * When a sent post went out, from now ("2 days ago"), the exact date and time in its tooltip;
 * nothing for one Publora gave no time.
 */
function WentOut({ publication }: { publication: Publication }) {
	const wentOutAt = publication.scheduledAt;
	if (wentOutAt === null) return null;
	return (
		<Row name="Went out">
			<Tooltip label={date(wentOutAt)}>
				<time dateTime={new Date(wentOutAt).toISOString()} className="text-body-md text-ink">
					{ago(wentOutAt, Date.now())}
				</time>
			</Tooltip>
		</Row>
	);
}

/** A sent post's first comment, as written; nothing for none. */
function FirstComment({ text }: { text: string | null }) {
	if (text === null) return null;
	return (
		<Section name="First comment">
			<p dir="auto" className="whitespace-pre-wrap px-2 text-body-md text-ink">
				{text}
			</p>
		</Section>
	);
}

/** A sent post's tags; nothing for none. */
function SentTags({ tags }: { tags: ContentTag[] }) {
	if (tags.length === 0) return null;
	return (
		<Section name="Tags">
			<div className="flex flex-wrap items-center gap-1.5 px-2">
				{tags.map((tag) => (
					<TagLabel key={tag.id} tag={tag} />
				))}
			</div>
		</Section>
	);
}

/**
 * Where the post stands, Publora's word in ours, its dot coloured by it (`statusDot`).
 *
 *   ● Draft    ● Scheduled    ● Published    ● Failed
 */
function StatusOf({ saved }: { saved: Publication | null }) {
	const status = statusOf(saved);
	return (
		<span className="flex items-center gap-2 text-body-md text-ink">
			<span aria-hidden="true" className={statusDot({ status })} />
			{NAME_BY_STATUS[status]}
		</span>
	);
}

/**
 * When a scheduled post goes out, under its status, from now (format.ts, `ahead`), the exact
 * date and time in its tooltip; nothing for one that isn't scheduled.
 *
 *   Goes out        tomorrow      ← hovered: Oct 25, 2026, 9:00 AM
 */
function GoesOut({ saved }: { saved: Publication | null }) {
	if (saved === null || saved.status !== "scheduled" || saved.scheduledAt === null) return null;
	const goesOutAt = saved.scheduledAt;
	return (
		<Row name="Goes out">
			<Tooltip label={date(goesOutAt)}>
				<time dateTime={new Date(goesOutAt).toISOString()} className="text-body-md text-ink">
					{ahead(goesOutAt, Date.now())}
				</time>
			</Tooltip>
		</Row>
	);
}

/**
 * How a post that went out did, channel by channel, each linked (results.tsx); nothing before
 * it is out on any (going out, or failed).
 */
function Results({
	publication,
	channels,
}: {
	publication: Publication;
	channels: Loaded<Channel[]>;
}) {
	if (!OUT_STATUSES.includes(publication.status)) return null;
	return (
		<Section name="Results">
			<ChannelResults id={publication.id} channels={loadedChannels(channels)} />
		</Section>
	);
}

/** Where a post stands once it is out on at least one channel. */
const OUT_STATUSES: PublicationStatus[] = ["published", "partially-published"];

/** A one-line property: its name in a fixed column, its value beside it. */
function Row({ name, children }: { name: string; children: ReactNode }) {
	return (
		<div className="flex h-8 items-center gap-2 px-2">
			<span className="w-24 shrink-0 text-body-sm text-mute">{name}</span>
			{children}
		</div>
	);
}

/** Where a post stands; one not made yet is a draft too. */
function statusOf(saved: Publication | null): PublicationStatus {
	if (saved === null) return "draft";
	return saved.status;
}

/** Each status in words, as the column shows it: Publora's "pending" reads "Going out". */
const NAME_BY_STATUS: Record<PublicationStatus, string> = {
	draft: "Draft",
	scheduled: "Scheduled",
	pending: "Going out",
	processing: "Going out",
	published: "Published",
	"partially-published": "Partly published",
	failed: "Failed",
};

/**
 * A status's dot, coloured by it: grey while it is written, blue while it waits for its time or
 * goes out, ink once out, amber once partly out, red once failed.
 */
const statusDot = cva("size-2 rounded-full", {
	variants: {
		status: {
			draft: "bg-mute",
			scheduled: "bg-link",
			pending: "bg-link",
			processing: "bg-link",
			published: "bg-ink",
			"partially-published": "bg-warning",
			failed: "bg-error",
		},
	},
});

/** One property under its name. */
function Section({ name, children }: { name: string; children: ReactNode }) {
	return (
		<section aria-label={name} className="flex flex-col gap-1.5">
			<h3 className="px-2 text-body-sm text-mute">{name}</h3>
			{children}
		</section>
	);
}

/**
 * The tags a draft has: a saved one's own; a new one's kept to go in with it, as the org names
 * them.
 */
function hasOf(draft: Draft, tags: ContentTag[]): ContentTag[] {
	if (draft.saved !== null) return draft.saved.tags;
	return tags.filter((tag) => draft.tagIds.includes(tag.id));
}
