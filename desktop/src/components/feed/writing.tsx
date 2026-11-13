import type { ProposalCard, ProposalStatus } from "@xsocial/common";
import { EmptyState, More, Skeleton } from "@xsocial/ui";

import { api } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { CoffeeArt } from "@/components/content/art";
import { Proposal } from "@/components/proposals/proposal";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";

// Writing: the activities Xsocial is writing its suggestion for, each with the skeleton of what is
// on its way, oldest first, then those it failed to write, with why and Retry. Once written, an
// activity moves to To review. Both load a page at a time as the list scrolls (hooks/pages.ts):
// the failed ones only once every one being written is loaded, so they stay at the end.
export function Writing() {
	const [writing, moreWriting] = useProposals("writing");
	const [failed, moreFailed] = useProposals("failed");
	if (writing.state === "loading" || failed.state === "loading") return <WritingSkeleton />;
	if (writing.state === "failed" || failed.state === "failed") {
		return <Unavailable what="what Xsocial is writing" />;
	}
	if (writing.data.items.length === 0 && failed.data.items.length === 0) {
		return (
			<EmptyState
				art={<CoffeeArt />}
				title="Nothing being written"
				text="Xsocial writes its suggestions for your leads' new activity after each run; each waits here until it is ready to review."
			/>
		);
	}
	return (
		<div className="flex flex-col gap-4">
			<Cards cards={writing.data.items} />
			<More next={writing.data.next} onMore={moreWriting}>
				<WritingSkeleton />
			</More>
			<Failed writing={writing.data} failed={failed.data} onMore={moreFailed} />
		</div>
	);
}

// The proposals in `status`, a page at a time.
function useProposals(
	status: ProposalStatus,
): [Loaded<Pages<ProposalCard>>, (from: string) => void, () => Promise<void>] {
	return usePages(
		async (from) => {
			const page = await api.proposals(status, from);
			return { items: page.proposals, next: page.next, total: null };
		},
		status,
		(card) => card.proposal.id,
	);
}

// The failed ones, after the last one being written; nothing until every one being written is
// loaded.
function Failed({
	writing,
	failed,
	onMore,
}: {
	writing: Pages<ProposalCard>;
	failed: Pages<ProposalCard>;
	onMore: (from: string) => void;
}) {
	if (writing.next !== null) return null;
	return (
		<>
			<Cards cards={failed.items} />
			<More next={failed.next} onMore={onMore}>
				<WritingSkeleton />
			</More>
		</>
	);
}

function Cards({ cards }: { cards: ProposalCard[] }) {
	return cards.map((card) => <Proposal key={card.proposal.id} card={card} />);
}

function WritingSkeleton() {
	return (
		<div className="flex flex-col gap-4">
			<Skeleton className="h-64 w-full rounded-md" label="Loading what Xsocial is writing" />
		</div>
	);
}
