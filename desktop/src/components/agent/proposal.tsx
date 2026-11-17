import { ProposalIdSchema } from "@xsocial/common";
import { ChoiceList, Skeleton } from "@xsocial/ui";

import { type Activity, api, type Proposal } from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { ActivityBody } from "@/components/feed/activity";
import { useCommand } from "@/hooks/command";

/**
 * What the card shows, as topics: the proposal itself, written or revised; the post or comment it
 * answers, settled or archived, its importance and tags ("activities"; "tags" for a tag renamed),
 * and its reaction counts as a run last counted them ("runs"). What is scheduled or done on it
 * the card doesn't show. Not "leads": its lead's name and picture change with a run's look-up
 * ("runs") or rarely by hand, while every tag the agent puts on a lead says "leads", and a chat
 * tagging leads showed its cards reloading with each.
 */
const CARD_TOPICS: readonly Topic[] = ["proposals", "activities", "tags", "runs"];

// Where writing a proposal stands, said once above its choices.
const STATUS_LABELS: Record<Proposal["status"], string> = {
	writing: "Being written",
	written: "Written",
	failed: "Failed",
	cancelled: "Cancelled",
};

// A proposal inside a chat, as the real card rather than a description of it, to read: the lead's
// post or comment, where writing the proposal stands, and its choices with the pick marked. No
// editor and no buttons: in a chat the user acts by asking the agent, or on the Activity screen's
// To review. Read live, so a revision the agent makes shows here at once.
export function ProposalInChat({ proposalId }: { proposalId: string }) {
	// The id as the agent's UI (packages/ui's `AgentSource`) passes it, a plain string, branded
	// where it enters the window: "p-1" → the ProposalId "p-1".
	const id = ProposalIdSchema.parse(proposalId);
	const [card] = useCommand(() => api.proposal(id), id, { topics: CARD_TOPICS });
	if (card.state === "loading") {
		return <Skeleton className="h-40 w-full rounded-md" label="Loading the suggestions" />;
	}
	if (card.state === "failed") return <Unavailable what="the suggestions" />;
	if (card.data === null) {
		return <p className="text-body-sm text-mute">These suggestions are no longer there.</p>;
	}
	const { proposal, activity } = card.data;
	return (
		<article className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<Answered activity={activity} />
			<p className="border-hairline border-t pt-3 text-body-sm text-mute">
				{STATUS_LABELS[proposal.status]}
			</p>
			<Content proposal={proposal} />
		</article>
	);
}

function Answered({ activity }: { activity: Activity | null }) {
	if (activity === null) return <p className="text-body-sm text-mute">The post is gone.</p>;
	return <ActivityBody activity={activity} />;
}

// Its choices, which an unwritten proposal, or a post Xsocial suggests no comment on, has none of.
function Content({ proposal }: { proposal: Proposal }) {
	if (proposal.choices.length === 0) return null;
	return <ChoiceList choices={proposal.choices} />;
}
