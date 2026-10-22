import type { ActivityCard, Importance } from "@xsocial/common";
import { ImportanceTabs, Notice, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { Outdated, Unreachable } from "@/panel/profile";
import { Card } from "@/panel/review/card";
import { atLevel, countLevels } from "@/panel/review/levels";
import { type Loaded, useReview } from "@/panel/review/load";

// The To review view: the leads' new posts and comments Xsocial has written its suggestion for,
// the most important first, then newest, one card each, for the user to engage with by hand on
// LinkedIn and settle. Sub-tabs over them narrow the list to one importance, as in the desktop
// window, each with how many it holds (levels.ts):
//
//   (All 12) (High 3) (Medium 7) (Low 2)
//
// The level picked stays while the list is read again. Kept current while it is open (load.ts).
export function Review() {
	const { loaded, retry, settle } = useReview();
	const [importance, setImportance] = useState<Importance | null>(null);
	return (
		<Body
			loaded={loaded}
			retry={retry}
			settle={settle}
			importance={importance}
			onImportance={setImportance}
		/>
	);
}

type Settle = (activityId: string) => Promise<string | null>;

type BodyProps = {
	loaded: Loaded;
	retry: () => void;
	settle: Settle;
	importance: Importance | null;
	onImportance: (importance: Importance | null) => void;
};

function Body({ loaded, retry, settle, importance, onImportance }: BodyProps) {
	if (loaded.state === "loading") return <Loading />;
	if (loaded.state === "failed") return <Unreachable error={loaded.error} retry={retry} />;
	if (loaded.state === "outdated") return <Outdated versions={loaded.versions} retry={retry} />;
	if (loaded.cards.length === 0) return <Empty />;
	return (
		<div className="flex flex-col gap-4">
			<ImportanceTabs
				importance={importance}
				counts={countLevels(loaded.cards)}
				onChange={onImportance}
			/>
			<Cards cards={atLevel(loaded.cards, importance)} settle={settle} />
		</div>
	);
}

// The cards of the level open; a line when none is at it (All always has some: an empty list
// shows Empty instead).
function Cards({ cards, settle }: { cards: ActivityCard[]; settle: Settle }) {
	if (cards.length === 0) {
		return (
			<p className="py-8 text-center text-body-md text-mute">Nothing at this level to review.</p>
		);
	}
	return (
		<ul className="flex flex-col gap-4">
			{cards.map((card) => (
				<Card key={card.activity.id} card={card} settle={settle} />
			))}
		</ul>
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
