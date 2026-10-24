import { More, Skeleton } from "@xsocial/ui";
import { Clock } from "lucide-react";
import { useState } from "react";

import { api, type Channel, type Listed } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Composer, type Opening, openSaved } from "@/components/content/drafts/composer";
import { byDay, type Day } from "@/components/content/drafts/draft";
import { DraftRow, goesOutOf } from "@/components/content/drafts/row";
import { count } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";

// Content's Scheduled (docs/content.md, §4.6), as a Linear list view across the panel: what
// waits in the org's Publora to go out, soonest first, under a sticky header for each day, a
// page at a time as it scrolls. A row says when it goes out; it opens on the post's page, which
// reschedules it, takes it back to a draft, or sends it now. Once out, a post leaves this list.
//
//   Content › Scheduled
//   Today  1
//   (J)    Hiring is a team sport.  And most teams play it alone…   📎 1        6:00 PM
//   Tomorrow  2
//   (J)(J) Three things we learned shipping Xsocial                            9:00 AM
//
// It opens on the post's page in the list's place, "Scheduled" in the bar going back.
export function Scheduled() {
	const [opened, setOpened] = useState<Opening | null>(null);
	if (opened !== null) {
		return <Composer key={opened.key} opening={opened} onBack={() => setOpened(null)} />;
	}
	return <List onOpen={(id) => setOpened(openSaved(id))} />;
}

function List({ onOpen }: { onOpen: (id: string) => void }) {
	const [channels] = useCommand(api.channels);
	const [posts, more] = usePages(
		(from) => api.publications("scheduled", from),
		"scheduled",
		(post) => post.id,
	);
	return <Days posts={posts} more={more} channels={loadedChannels(channels)} onOpen={onOpen} />;
}

// The channels to show the posts by: none until they load, or if they failed (their toast says
// why).
function loadedChannels(channels: Loaded<Channel[]>): Channel[] {
	if (channels.state !== "ready") return [];
	return channels.data;
}

// The posts loaded so far, by day, the next page asked for as the list scrolls near its end; its
// shape while the first page loads, or why there is none.
function Days({
	posts,
	more,
	channels,
	onOpen,
}: {
	posts: Loaded<Pages<Listed>>;
	more: (from: string) => void;
	channels: Channel[];
	onOpen: (id: string) => void;
}) {
	if (posts.state === "loading") return <Loading />;
	if (posts.state === "failed") return <Unavailable what="what is scheduled" />;
	if (posts.data.items.length === 0) return <Empty />;
	return (
		<>
			{byDay(posts.data.items, Date.now()).map((day) => (
				<DayGroup key={day.key} day={day} channels={channels} onOpen={onOpen} />
			))}
			<More next={posts.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</>
	);
}

// One day's posts under their header, Linear's group row, which stays at the top as they scroll
// under it: the day, and how many go out on it.
//
//   Tomorrow  2
function DayGroup({
	day,
	channels,
	onOpen,
}: {
	day: Day;
	channels: Channel[];
	onOpen: (id: string) => void;
}) {
	return (
		<section aria-label={day.label}>
			<h2 className="sticky top-0 z-10 flex h-9 items-center gap-2 border-hairline border-b bg-hairline-soft px-6">
				<span className="text-label-sm text-ink">{day.label}</span>
				<span className="text-body-sm text-mute tabular-nums">{count(day.items.length)}</span>
			</h2>
			<ul className="divide-y divide-hairline border-hairline border-b">
				{day.items.map((post) => (
					<DraftRow
						key={post.id}
						draft={post}
						channels={channels}
						moment={goesOutOf(post)}
						onOpen={() => onOpen(post.id)}
					/>
				))}
			</ul>
		</section>
	);
}

// Nothing scheduled, quietly: how something gets here.
//
//          🕒
//     Nothing scheduled
//   Schedule a draft from its page…
function Empty() {
	return (
		<div className="flex flex-col items-center gap-1 px-6 py-14 text-center">
			<Clock aria-hidden="true" className="mb-2 size-5 text-faint" />
			<p className="text-label-sm text-ink">Nothing scheduled</p>
			<p className="max-w-sm text-body-sm text-mute">
				Schedule a draft from its page, or ask the agent to, and it waits here until it goes out.
			</p>
		</div>
	);
}

// A day's shape while it loads: its header, then a few rows.
function Loading() {
	return (
		<div className="flex flex-col">
			<span className="sr-only">Loading what is scheduled</span>
			<div className="flex h-9 items-center border-hairline border-b bg-hairline-soft px-6">
				<Skeleton className="h-3.5 w-20" />
			</div>
			<div className="divide-y divide-hairline">
				<RowSkeleton />
				<RowSkeleton />
				<RowSkeleton />
			</div>
		</div>
	);
}

function RowSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 px-6">
			<Skeleton className="size-6 rounded-full" />
			<Skeleton className="h-4 w-1/3" />
			<Skeleton className="h-4 w-1/4" />
			<Skeleton className="ms-auto h-4 w-14" />
		</div>
	);
}
