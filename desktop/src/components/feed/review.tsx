import type { CardPage } from "@xsocial/common";
import { EmptyState } from "@xsocial/ui";
import type { ReactNode } from "react";

import {
	type ActivityCard as ActivityCardData,
	api,
	type Importance,
	type Proposal,
	type Schedule,
} from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { CoffeeArt } from "@/components/content/art";
import { ActivityBody } from "@/components/feed/activity";
import { Archive, Delete, Unarchive } from "@/components/feed/archive";
import { Composer } from "@/components/feed/composer";
import { Engaged } from "@/components/feed/engaged";
import type { Shelf } from "@/components/feed/filters";
import { ActivityRow, Inbox, InboxSkeleton } from "@/components/feed/inbox";
import { Settle } from "@/components/feed/settle";
import { Snooze, Wake } from "@/components/feed/snooze";
import { QueuedLine, ScheduleLine } from "@/components/schedules/line";
import { type Item, ItemContext, partOf, useItem, useLeaving } from "@/hooks/optimistic/item";
import { QueueContext, type Queued, useQueued } from "@/hooks/optimistic/queued";
import { usePages } from "@/hooks/pages";

/**
 * What a page of activity cards (`ActivityCard`: To review's, its shelves', a lead's timeline)
 * holds, as topics: each activity, settled, snoozed or archived, its importance and tags
 * ("activities"; "tags" for a tag renamed), found or counted again by a run ("runs"); its lead
 * archived or given to another member, which says "activities" too; its proposal, whose writing
 * brings it into To review ("proposals"); what is scheduled for it ("schedules"); and what was
 * done on it on LinkedIn ("engagements"), with the responses ("activities").
 *
 * Not "leads", though a card shows its lead's name and picture: those change with a run's
 * look-up ("runs") or, rarely, by hand, while every tag the agent puts on a lead says "leads",
 * and tagging 40 leads reloaded To review 40 times.
 */
export const ACTIVITY_CARD_TOPICS: readonly Topic[] = [
	"tags",
	"activities",
	"proposals",
	"schedules",
	"engagements",
	"runs",
];

/**
 * To review, as Linear's Inbox (inbox.tsx): the leads' activities Xsocial has written its
 * suggestion for and the user has not settled, the most important first, then newest, listed on
 * the left; the one open on the right holds all of it: the post or comment, what is scheduled
 * for it, what was done on LinkedIn, and what Xsocial suggests, to compose and schedule, with
 * Snooze and Settled, either of which takes it off the list and opens the next. Loaded a page at
 * a time as it scrolls, and again whenever the app says something changed (hooks/pages.ts).
 * `importance` keeps one level only, a sub-tab's (filters.tsx); another level loads afresh.
 */
export function Review({ importance }: { importance: Importance | null }) {
	const [loaded, more, reload] = usePages(
		/** A page of To review from `from` on, at the level open. */
		async (from) => {
			const page = await api.review(importance, from);
			return { items: page.activities, next: page.next, total: null };
		},
		`review:${importance}`,
		{ id: idOf, topics: ACTIVITY_CARD_TOPICS },
	);

	/** What leaves To review (settled, snoozed, archived) leaves it at once (hooks/optimistic/item.ts). */
	const [cards, itemOf] = useLeaving(loaded, idOf, reload);

	if (cards.state === "loading") return <InboxSkeleton label="Loading what is to review" />;
	if (cards.state === "failed") return <Unavailable what="what is to review" />;
	if (cards.data.items.length === 0) return <Empty importance={importance} />;
	return (
		<Inbox
			label="Activities"
			pages={cards.data}
			onMore={more}
			idOf={idOf}
			row={(card) => <ActivityRow activity={card.activity} />}
			detail={(card) => <ReviewDetail card={card} shelf={null} item={itemOf(idOf(card))} />}
		/>
	);
}

/**
 * To review's Snoozed sub-tab: the activities the user snoozed until tomorrow, in the review's
 * order, each as To review shows it but with Back to To review in the place of Snooze. Each is
 * back in To review on its own once its snooze ends.
 */
export function Snoozed() {
	return (
		<Shelved
			shelf="snoozed"
			load={api.snoozed}
			what="what is snoozed"
			empty={{
				title: "Nothing snoozed",
				text: "Snooze an activity in To review to put it off until tomorrow.",
			}}
		/>
	);
}

/**
 * To review's Archived sub-tab: the activities the user archived, in the review's order, each
 * as To review shows it but with Unarchive and Delete in the place of its other buttons. Each
 * stays until the user unarchives or deletes it.
 */
export function Archived() {
	return (
		<Shelved
			shelf="archived"
			load={api.archived}
			what="what is archived"
			empty={{
				title: "Nothing archived",
				text: "Archive an activity in To review to put it aside, out of the list, for good or until you unarchive it.",
			}}
		/>
	);
}

/** One of To review's shelves as an inbox, loaded a page at a time from `load`. */
function Shelved({
	shelf,
	load,
	what,
	empty,
}: {
	/** The shelf shown: Snoozed or Archived. */
	shelf: Shelf;
	/** Loads a page of the shelf from `from` on (its first for null). */
	load: (from: string | null) => Promise<CardPage>;
	/** What it holds, for a failure and the skeleton: "what is snoozed". */
	what: string;
	/** What it says with nothing on it. */
	empty: {
		/** The empty page's title: "Nothing snoozed". */
		title: string;
		/** Its line under the title, saying how something gets on the shelf. */
		text: string;
	};
}) {
	const [loaded, more, reload] = usePages(
		/** A page of the shelf from `from` on. */
		async (from) => {
			const page = await load(from);
			return { items: page.activities, next: page.next, total: null };
		},
		shelf,
		{ id: idOf, topics: ACTIVITY_CARD_TOPICS },
	);

	/** What leaves the shelf (woken, unarchived, deleted) leaves it at once (hooks/optimistic/item.ts). */
	const [cards, itemOf] = useLeaving(loaded, idOf, reload);

	if (cards.state === "loading") return <InboxSkeleton label={`Loading ${what}`} />;
	if (cards.state === "failed") return <Unavailable what={what} />;
	if (cards.data.items.length === 0) return <Quiet title={empty.title} text={empty.text} />;
	return (
		<Inbox
			label="Activities"
			pages={cards.data}
			onMore={more}
			idOf={idOf}
			row={(card) => <ActivityRow activity={card.activity} />}
			detail={(card) => <ReviewDetail card={card} shelf={shelf} item={itemOf(idOf(card))} />}
		/>
	);
}

/** A card's id in the inbox: its activity's, as each activity has one card. */
function idOf(card: ActivityCardData): string {
	return card.activity.id;
}

/** Nothing waits for review, at any level or at the one open: inbox zero. */
function Empty({ importance }: { importance: Importance | null }) {
	if (importance !== null) {
		return <Quiet title="All caught up" text={`Nothing of ${importance} importance to review.`} />;
	}
	return (
		<Quiet
			title="All caught up"
			text="New activity shows up here once Xsocial has written its suggestion for it, after each run."
		/>
	);
}

/**
 * An empty page, Linear's inbox zero: the coffee on its tile, a title, a line, in the middle of
 * the rest of the panel.
 */
function Quiet({ title, text }: { title: string; text: string }) {
	return <EmptyState art={<CoffeeArt />} title={title} text={text} />;
}

/**
 * The activity open, read top to bottom, each part separated by a hairline:
 *
 *   the post or comment, the bookmark and the LinkedIn icon in its corner
 *   ─ Scheduled: what the app will send, or sent
 *   ─ Done on LinkedIn: what was done, by whom
 *   ─ Xsocial's suggestion, its transcript in its toolbar (advanced setting on), its buttons
 *     pinned at the foot as it scrolls, ending with [🗄] [⏰] [✓], which archive it, snooze it until
 *     tomorrow and settle it; under Snoozed, [↶] in Snooze's place, which puts it back in To
 *     review now; under Archived, [🗄↑] [🗑] alone, which unarchive and delete it
 */
function ReviewDetail({
	card,
	shelf,
	item,
}: {
	/** The activity open, with what is scheduled and done on it, and its proposal. */
	card: ActivityCardData;
	/** The shelf it is listed on: null for To review itself. */
	shelf: Shelf | null;
	/**
	 * What its actions do to it in the list (hooks/optimistic/item.ts): leave it at once, or hold
	 * their change until the list reloads.
	 */
	item: Item;
}) {
	return (
		<ItemContext value={item}>
			<Detail card={card} shelf={shelf} />
		</ItemContext>
	);
}

/**
 * The activity open's parts, top to bottom, as `ReviewDetail` draws them. What its composer
 * schedules shows under Scheduled at once, queued (hooks/optimistic/queued.ts), until the list
 * loads again with the schedules the app made.
 */
function Detail({ card, shelf }: { card: ActivityCardData; shelf: Shelf | null }) {
	const [queued, queue] = useQueued();
	return (
		<QueueContext value={queue}>
			<article className="flex flex-col pb-6">
				<ActivityBody activity={card.activity} />
				<Part>
					<Scheduled schedules={card.schedules} queued={queued} />
				</Part>
				<Part>
					<Engaged engagements={card.engagements} />
				</Part>
				<Suggested proposal={card.proposal} card={card} shelf={shelf} />
			</article>
		</QueueContext>
	);
}

/**
 * A section of the card below a hairline. Each section decides itself whether to render; one
 * that renders nothing leaves the wrapper empty, which `empty:hidden` hides, rule and all.
 */
function Part({ children }: { children: ReactNode }) {
	return <div className="mt-4 border-hairline border-t pt-4 empty:hidden">{children}</div>;
}

/**
 * What Xsocial suggests, to compose the engagement from (composer.tsx). Keyed by when the
 * proposal last changed, so a revision Xsocial makes starts the composer afresh from it.
 */
function Suggested({
	proposal,
	card,
	shelf,
}: {
	/** What Xsocial suggests; null for none. */
	proposal: Proposal | null;
	/** The activity open, for its buttons. */
	card: ActivityCardData;
	/** The shelf it is listed on: null for To review itself. */
	shelf: Shelf | null;
}) {
	if (proposal === null) return null;
	return (
		<Part>
			<Composer
				key={proposal.updatedAt}
				proposal={proposal}
				activity={card.activity}
				more={<Ending card={card} shelf={shelf} />}
				pinned
			/>
		</Part>
	);
}

/**
 * The buttons ending the suggestion's row, by the shelf the card is on:
 *
 * | shelf    | buttons                               |
 * | -------- | ------------------------------------- |
 * | none     | Archive, Snooze, Settled              |
 * | snoozed  | Archive, Back to To review, Settled   |
 * | archived | Unarchive, Delete                     |
 */
function Ending({ card, shelf }: { card: ActivityCardData; shelf: Shelf | null }) {
	if (shelf === "archived") {
		return (
			<div className="flex items-center gap-2">
				<Unarchive activityId={card.activity.id} />
				<Delete activityId={card.activity.id} />
			</div>
		);
	}
	return (
		<div className="flex items-center gap-2">
			<Archive activityId={card.activity.id} />
			<SnoozeControl card={card} snoozed={shelf === "snoozed"} />
			<Settle
				activityId={card.activity.id}
				hint="Takes it off To review: you engaged with it, or chose not to. What is scheduled for it still goes out."
			/>
		</div>
	);
}

/** Snooze until tomorrow; under Snoozed, Back to To review (`Wake`) in its place. */
function SnoozeControl({ card, snoozed }: { card: ActivityCardData; snoozed: boolean }) {
	if (snoozed) return <Wake activityId={card.activity.id} until={card.activity.snoozedUntil} />;
	return <Snooze activityId={card.activity.id} />;
}

/**
 * What the app will send for the activity, or sent, the earliest scheduled first, then what the
 * composer just sent, queued, until the app answers with it. A cancelled one is left out: it never
 * went out and never will. A line's actions act on it alone, the activity staying in the list
 * (`partOf`): one cancelled reads "Cancelled" until the list loads.
 */
function Scheduled({ schedules, queued }: { schedules: Schedule[]; queued: Queued[] }) {
	const item = useItem();
	const shown = schedules.filter((schedule) => schedule.status !== "cancelled");
	if (shown.length === 0 && queued.length === 0) return null;
	return (
		<section className="flex flex-col gap-2">
			<h3 className="font-mono text-eyebrow text-mute uppercase">Scheduled</h3>
			<ItemContext value={partOf(item)}>
				<ul className="flex flex-col gap-2">
					{shown.map((schedule) => (
						<ScheduleLine key={schedule.id} schedule={schedule} />
					))}
					{queued.map((sent) => (
						<QueuedLines key={`queued-${sent.at}`} queued={sent} />
					))}
				</ul>
			</ItemContext>
		</section>
	);
}

/** What one send queued, a line per part. */
function QueuedLines({ queued }: { queued: Queued }) {
	return queued.parts.map((part) => (
		<QueuedLine key={part.part} part={part} sending={queued.sending} />
	));
}
