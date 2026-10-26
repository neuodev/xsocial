import type { ActivityCard, ToReview } from "@xsocial/common";
import { ImportanceTabs, type Loaded, More, Notice, type Pages, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { Outdated, Unreachable } from "@/panel/profile";
import { Card } from "@/panel/review/card";
import { type Acts, type Tab, useGate, useReview } from "@/panel/review/load";

// The To review view: the leads' new posts and comments Xsocial has written its suggestion for,
// the most important first, then newest, one card each, for the user to engage with by hand on
// LinkedIn and settle, or snooze until tomorrow. Sub-tabs over them narrow the list to one
// importance, as in the desktop window, each with how many it holds, as the app counts them, and
// the last lists what is snoozed:
//
//   (All 1,518) (High 21) (Medium 530) (Low 967) (Snoozed 3)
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

// What the panel opens on: All, every level.
const ALL: Tab = { importance: null, snoozed: false };

// The tabs and the cards of the tab picked, which stays while the list is read again. Empty when
// nothing waits and nothing is snoozed either; with only snoozed ones, the tabs stay, to reach
// them.
function Open() {
	const [tab, setTab] = useState<Tab>(ALL);
	const { cards, more, counts, acts } = useReview(tab);
	if (counts !== null && counts.total === 0 && counts.snoozed === 0) return <Empty />;
	return (
		<div className="flex flex-col gap-4">
			<ImportanceTabs
				importance={tab.importance}
				counts={countsOf(counts)}
				onChange={(importance) => setTab({ importance, snoozed: false })}
				shelves={[
					{
						label: "Snoozed",
						count: snoozedOf(counts),
						open: tab.snoozed,
						onOpen: () => setTab({ importance: null, snoozed: true }),
					},
				]}
			/>
			<Cards cards={cards} tab={tab} acts={acts} onMore={more} />
		</div>
	);
}

// The tabs' counts once the app has given them; null meanwhile, the tabs showing without them.
function countsOf(counts: ToReview | null): ToReview["byImportance"] | null {
	if (counts === null) return null;
	return counts.byImportance;
}

// How many are snoozed once the app has said; null meanwhile.
function snoozedOf(counts: ToReview | null): number | null {
	if (counts === null) return null;
	return counts.snoozed;
}

type CardsProps = {
	cards: Loaded<Pages<ActivityCard>>;
	tab: Tab;
	acts: Acts;
	onMore: (from: string) => void;
};

// The cards of the tab open, then the next page's skeleton while there is one; a line when none
// is in it.
function Cards({ cards, tab, acts, onMore }: CardsProps) {
	if (cards.state === "loading") return <CardsSkeleton />;
	if (cards.state === "failed") {
		return (
			<p className="py-8 text-center text-body-md text-mute">Couldn't load what is to review.</p>
		);
	}
	return <Shown pages={cards.data} tab={tab} acts={acts} onMore={onMore} />;
}

function Shown({
	pages,
	tab,
	acts,
	onMore,
}: Omit<CardsProps, "cards"> & { pages: Pages<ActivityCard> }) {
	if (pages.items.length === 0) return <Nothing tab={tab} />;
	return (
		<div className="flex flex-col gap-4">
			<ul className="flex flex-col gap-4">
				{pages.items.map((card) => (
					<Card key={card.activity.id} card={card} snoozed={tab.snoozed} acts={acts} />
				))}
			</ul>
			<More next={pages.next} onMore={onMore}>
				<CardsSkeleton />
			</More>
		</div>
	);
}

// The line for a tab with nothing in it.
function Nothing({ tab }: { tab: Tab }) {
	if (tab.snoozed) {
		return (
			<p className="py-8 text-center text-body-md text-mute">
				Nothing snoozed. Snooze a post to put it off until tomorrow.
			</p>
		);
	}
	return (
		<p className="py-8 text-center text-body-md text-mute">Nothing at this level to review.</p>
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
