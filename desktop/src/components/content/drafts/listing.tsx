import { More, Skeleton } from "@xsocial/ui";
import type { ReactNode } from "react";

import type { Channel, Listed } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { byDay, type Day } from "@/components/content/drafts/draft";
import { DraftRow, type Moment } from "@/components/content/drafts/row";
import { count } from "@/format";
import type { Loaded } from "@/hooks/command";
import type { Pages } from "@/hooks/pages";

// A list of posts by the day they go or went out, Linear's list view with its groups: each day
// under a header that stays at the top as its rows scroll under it, in the order given (Scheduled
// the soonest first, Published the latest first), the next page asked for as the list scrolls
// near its end. Its shape while the first page loads, or why there is none.
//
//   Yesterday  2
//   (J)    Hiring is a team sport.  And most teams play it alone…   👁 1.2K ♡ 36   6:00 PM
//   (J)(J) Three things we learned shipping Xsocial                 👁 840  ♡ 12   9:00 AM
export function Listing({
	posts,
	more,
	channels,
	moment,
	figures,
	empty,
	what,
	onOpen,
}: {
	posts: Loaded<Pages<Listed>>;
	more: (from: string) => void;
	// The org's channels, to show the posts by; none while they load.
	channels: Channel[];
	// Each row's moment at its end.
	moment: (post: Listed) => Moment;
	// What each row shows before its moment; nothing when not given.
	figures?: (post: Listed) => ReactNode;
	// What shows when there are no posts.
	empty: ReactNode;
	// What the list is, for "Loading what is scheduled" and why it can't show: "what is scheduled".
	what: string;
	onOpen: (id: string) => void;
}) {
	if (posts.state === "loading") return <Loading what={what} />;
	if (posts.state === "failed") return <Unavailable what={what} />;
	if (posts.data.items.length === 0) return empty;
	return (
		<>
			{byDay(posts.data.items, Date.now()).map((day) => (
				<DayGroup
					key={day.key}
					day={day}
					channels={channels}
					moment={moment}
					figures={figures}
					onOpen={onOpen}
				/>
			))}
			<More next={posts.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</>
	);
}

// One day's posts under their header: the day, and how many go or went out on it.
//
//   Tomorrow  2
function DayGroup({
	day,
	channels,
	moment,
	figures,
	onOpen,
}: {
	day: Day;
	channels: Channel[];
	moment: (post: Listed) => Moment;
	figures: ((post: Listed) => ReactNode) | undefined;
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
						moment={moment(post)}
						figures={figures?.(post)}
						onOpen={() => onOpen(post.id)}
					/>
				))}
			</ul>
		</section>
	);
}

// A day's shape while it loads: its header, then a few rows.
function Loading({ what }: { what: string }) {
	return (
		<div className="flex flex-col">
			<span className="sr-only">Loading {what}</span>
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
