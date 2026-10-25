import { Avatar, Clamped, EmptyState, More, Page, Skeleton } from "@xsocial/ui";

import { type Activity, api, type ScheduleCard, type ScheduleStatus } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { ClockArt } from "@/components/content/art";
import type { SchedulePage } from "@/components/navigation";
import { ScheduleLine } from "@/components/schedules/line";
import { leadLabel } from "@/format";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";

// The pages of the screen, which schedules each lists, and what each says with none, under the
// clock on its tile. A cancelled schedule is in none: it never went out, and never will.
const VIEWS: Record<
	SchedulePage,
	{ statuses: ScheduleStatus[]; empty: { title: string; text: string } }
> = {
	queue: {
		statuses: ["scheduled", "sending"],
		empty: {
			title: "Nothing in the queue",
			text: "What you approve is queued here, paced through the day, and sent on LinkedIn through Publora.",
		},
	},
	published: {
		statuses: ["done"],
		empty: {
			title: "Nothing published yet",
			text: "The reactions, reposts and comments Xsocial sent on LinkedIn for you show here once they are out.",
		},
	},
	failed: {
		statuses: ["failed"],
		empty: {
			title: "Nothing failed",
			text: "A reaction, repost or comment that couldn't go out shows here, with why, to retry.",
		},
	},
};

// The Schedules screen: what Xsocial sends on LinkedIn through Publora for the user, one
// reaction, repost or comment at a time, each with the activity it engages with. Its pages,
// nested under it in the sidebar with their counts (navigation.ts): the Queue, soonest due first,
// what was Published and what Failed, latest first. Each loads a page at a time as it scrolls
// (hooks/pages.ts). A page with none shows Linear's empty state, the clock on its tile, in the
// middle of the panel.
export function Schedules({ page: view }: { page: SchedulePage }) {
	const [cards, more] = usePages(
		async (from) => {
			const page = await api.schedules(VIEWS[view].statuses, from);
			return { items: page.schedules, next: page.next, total: null };
		},
		view,
		(card) => card.schedule.id,
	);
	const { empty } = VIEWS[view];
	if (cards.state === "ready" && cards.data.items.length === 0) {
		return <EmptyState art={<ClockArt />} title={empty.title} text={empty.text} />;
	}
	return (
		<Page>
			<List cards={cards} onMore={more} />
		</Page>
	);
}

function List({
	cards,
	onMore,
}: {
	cards: Loaded<Pages<ScheduleCard>>;
	onMore: (from: string) => void;
}) {
	if (cards.state === "loading") return <ListSkeleton />;
	if (cards.state === "failed") return <Unavailable what="the schedules" />;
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
