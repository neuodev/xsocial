import { EmptyState, REACTION_LOOKS } from "@xsocial/ui";

import { type Activity, api, type ScheduleCard, type ScheduleStatus } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { ClockArt } from "@/components/content/art";
import { ActivityBody, action } from "@/components/feed/activity";
import { Inbox, InboxSkeleton, RowLead, wordsOf } from "@/components/feed/inbox";
import type { ScheduleView } from "@/components/navigation";
import { PartIcon, ScheduleLine, when } from "@/components/schedules/line";
import { ago, ahead, date } from "@/format";
import { type Item, ItemContext, useLeaving } from "@/hooks/optimistic/item";
import { usePages } from "@/hooks/pages";

// The views of the screen, which schedules each lists, and what each says with none, under the
// clock on its tile. A cancelled schedule is in none: it never went out, and never will.
const VIEWS: Record<
	ScheduleView,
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

// Leads › Schedules: what Xsocial sends on LinkedIn through Publora for the user, one reaction,
// repost or comment at a time, each with the activity it engages with. Its views, tabs in the
// panel's bar with their counts (navigation.ts, tabs.tsx): the Queue, soonest due first,
// what was Published and what Failed, latest first. Laid out as To review is, Linear's Inbox
// (feed/inbox.tsx): the schedules listed on the left, a page at a time as it scrolls
// (hooks/pages.ts), the one open on the right, its activity read in full above what is sent.
//
//   (AG) Ammar G…  11 days ago │ (AG) Ammar Ghazali · Posted · 11 days ago
//   💬 Comment · Posted        │ the post, as To review shows it
//   ربنا يسهل له ويرزقه…        │ ─ SCHEDULED
//   ───────────────────────────│ 💬 ربنا يسهل له ويرزقه…   Published 11 days ago
//
// A page with none shows Linear's empty state, the clock on its tile, in the middle of the panel.
export function Schedules({ view }: { view: ScheduleView }) {
	const [loaded, more, reload] = usePages(
		async (from) => {
			const page = await api.schedules(VIEWS[view].statuses, from);
			return { items: page.schedules, next: page.next, total: null };
		},
		view,
		idOf,
	);
	// What leaves the page (cancelled off the Queue, retried off Failed) leaves it at once.
	const [cards, itemOf] = useLeaving(loaded, idOf, reload);
	if (cards.state === "loading") return <InboxSkeleton label="Loading the schedules" />;
	if (cards.state === "failed") return <Unavailable what="the schedules" />;
	if (cards.data.items.length === 0) {
		const { empty } = VIEWS[view];
		return <EmptyState art={<ClockArt />} title={empty.title} text={empty.text} />;
	}
	return (
		<div className="flex h-full flex-col">
			<Inbox
				label="Schedules"
				pages={cards.data}
				onMore={more}
				idOf={idOf}
				row={(card) => <Row card={card} />}
				detail={(card) => <Detail card={card} item={itemOf(idOf(card))} />}
			/>
		</div>
	);
}

// A card's id in the list: its schedule's, as an activity can have several (a reaction and a
// comment).
function idOf(card: ScheduleCard): string {
	return card.schedule.id;
}

// One schedule in the list, in three lines, as To review's rows: the lead and when it is due or
// went out; what it sends and what the lead did; the words it sends, else the post's.
//
//   (AG) Ammar Ghazali        11 days ago
//   💬 Comment · Posted
//   ربنا يسهل له ويرزقه بالأحسن…
function Row({ card }: { card: ScheduleCard }) {
	const { schedule, activity } = card;
	if (activity === null) return <Gone />;
	return (
		<>
			<RowLead activity={activity} aside={<Moment card={card} />} />
			<span className="flex items-center gap-1.5 text-body-sm text-mute">
				<PartIcon schedule={schedule} className="size-3" />
				{part(card)} · {action(activity)}
			</span>
			<span dir="auto" className="truncate text-body-sm text-body">
				{sent(card, activity)}
			</span>
		</>
	);
}

// A row for a schedule whose activity is gone, which the app never deletes, so all but never.
function Gone() {
	return <span className="text-body-sm text-mute">The post is gone.</span>;
}

// When it is due while it waits ("in 12 min.", "now" once sending), when it went out or failed
// after ("11 days ago"); the exact time on hover.
function Moment({ card }: { card: ScheduleCard }) {
	const { schedule } = card;
	const now = Date.now();
	return (
		<span className="shrink-0 text-body-sm text-faint" title={date(when(schedule))}>
			{moment(card, now)}
		</span>
	);
}

function moment({ schedule }: ScheduleCard, now: number): string {
	if (schedule.status === "scheduled" || schedule.status === "sending") {
		return ahead(schedule.dueAt, now);
	}
	return ago(schedule.updatedAt, now);
}

// What it sends, in a word: "Comment", "Repost", or the reaction's name ("Like").
function part({ schedule }: ScheduleCard): string {
	if (schedule.part === "reaction") return REACTION_LOOKS[schedule.reaction].label;
	if (schedule.part === "repost") return "Repost";
	return "Comment";
}

// The words on its row: a comment's own, else what the post says (inbox.tsx's wordsOf).
//
// | part     | activity says  | sent           |
// | -------- | -------------- | -------------- |
// | comment  | "Big news"     | the comment    |
// | reaction | "Big news"     | Big news       |
// | repost   | a photo alone  | ""             |
function sent({ schedule }: ScheduleCard, activity: Activity): string {
	if (schedule.part === "comment") return wordsOf({ text: schedule.text, target: null });
	return wordsOf(activity);
}

// The schedule open, read top to bottom as To review's: the activity it engages with, as To
// review shows it, then below a hairline what is sent, where it stands and what can still be done
// with it (line.tsx: Cancel while it waits, Retry once it failed), each taking it off the page's
// list at once (`item`, hooks/optimistic/item.ts).
function Detail({ card, item }: { card: ScheduleCard; item: Item }) {
	return (
		<ItemContext value={item}>
			<Opened card={card} />
		</ItemContext>
	);
}

function Opened({ card }: { card: ScheduleCard }) {
	return (
		<article className="flex flex-col pb-6">
			<Subject activity={card.activity} />
			<section className="mt-5 flex flex-col gap-2 border-hairline border-t pt-5">
				<h3 className="font-mono text-eyebrow text-mute uppercase">Scheduled</h3>
				<ul className="flex flex-col gap-2">
					<ScheduleLine schedule={card.schedule} />
				</ul>
			</section>
		</article>
	);
}

function Subject({ activity }: { activity: Activity | null }) {
	if (activity === null) return <p className="text-body-sm text-mute">The post is gone.</p>;
	return <ActivityBody activity={activity} />;
}
