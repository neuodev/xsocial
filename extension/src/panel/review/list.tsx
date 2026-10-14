import type { ActivityCard } from "@xsocial/common";
import { Notice, Skeleton } from "@xsocial/ui";

import { Outdated, Unreachable } from "@/panel/profile";
import { Card } from "@/panel/review/card";
import { type Loaded, useReview } from "@/panel/review/load";

// The To review view: the leads' new posts and comments Xsocial has written its suggestion for,
// newest first, one card each, for the user to engage with by hand on LinkedIn and settle.
// Kept current while it is open (load.ts).
export function Review() {
	const { loaded, retry, settle } = useReview();
	return <Body loaded={loaded} retry={retry} settle={settle} />;
}

type BodyProps = {
	loaded: Loaded;
	retry: () => void;
	settle: (activityId: string) => Promise<string | null>;
};

function Body({ loaded, retry, settle }: BodyProps) {
	if (loaded.state === "loading") return <Loading />;
	if (loaded.state === "failed") return <Unreachable error={loaded.error} retry={retry} />;
	if (loaded.state === "outdated") return <Outdated versions={loaded.versions} retry={retry} />;
	if (loaded.cards.length === 0) return <Empty />;
	return <Cards cards={loaded.cards} settle={settle} />;
}

function Cards({
	cards,
	settle,
}: {
	cards: ActivityCard[];
	settle: (activityId: string) => Promise<string | null>;
}) {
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

// Two cards' shape while the app answers: the lead with the card's icons, the post, the steps.
function Loading() {
	return (
		<div className="flex flex-col gap-4">
			<span className="sr-only">Loading what is to review</span>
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
