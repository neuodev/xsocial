import { Avatar, Clamped, Page, Pill, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { type Activity, api, type ScheduleCard, type ScheduleStatus, type Status } from "@/api";
import { More } from "@/components/common/more";
import { Unavailable } from "@/components/common/unavailable";
import { ScheduleLine } from "@/components/schedules/line";
import { leadLabel } from "@/format";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";

// The views of the screen, and which schedules each lists. A cancelled schedule is in none: it
// never went out, and never will.
type View = "queue" | "published" | "failed";

const VIEWS: Record<View, { label: string; statuses: ScheduleStatus[]; empty: string }> = {
	queue: {
		label: "Queue",
		statuses: ["scheduled", "sending"],
		empty: "Nothing waits to go out. What you approve is queued here, paced through the day.",
	},
	published: {
		label: "Published",
		statuses: ["done"],
		empty: "Nothing published through Xsocial yet.",
	},
	failed: { label: "Failed", statuses: ["failed"], empty: "Nothing failed." },
};

const ORDER: View[] = ["queue", "published", "failed"];

// The Schedules screen: what Xsocial sends on LinkedIn through Publora for the user, one
// reaction, repost or comment at a time, each with the activity it engages with. The Queue, soonest
// due first, what was Published and what Failed, latest first, picked with pills; Queue and
// Failed say how many they hold. Each loads a page at a time as it scrolls (hooks/pages.ts).
export function Schedules({ status }: { status: Loaded<Status> }) {
	const [view, setView] = useState<View>("queue");
	const [cards, more] = usePages(
		async (from) => {
			const page = await api.schedules(VIEWS[view].statuses, from);
			return { items: page.schedules, next: page.next, total: null };
		},
		view,
		(card) => card.schedule.id,
	);
	return (
		<Page eyebrow="Sent through Publora, paced" title="Schedules">
			<div className="flex flex-wrap gap-2">
				{ORDER.map((item) => (
					<Pill
						key={item}
						label={VIEWS[item].label}
						active={item === view}
						count={countOf(item, status)}
						onClick={() => setView(item)}
					/>
				))}
			</div>
			<List cards={cards} empty={VIEWS[view].empty} onMore={more} />
		</Page>
	);
}

// How many schedules a pill holds, for the ones the app's status counts; none while it loads.
//
// | view        | app status                  | count     |
// | ----------- | --------------------------- | --------- |
// | `queue`     | `{ queued: 3, failed: 1 }`  | 3         |
// | `failed`    | `{ queued: 3, failed: 1 }`  | 1         |
// | `published` | any                         | undefined |
function countOf(view: View, status: Loaded<Status>): number | undefined {
	if (status.state !== "ready") return undefined;
	if (view === "queue") return status.data.queued;
	if (view === "failed") return status.data.failed;
	return undefined;
}

function List({
	cards,
	empty,
	onMore,
}: {
	cards: Loaded<Pages<ScheduleCard>>;
	empty: string;
	onMore: (from: string) => void;
}) {
	if (cards.state === "loading") return <ListSkeleton />;
	if (cards.state === "failed") return <Unavailable what="the schedules" />;
	if (cards.data.items.length === 0) {
		return <p className="py-8 text-center text-body-md text-mute">{empty}</p>;
	}
	return (
		<div className="flex flex-col gap-3">
			<ul className="flex flex-col gap-3">
				{cards.data.items.map((card) => (
					<Scheduled key={card.schedule.id} card={card} />
				))}
			</ul>
			<More next={cards.data.next} onMore={onMore}>
				<ListSkeleton />
			</More>
		</div>
	);
}

// One schedule on its card: whose activity it engages with and what that says, in a line, then
// what it sends and where it stands (line.tsx).
function Scheduled({ card }: { card: ScheduleCard }) {
	return (
		<li className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4 shadow-whisper">
			<On activity={card.activity} />
			<ul>
				<ScheduleLine schedule={card.schedule} />
			</ul>
		</li>
	);
}

// The lead and the start of their post or comment, quieter, so what is sent stands out below.
function On({ activity }: { activity: Activity | null }) {
	if (activity === null) return <p className="text-body-sm text-mute">The post is gone.</p>;
	const name = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	return (
		<div className="flex items-start gap-3">
			<Avatar label={name} url={activity.leadPicture} size="md" />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<p className="truncate text-label-sm text-ink">
					<bdi>{name}</bdi>
				</p>
				<Said activity={activity} />
			</div>
		</div>
	);
}

function Said({ activity }: { activity: Activity }) {
	const text = said(activity);
	if (text === null) return null;
	return <Clamped text={text} lines={3} className="text-body-sm text-mute" />;
}

// What the lead wrote, or, for a repost or an image alone, the post it was on; null when neither
// has words.
//
// | activity                                  | said                 |
// | ----------------------------------------- | -------------------- |
// | a post "We're hiring!"                    | `We're hiring!`      |
// | a repost of "Big news", no text of its own | `Big news`           |
// | an image alone                            | null                 |
function said(activity: Activity): string | null {
	if (activity.text !== null) return activity.text;
	if (activity.target === null) return null;
	return activity.target.text;
}

function ListSkeleton() {
	return (
		<div className="flex flex-col gap-3">
			<Skeleton className="h-24 w-full rounded-md" label="Loading the schedules" />
			<Skeleton className="h-24 w-full rounded-md" />
		</div>
	);
}
