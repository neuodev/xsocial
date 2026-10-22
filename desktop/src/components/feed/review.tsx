import { More, Skeleton } from "@xsocial/ui";
import type { ReactNode } from "react";

import {
	type ActivityCard as ActivityCardData,
	api,
	type Importance,
	type Proposal,
	type Schedule,
} from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { ActivityCard } from "@/components/feed/activity";
import { Composer } from "@/components/feed/composer";
import { Engaged } from "@/components/feed/engaged";
import { Settle } from "@/components/feed/settle";
import { Snooze, Wake } from "@/components/feed/snooze";
import { Transcript } from "@/components/proposals/transcript";
import { ScheduleLine } from "@/components/schedules/line";
import { type Pages, usePages } from "@/hooks/pages";

// To review: the leads' activities Xsocial has written its suggestion for and the user has not
// settled, the most important first, then newest. Each is one card holding all of it: the post or
// comment, what Xsocial suggests, what is scheduled for it and what was done on LinkedIn, and
// Settled, which takes it off the list for the next one. Loaded a page at a time as it scrolls,
// and again whenever the app says something changed (hooks/pages.ts). `importance` keeps one
// level only, a sub-tab's (filters.tsx); another level loads afresh from its first page.
export function Review({ importance }: { importance: Importance | null }) {
	const [cards, more] = usePages(
		async (from) => {
			const page = await api.review(importance, from);
			return { items: page.activities, next: page.next, total: null };
		},
		`review:${importance}`,
		(card) => card.activity.id,
	);
	if (cards.state === "loading") return <ReviewSkeleton />;
	if (cards.state === "failed") return <Unavailable what="what is to review" />;
	if (cards.data.items.length === 0) return <Empty importance={importance} />;
	return <Cards pages={cards.data} snoozed={false} onMore={more} />;
}

// To review's Snoozed sub-tab: the activities the user snoozed until tomorrow, in the review's
// order, each as To review shows it but with Back to To review in the place of Snooze. Each is
// back in To review on its own once its snooze ends.
export function Snoozed() {
	const [cards, more] = usePages(
		async (from) => {
			const page = await api.snoozed(from);
			return { items: page.activities, next: page.next, total: null };
		},
		"snoozed",
		(card) => card.activity.id,
	);
	if (cards.state === "loading") return <ReviewSkeleton />;
	if (cards.state === "failed") return <Unavailable what="what is snoozed" />;
	if (cards.data.items.length === 0) {
		return (
			<p className="py-12 text-center text-body-md text-mute">
				Nothing snoozed. Snooze an activity in To review to put it off until tomorrow.
			</p>
		);
	}
	return <Cards pages={cards.data} snoozed={true} onMore={more} />;
}

// The cards loaded, then the next page's skeleton while there is one. `snoozed` for the Snoozed
// list's.
function Cards({
	pages,
	snoozed,
	onMore,
}: {
	pages: Pages<ActivityCardData>;
	snoozed: boolean;
	onMore: (from: string) => void;
}) {
	return (
		<div className="flex flex-col gap-4">
			{pages.items.map((card) => (
				<ReviewCard key={card.activity.id} card={card} snoozed={snoozed} />
			))}
			<More next={pages.next} onMore={onMore}>
				<ReviewSkeleton />
			</More>
		</div>
	);
}

// Nothing waits for review, at any level or at the one open.
function Empty({ importance }: { importance: Importance | null }) {
	if (importance !== null) {
		return (
			<p className="py-12 text-center text-body-md text-mute">
				Nothing of {importance} importance to review.
			</p>
		);
	}
	return (
		<p className="py-12 text-center text-body-md text-mute">
			Nothing to review. New activity shows up here once Xsocial has written its suggestion for it,
			after each run.
		</p>
	);
}

// One activity to review, read top to bottom, each part separated by a hairline:
//
//   the post or comment, the LinkedIn icon in its corner
//   ─ Xsocial's suggestion, with its transcript (advanced setting on), its buttons ending with
//     [⏰] [✓], which snooze it until tomorrow and settle it; under Snoozed, [↶], which puts it
//     back in To review now
//   ─ Scheduled: what the app will send, or sent
//   ─ Done on LinkedIn: what was done, by whom
function ReviewCard({ card, snoozed }: { card: ActivityCardData; snoozed: boolean }) {
	return (
		<ActivityCard activity={card.activity}>
			<Suggested proposal={card.proposal} card={card} snoozed={snoozed} />
			<Part>
				<Scheduled schedules={card.schedules} />
			</Part>
			<Part>
				<Engaged engagements={card.engagements} />
			</Part>
		</ActivityCard>
	);
}

// A section of the card below a hairline. Each section decides itself whether to render; one
// that renders nothing leaves the wrapper empty, which `empty:hidden` hides, rule and all.
function Part({ children }: { children: ReactNode }) {
	return <div className="mt-5 border-hairline border-t pt-5 empty:hidden">{children}</div>;
}

// What Xsocial suggests, to compose the engagement from (composer.tsx). Keyed by when the
// proposal last changed, so a revision Xsocial makes starts the composer afresh from it.
function Suggested({
	proposal,
	card,
	snoozed,
}: {
	proposal: Proposal | null;
	card: ActivityCardData;
	snoozed: boolean;
}) {
	if (proposal === null) return null;
	return (
		<Part>
			<div className="flex justify-end">
				<Transcript proposalId={proposal.id} />
			</div>
			<Composer
				key={proposal.updatedAt}
				proposal={proposal}
				activity={card.activity}
				more={<Ending card={card} snoozed={snoozed} />}
			/>
		</Part>
	);
}

// The buttons ending the suggestion's row: Snooze then Settled in To review; Back to To review
// then Settled under Snoozed.
function Ending({ card, snoozed }: { card: ActivityCardData; snoozed: boolean }) {
	return (
		<div className="flex items-center gap-2">
			<SnoozeOrWake card={card} snoozed={snoozed} />
			<Settle
				activityId={card.activity.id}
				hint="Takes it off To review: you engaged with it, or chose not to. What is scheduled for it still goes out."
			/>
		</div>
	);
}

function SnoozeOrWake({ card, snoozed }: { card: ActivityCardData; snoozed: boolean }) {
	const { id, snoozedUntil } = card.activity;
	if (snoozed) return <Wake activityId={id} until={snoozedUntil} />;
	return <Snooze activityId={id} />;
}

// What the app will send for the activity, or sent, the earliest scheduled first. A cancelled
// one is left out: it never went out and never will.
function Scheduled({ schedules }: { schedules: Schedule[] }) {
	const shown = schedules.filter((schedule) => schedule.status !== "cancelled");
	if (shown.length === 0) return null;
	return (
		<section className="flex flex-col gap-2">
			<h3 className="font-mono text-eyebrow text-mute uppercase">Scheduled</h3>
			<ul className="flex flex-col gap-2">
				{shown.map((schedule) => (
					<ScheduleLine key={schedule.id} schedule={schedule} />
				))}
			</ul>
		</section>
	);
}

// Two cards in the shape of an activity with its suggestion.
function ReviewSkeleton() {
	return (
		<div className="flex flex-col gap-4">
			<Skeleton className="h-72 w-full rounded-md" label="Loading what is to review" />
			<Skeleton className="h-72 w-full rounded-md" />
		</div>
	);
}
