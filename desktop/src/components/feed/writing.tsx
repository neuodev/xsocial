import type { ProposalCard, ProposalStatus } from "@xsocial/common";
import { EmptyState, More, Skeleton } from "@xsocial/ui";

import { api } from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { CoffeeArt } from "@/components/content/art";
import { Proposal } from "@/components/proposals/proposal";
import type { Loaded } from "@/hooks/command";
import { type Item, ItemContext, useLeaving } from "@/hooks/optimistic/item";
import { type Pages, usePages } from "@/hooks/pages";

/**
 * What a page of proposals being written or failed (`ProposalCard`) holds, as topics: each
 * proposal, written, failed, retried or cancelled ("proposals"), made for the activities a run
 * found ("runs"); and the activity it answers, settled ("activities"). Its lead given to another
 * member says "proposals" too. Not "leads" (its name and picture change with a run's look-up, or
 * rarely by hand), which every tag the agent puts on a lead says.
 */
const PROPOSAL_CARD_TOPICS: readonly Topic[] = ["proposals", "runs", "activities"];

/**
 * Writing: the activities Xsocial is writing its suggestion for, each with the skeleton of what is
 * on its way, oldest first, then those it failed to write, with why and Retry. Once written, an
 * activity moves to To review. Both load a page at a time as the list scrolls (hooks/pages.ts):
 * the failed ones only once every one being written is loaded, so they stay at the end.
 *
 * Cancelling one being written, or settling a failed one, takes it off at once, and Retry shows
 * its skeleton at once, each held until both lists load again (hooks/optimistic/item.ts):
 * retried, it moves up among those being written.
 */
export function Writing() {
	const [loadedWriting, moreWriting, reloadWriting] = useProposals("writing");
	const [loadedFailed, moreFailed, reloadFailed] = useProposals("failed");

	/** Loads both lists again, settling once both have: a retried one moves from one to the other. */
	async function reloadBoth() {
		await Promise.all([reloadWriting(), reloadFailed()]);
	}

	/** What leaves either list (cancelled, settled, retried) leaves it at once. */
	const [writing, writingItemOf] = useLeaving(loadedWriting, idOf, reloadBoth);
	const [failed, failedItemOf] = useLeaving(loadedFailed, idOf, reloadBoth);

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
			<Cards cards={writing.data.items} itemOf={writingItemOf} />
			<More next={writing.data.next} onMore={moreWriting}>
				<WritingSkeleton />
			</More>
			<Failed
				writing={writing.data}
				failed={failed.data}
				onMore={moreFailed}
				itemOf={failedItemOf}
			/>
		</div>
	);
}

/** The proposals in `status`, a page at a time. */
function useProposals(
	status: ProposalStatus,
): [Loaded<Pages<ProposalCard>>, (from: string) => void, () => Promise<void>] {
	return usePages(
		/** A page of the proposals in `status` from `from` on. */
		async (from) => {
			const page = await api.proposals(status, from);
			return { items: page.proposals, next: page.next, total: null };
		},
		status,
		{ id: idOf, topics: PROPOSAL_CARD_TOPICS },
	);
}

/**
 * The failed ones, after the last one being written; nothing until every one being written is
 * loaded.
 */
function Failed({
	writing,
	failed,
	onMore,
	itemOf,
}: {
	/** Those being written, as loaded so far: more to load hides the failed ones. */
	writing: Pages<ProposalCard>;
	/** The failed ones, as loaded so far. */
	failed: Pages<ProposalCard>;
	/** Loads the next page of the failed ones, from `from` on. */
	onMore: (from: string) => void;
	/** What a failed one's actions do to it in the list (hooks/optimistic/item.ts). */
	itemOf: (proposalId: string) => Item;
}) {
	if (writing.next !== null) return null;
	return (
		<>
			<Cards cards={failed.items} itemOf={itemOf} />
			<More next={failed.next} onMore={onMore}>
				<WritingSkeleton />
			</More>
		</>
	);
}

/** Cards of one list, each one's actions acting on it there (hooks/optimistic/item.ts). */
function Cards({
	cards,
	itemOf,
}: {
	/** The list's cards, as shown. */
	cards: ProposalCard[];
	/** What a card's actions do to it in the list. */
	itemOf: (proposalId: string) => Item;
}) {
	return cards.map((card) => <Card key={idOf(card)} card={card} item={itemOf(idOf(card))} />);
}

/**
 * A proposal, its actions acting on it in its list (`item`): Cancel while it is being written,
 * Retry and Settled once it failed.
 */
function Card({ card, item }: { card: ProposalCard; item: Item }) {
	return (
		<ItemContext value={item}>
			<Proposal card={card} />
		</ItemContext>
	);
}

/** A card's id in its list: its proposal's. */
function idOf(card: ProposalCard): string {
	return card.proposal.id;
}

/** One card in the shape of a proposal being written. */
function WritingSkeleton() {
	return (
		<div className="flex flex-col gap-4">
			<Skeleton className="h-64 w-full rounded-md" label="Loading what Xsocial is writing" />
		</div>
	);
}
