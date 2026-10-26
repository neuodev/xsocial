import type { ActivityCard, ToReview } from "@xsocial/common";
import { ImportanceTabs, type Loaded, More, Notice, type Pages, Skeleton } from "@xsocial/ui";
import { AlarmClock, Archive } from "lucide-react";
import { useState } from "react";

import { Outdated, Unreachable } from "@/panel/profile";
import { Card } from "@/panel/review/card";
import {
	type Acts,
	type Schedule,
	type Shelf,
	type Tab,
	useGate,
	useReview,
} from "@/panel/review/load";

// The To review view: the leads' new posts and comments Xsocial has written its suggestion for,
// the most important first, then newest, one card each, for the user to engage with by hand on
// LinkedIn and settle, snooze until tomorrow, or archive. Sub-tabs over them narrow the list to
// one importance, as Linear's chips in the desktop window, each with how many it holds, as the
// app counts them, and the last two, icons after a hairline, list what is snoozed and archived:
//
//   [All 1,518]  High 21  Medium 530  Low 967 │ ⏰ 3  🗄 12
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
const ALL: Tab = { importance: null, shelf: null };

// The tabs and the cards of the tab picked, which stays while the list is read again. Empty when
// nothing waits and no shelf holds any either; with only snoozed or archived ones, the tabs stay,
// to reach them.
function Open() {
	const [tab, setTab] = useState<Tab>(ALL);
	const { cards, more, counts, acts, schedule } = useReview(tab);
	if (nothingAnywhere(counts)) return <Empty />;
	return (
		<div className="flex flex-col gap-4">
			<ImportanceTabs
				importance={tab.importance}
				counts={countsOf(counts)}
				onChange={(importance) => setTab({ importance, shelf: null })}
				shelves={[
					{
						label: "Snoozed",
						count: shelfOf(counts, "snoozed"),
						open: tab.shelf === "snoozed",
						onOpen: () => setTab({ importance: null, shelf: "snoozed" }),
						icon: <AlarmClock aria-hidden="true" />,
					},
					{
						label: "Archived",
						count: shelfOf(counts, "archived"),
						open: tab.shelf === "archived",
						onOpen: () => setTab({ importance: null, shelf: "archived" }),
						icon: <Archive aria-hidden="true" />,
					},
				]}
				look="chips"
			/>
			<Cards cards={cards} tab={tab} acts={acts} schedule={schedule} onMore={more} />
		</div>
	);
}

// Whether the app said nothing waits, nor is snoozed or archived; not while it hasn't said.
//
//   { total: 0, snoozed: 0, archived: 0 } → true;  { total: 0, snoozed: 0, archived: 2 } → false
function nothingAnywhere(counts: ToReview | null): boolean {
	if (counts === null) return false;
	return counts.total === 0 && counts.snoozed === 0 && counts.archived === 0;
}

// The tabs' counts once the app has given them; null meanwhile, the tabs showing without them.
function countsOf(counts: ToReview | null): ToReview["byImportance"] | null {
	if (counts === null) return null;
	return counts.byImportance;
}

// How many are on a shelf, snoozed or archived, once the app has said; null meanwhile.
function shelfOf(counts: ToReview | null, shelf: Shelf): number | null {
	if (counts === null) return null;
	return counts[shelf];
}

type CardsProps = {
	cards: Loaded<Pages<ActivityCard>>;
	tab: Tab;
	acts: Acts;
	schedule: Schedule;
	onMore: (from: string) => void;
};

// The cards of the tab open, then the next page's skeleton while there is one; a line when none
// is in it.
function Cards({ cards, ...rest }: CardsProps) {
	if (cards.state === "loading") return <CardsSkeleton />;
	if (cards.state === "failed") {
		return (
			<p className="py-8 text-center text-body-md text-mute">Couldn't load what is to review.</p>
		);
	}
	return <Shown pages={cards.data} {...rest} />;
}

function Shown({
	pages,
	tab,
	acts,
	schedule,
	onMore,
}: Omit<CardsProps, "cards"> & { pages: Pages<ActivityCard> }) {
	if (pages.items.length === 0) return <Nothing tab={tab} />;
	return (
		<div className="flex flex-col gap-4">
			<ul className="flex flex-col gap-4">
				{pages.items.map((card) => (
					<Card
						key={card.activity.id}
						card={card}
						shelf={tab.shelf}
						acts={acts}
						schedule={schedule}
					/>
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
	if (tab.shelf === "snoozed") {
		return (
			<p className="py-8 text-center text-body-md text-mute">
				Nothing snoozed. Snooze a post to put it off until tomorrow.
			</p>
		);
	}
	if (tab.shelf === "archived") {
		return (
			<p className="py-8 text-center text-body-md text-mute">
				Nothing archived. Archive a post to put it aside until you unarchive or delete it.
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
			<Skeleton className="h-7 w-72 rounded-md" />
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
