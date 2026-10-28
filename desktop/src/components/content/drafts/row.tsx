import { Avatar } from "@xsocial/ui";
import { Lightbulb, Paperclip } from "lucide-react";
import type { ReactNode } from "react";

import type { Channel, Listed } from "@/api";
import { connectionName } from "@/components/common/connection";
import { Viewers } from "@/components/common/viewers";
import { linesOf } from "@/components/content/drafts/draft";
import { TagLabel } from "@/components/content/tags";
import { clock, date, shortDate } from "@/format";

// How many channels' pictures a row shows before "+2".
const SHOWN_CHANNELS = 3;

// One draft in the list, Linear-style: one dense line across the panel, opened in the composer
// with a click.
//
//   (J)(J)  Hiring is a team sport.  And most teams play it alone…  💡 📎 2  (Hiring)   Oct 24
//
// Where it goes (its channels' pictures, overlapping, "+2" past three), its first line then the
// rest in grey, a bulb when it was drafted from an idea, how many files it carries, its tags,
// what a list adds (`figures`: how a published one did), and its moment: for a draft, the day it
// was last changed ("Oct 24"); for one scheduled or out, the time it goes or went out
// ("9:00 AM"), under its day's header.
export function DraftRow({
	draft,
	channels,
	moment,
	figures,
	onOpen,
}: {
	draft: Listed;
	// The org's channels, to show the draft's by; none while they load.
	channels: Channel[];
	// The moment at its end: when, what it shows, and what it is, on hover.
	moment: Moment;
	// What shows before the moment, for the list it is in; nothing when not given.
	figures?: ReactNode;
	onOpen: () => void;
}) {
	const { title, rest } = linesOf(draft.content);
	return (
		<li>
			<button
				type="button"
				onClick={onOpen}
				className="flex h-11 w-full cursor-pointer items-center gap-3 px-6 text-start text-body-md transition-colors hover:bg-hairline-soft focus-visible:bg-hairline-soft focus-visible:outline-none"
			>
				<Channels ids={draft.channels} channels={channels} />
				<span className="flex min-w-0 flex-1 items-baseline gap-2">
					<Title title={title} />
					<span dir="auto" className="min-w-0 truncate text-mute">
						{rest}
					</span>
				</span>
				<span className="flex shrink-0 items-center gap-2 text-faint">
					<Viewers item={{ kind: "publication", id: draft.id }} size="xs" />
					<FromIdea draft={draft} />
					<FileCount count={draft.media} />
					{draft.tags.map((tag) => (
						<TagLabel key={tag.id} tag={tag} />
					))}
				</span>
				{figures}
				<time
					dateTime={new Date(moment.at).toISOString()}
					title={moment.title}
					className="w-16 shrink-0 text-end text-body-sm text-faint tabular-nums"
				>
					{moment.says}
				</time>
			</button>
		</li>
	);
}

// A row's moment: when, what the row shows of it, and what it is, in full, on hover.
export type Moment = { at: number; says: string; title: string };

// A draft's moment: the day it was last changed. "Oct 24"; on hover, "Last changed Oct 24, 2026,
// 3:20 PM".
export function changedOf(draft: Listed): Moment {
	return {
		at: draft.updatedAt,
		says: shortDate(draft.updatedAt),
		title: `Last changed ${date(draft.updatedAt)}`,
	};
}

// A scheduled post's moment: the time it goes out, "9:00 AM"; on hover, "Goes out Oct 27, 2026,
// 9:00 AM". A draft with no time shows when it last changed instead.
export function goesOutOf(draft: Listed): Moment {
	if (draft.scheduledAt === null) return changedOf(draft);
	return {
		at: draft.scheduledAt,
		says: clock(draft.scheduledAt),
		title: `Goes out ${date(draft.scheduledAt)}`,
	};
}

// A published post's moment: the time it went out, "9:00 AM"; on hover, "Went out Oct 24, 2026,
// 9:00 AM". One Publora gave no time shows when it last changed instead.
export function wentOutOf(post: Listed): Moment {
	if (post.scheduledAt === null) return changedOf(post);
	return {
		at: post.scheduledAt,
		says: clock(post.scheduledAt),
		title: `Went out ${date(post.scheduledAt)}`,
	};
}

// Its first line, in ink; "Empty draft", faint, for one with no words yet.
function Title({ title }: { title: string }) {
	if (title === "") return <span className="shrink-0 text-faint">Empty draft</span>;
	return (
		<span dir="auto" className="max-w-[60%] shrink-0 truncate text-ink">
			{title}
		</span>
	);
}

// Its channels' pictures, overlapping, each ringed in the canvas so they read apart; "+2" for
// those past the first three. A channel since removed from Publora shows its initials.
function Channels({ ids, channels }: { ids: string[]; channels: Channel[] }) {
	const past = ids.length - SHOWN_CHANNELS;
	return (
		<span className="flex w-20 shrink-0 items-center">
			<span className="flex -space-x-1.5">
				{ids.slice(0, SHOWN_CHANNELS).map((id) => (
					<ChannelPicture key={id} id={id} channels={channels} />
				))}
			</span>
			<Past count={past} />
		</span>
	);
}

function ChannelPicture({ id, channels }: { id: string; channels: Channel[] }) {
	const channel = channels.find((each) => each.platformId === id);
	if (channel === undefined) {
		return (
			<span className="rounded-full ring-2 ring-canvas">
				<Avatar label={id} url={null} size="sm" />
			</span>
		);
	}
	return (
		<span title={connectionName(channel)} className="rounded-full ring-2 ring-canvas">
			<Avatar label={connectionName(channel)} url={channel.profileImageUrl} size="sm" />
		</span>
	);
}

// "+2", for the channels past those shown; nothing when all show.
function Past({ count }: { count: number }) {
	if (count <= 0) return null;
	return <span className="ms-1 text-body-sm text-faint tabular-nums">+{count}</span>;
}

// A bulb, for a draft written from an idea.
function FromIdea({ draft }: { draft: Listed }) {
	if (draft.ideaId === null) return null;
	return <Lightbulb role="img" aria-label="From an idea" className="size-3.5 shrink-0" />;
}

// A paperclip and how many files it carries; nothing for none.
function FileCount({ count }: { count: number }) {
	if (count === 0) return null;
	return (
		<span className="flex items-center gap-1 text-body-sm tabular-nums">
			<Paperclip aria-label="Files" role="img" className="size-3.5 shrink-0" />
			{count}
		</span>
	);
}
