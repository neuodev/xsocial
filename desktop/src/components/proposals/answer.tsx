import { Skeleton } from "@xsocial/ui";

import { type Activity, api } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Outcome } from "@/components/proposals/proposal";
import { useCommand } from "@/hooks/command";
import { ItemContext, stayingOf } from "@/hooks/optimistic/item";

/**
 * The proposal answering an activity, as the card's footer: a band across the card's whole
 * width, a step down to the canvas, as Linear sets its comment box apart from the issue above.
 * It holds the same review as on the Proposals screen, to compose and schedule from, its box
 * lifted back to the card's white, with no heading: what it shows says where the proposal stands
 * (a skeleton while it is written, the error for one that failed). Nothing for an activity
 * without one. Always shown, never folded: each card shows what to do without a click.
 *
 *   ├────────────────────────────────────────────────────────────────────┤
 *   │ ✦ Xsocial suggests reacting with Like: …                           │
 *   │ ┌ what the user composes ────────────────────────────────────────┐ │
 *
 * The band reaches the card's edges through the card's own padding (`ActivityCard`'s 20px sides,
 * 16px foot), so it must be the card's last part.
 */
export function Answer({
	activity,
	reload,
}: {
	/** The activity the card shows, whose proposal this is. */
	activity: Activity;
	/**
	 * Loads the feed again, settling once it has: what an action on the suggestion holds out for,
	 * with the suggestion's own reload (hooks/optimistic/item.ts, `stayingOf`).
	 */
	reload: () => Promise<void>;
}) {
	if (activity.proposalStatus === null) return null;
	return (
		<div className="-mx-5 -mb-4 mt-4 rounded-b-md border-hairline border-t bg-canvas px-5 py-4">
			<Suggestion activity={activity} reload={reload} />
		</div>
	);
}

/**
 * Reads the proposal as the card shows, and again whenever the app says something changed (an
 * approval here, Claude finishing it). Its actions (Retry, Settled) stay on the card, held until
 * both the proposal and the feed load again.
 */
function Suggestion({ activity, reload }: { activity: Activity; reload: () => Promise<void> }) {
	const [proposal, reloadProposal] = useCommand(
		() => api.activityProposal(activity.id),
		activity.id,
		{ topics: ["proposals"] },
	);
	if (proposal.state === "loading") {
		return <Skeleton className="h-32 w-full" label="Loading the suggestions" />;
	}
	if (proposal.state === "failed") return <Unavailable what="the suggestions" />;
	if (proposal.data === null) return null;
	return (
		<ItemContext value={stayingOf(reloadProposal, reload)}>
			<Outcome proposal={proposal.data} activity={activity} />
		</ItemContext>
	);
}
