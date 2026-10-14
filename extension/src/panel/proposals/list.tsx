import type { ProposalCard } from "@xsocial/common";
import { Notice, Skeleton } from "@xsocial/ui";

import { Outdated, Unreachable } from "@/panel/profile";
import { Card } from "@/panel/proposals/card";
import { type Loaded, useProposals } from "@/panel/proposals/load";

// The Proposals view: what Xsocial suggests doing with the leads' new posts and comments, one
// card each, for the user to do by hand on LinkedIn. Kept current while it is open (load.ts).
export function Proposals() {
	const { loaded, retry, decline } = useProposals();
	return <Body loaded={loaded} retry={retry} decline={decline} />;
}

type BodyProps = {
	loaded: Loaded;
	retry: () => void;
	decline: (id: string) => Promise<string | null>;
};

function Body({ loaded, retry, decline }: BodyProps) {
	if (loaded.state === "loading") return <Loading />;
	if (loaded.state === "failed") return <Unreachable error={loaded.error} retry={retry} />;
	if (loaded.state === "outdated") return <Outdated versions={loaded.versions} retry={retry} />;
	if (loaded.cards.length === 0) return <Empty />;
	return <Cards cards={loaded.cards} decline={decline} />;
}

function Cards({
	cards,
	decline,
}: {
	cards: ProposalCard[];
	decline: (id: string) => Promise<string | null>;
}) {
	return (
		<ul className="flex flex-col gap-4">
			{cards.map((card) => (
				<Card key={card.proposal.id} card={card} decline={decline} />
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

// Two cards' shape while the app answers: the lead, the post, the steps, the buttons.
function Loading() {
	return (
		<div className="flex flex-col gap-4">
			<span className="sr-only">Loading proposals</span>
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
			</div>
			<Skeleton className="h-16 w-full" />
			<Skeleton className="h-10 w-full" />
			<Skeleton className="h-8 w-40" />
		</div>
	);
}
