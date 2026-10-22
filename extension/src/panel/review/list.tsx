import type { ActivityCard, Importance, ToReview } from "@xsocial/common";
import { ImportanceTabs, type Loaded, More, Notice, type Pages, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { Outdated, Unreachable } from "@/panel/profile";
import { Card } from "@/panel/review/card";
import { useGate, useReview } from "@/panel/review/load";

// The To review view: the leads' new posts and comments Xsocial has written its suggestion for,
// the most important first, then newest, one card each, for the user to engage with by hand on
// LinkedIn and settle. Sub-tabs over them narrow the list to one importance, as in the desktop
// window, each with how many it holds, as the app counts them:
//
//   (All 1,543) (High 46) (Medium 530) (Low 967)
//
// The cards load a page at a time as the list scrolls, paged by cursor in the app, and are kept
// current while it is open (load.ts). It first checks the app can be asked at all.
export function Review() {
	const { gate, retry } = useGate();
	if (gate.state === "loading") return <Loading />;
	if (gate.state === "failed") return <Unreachable error={gate.error} retry={retry} />;
	if (gate.state === "outdated") return <Outdated versions={gate.versions} retry={retry} />;
	return <Open />;
}

// The tabs and the cards of the level picked, which stays while the list is read again.
function Open() {
	const [importance, setImportance] = useState<Importance | null>(null);
	const { cards, more, counts, settle } = useReview(importance);
	if (counts !== null && counts.total === 0) return <Empty />;
	return (
		<div className="flex flex-col gap-4">
			<ImportanceTabs importance={importance} counts={countsOf(counts)} onChange={setImportance} />
			<Cards cards={cards} settle={settle} onMore={more} />
		</div>
	);
}

// The tabs' counts once the app has given them; null meanwhile, the tabs showing without them.
function countsOf(counts: ToReview | null): ToReview["byImportance"] | null {
	if (counts === null) return null;
	return counts.byImportance;
}

type Settle = (activityId: string) => Promise<string | null>;

// The cards of the level open, then the next page's skeleton while there is one; a line when
// none is at it (All always has some: an empty list shows Empty instead).
function Cards({
	cards,
	settle,
	onMore,
}: {
	cards: Loaded<Pages<ActivityCard>>;
	settle: Settle;
	onMore: (from: string) => void;
}) {
	if (cards.state === "loading") return <CardsSkeleton />;
	if (cards.state === "failed") {
		return (
			<p className="py-8 text-center text-body-md text-mute">Couldn't load what is to review.</p>
		);
	}
	return <Shown pages={cards.data} settle={settle} onMore={onMore} />;
}

function Shown({
	pages,
	settle,
	onMore,
}: {
	pages: Pages<ActivityCard>;
	settle: Settle;
	onMore: (from: string) => void;
}) {
	if (pages.items.length === 0) {
		return (
			<p className="py-8 text-center text-body-md text-mute">Nothing at this level to review.</p>
		);
	}
	return (
		<div className="flex flex-col gap-4">
			<ul className="flex flex-col gap-4">
				{pages.items.map((card) => (
					<Card key={card.activity.id} card={card} settle={settle} />
				))}
			</ul>
			<More next={pages.next} onMore={onMore}>
				<CardsSkeleton />
			</More>
		</div>
	);
}

function Empty() {
	return (
		<Notice tone="info" title="Nothing to review">
			New posts and comments of your leads show here once Xsocial has written what to do with them,
			after each run.
		</Notice>
	);
}

// The sub-tabs' and two cards' shape while the app answers: the lead with the card's icons, the
// post, the steps.
function Loading() {
	return (
		<div className="flex flex-col gap-4">
			<span className="sr-only">Loading what is to review</span>
			<Skeleton className="h-8 w-64 rounded-full" />
			<CardsSkeleton />
		</div>
	);
}

function CardsSkeleton() {
	return (
		<div className="flex flex-col gap-4">
			<CardSkeleton />
			<CardSkeleton />
		</div>
	);
}

function CardSkeleton() {
	return (
		<div className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Skeleton className="size-9 rounded-full" />
				<Skeleton className="h-4 w-32" />
				<Skeleton className="ms-auto size-8 rounded-full" />
				<Skeleton className="size-8 rounded-full" />
			</div>
			<Skeleton className="h-16 w-full" />
			<Skeleton className="h-10 w-full" />
		</div>
	);
}
