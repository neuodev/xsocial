import { GrowingText, Tooltip } from "@xsocial/ui";
import type { ReactNode } from "react";

import type { Channel, ContentTag, Publication, PublicationStatus } from "@/api";
import { ChannelPicker } from "@/components/content/drafts/channels";
import { Files } from "@/components/content/drafts/files";
import type { Draft } from "@/components/content/drafts/saving";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { ahead, date } from "@/format";
import type { Loaded } from "@/hooks/command";

// A draft's properties, in a column along the page's right edge, as a blog editor lays out a
// post's: each under its name, small and grey, written where it shows and saved with the draft.
//
//   Status          ● Draft      (● Scheduled, ● Published, as it goes)
//   Goes out        tomorrow     ← while scheduled; the date and time in its tooltip
//
//   Channels
//   (JM) Jane Mock   LinkedIn  ✓
//   (JM) Jane Mock   X         ✓
//
//   Files
//   [▣] team.png  Image
//   📎 Add files
//
//   First comment
//   Add a link, posted under it
//
//   Tags
//   (Hiring) 🏷
//
// The column's line runs the page's height; what is in it stays at the top as a long post or its
// previews scroll by.
export function Properties({
	draft,
	channels,
	tags,
}: {
	draft: Draft;
	channels: Loaded<Channel[]>;
	tags: ContentTag[];
}) {
	const { written } = draft;
	return (
		<aside aria-label="Its properties" className="w-80 shrink-0 border-hairline border-s">
			<div className="sticky top-0 flex flex-col gap-7 px-4 py-6">
				<div className="flex flex-col gap-1">
					<Row name="Status">
						<StatusOf draft={draft} />
					</Row>
					<GoesOut saved={draft.saved} />
				</div>
				<Section name="Channels">
					<ChannelPicker
						channels={channels}
						picked={written.channels}
						onPick={(picked) => draft.write({ channels: picked })}
					/>
				</Section>
				<Section name="Files">
					<Files draft={draft} />
				</Section>
				<Section name="First comment">
					<div className="rounded-sm px-2 py-1.5 focus-within:bg-hairline-soft hover:bg-hairline-soft">
						<GrowingText
							value={written.firstComment}
							onChange={(firstComment) => draft.write({ firstComment })}
							label="First comment"
							placeholder="Add a link, posted under it"
							className="text-body-md text-ink"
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

// Where the post stands, Publora's word in ours, its dot coloured by it: grey while it is
// written, blue while it waits for its time, ink once out, red once failed.
//
//   ● Draft    ● Scheduled    ● Published    ● Failed
function StatusOf({ draft }: { draft: Draft }) {
	const status = statusOf(draft.saved);
	return (
		<span className="flex items-center gap-2 text-body-md text-ink">
			<span aria-hidden="true" className={`size-2 rounded-full ${STATUS_DOTS[status]}`} />
			{STATUS_NAMES[status]}
		</span>
	);
}

// When a scheduled post goes out, under its status, from now (format.ts, `ahead`), the exact
// date and time in its tooltip; nothing for one that isn't scheduled.
//
//   Goes out        tomorrow      ← hovered: Oct 25, 2026, 9:00 AM
function GoesOut({ saved }: { saved: Publication | null }) {
	if (saved === null || saved.status !== "scheduled" || saved.scheduledAt === null) return null;
	const at = saved.scheduledAt;
	return (
		<Row name="Goes out">
			<Tooltip label={date(at)}>
				<time dateTime={new Date(at).toISOString()} className="text-body-md text-ink">
					{ahead(at, Date.now())}
				</time>
			</Tooltip>
		</Row>
	);
}

// A one-line property: its name in a fixed column, its value beside it.
function Row({ name, children }: { name: string; children: ReactNode }) {
	return (
		<div className="flex h-8 items-center gap-2 px-2">
			<span className="w-24 shrink-0 text-body-sm text-mute">{name}</span>
			{children}
		</div>
	);
}

// A post not made yet is a draft too.
function statusOf(saved: Publication | null): PublicationStatus {
	if (saved === null) return "draft";
	return saved.status;
}

const STATUS_NAMES: Record<PublicationStatus, string> = {
	draft: "Draft",
	scheduled: "Scheduled",
	pending: "Going out",
	processing: "Going out",
	published: "Published",
	"partially-published": "Partly published",
	failed: "Failed",
};

const STATUS_DOTS: Record<PublicationStatus, string> = {
	draft: "bg-mute",
	scheduled: "bg-link",
	pending: "bg-link",
	processing: "bg-link",
	published: "bg-ink",
	"partially-published": "bg-warning",
	failed: "bg-error",
};

// One property under its name.
function Section({ name, children }: { name: string; children: ReactNode }) {
	return (
		<section aria-label={name} className="flex flex-col gap-1.5">
			<h3 className="px-2 text-body-sm text-mute">{name}</h3>
			{children}
		</section>
	);
}

// The tags a draft has: a saved one's own; a new one's kept to go in with it, as the org names
// them.
function hasOf(draft: Draft, tags: ContentTag[]): ContentTag[] {
	if (draft.saved !== null) return draft.saved.tags;
	return tags.filter((tag) => draft.tagIds.includes(tag.id));
}
