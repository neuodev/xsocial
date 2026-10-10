import { type Activity, api, type Proposal } from "@/api";
import { Clamped } from "@/components/common/clamped";
import { Skeleton } from "@/components/common/skeleton";
import { Unavailable } from "@/components/common/unavailable";
import { ActivityBody } from "@/components/feed/activity";
import { ChoiceList } from "@/components/proposals/choices";
import { useCommand } from "@/hooks/command";

// Where a proposal stands, said once above its choices.
const STATUS_LABELS: Record<Proposal["status"], string> = {
	writing: "Being written",
	proposed: "Waiting for your review",
	queued: "Approved, queued to publish",
	published: "Published",
	failed: "Failed",
	declined: "Declined",
};

// A proposal inside a chat, as the real card rather than a description of it, to read: the lead's
// post or comment, where the proposal stands, and its choices with the pick marked (or what was
// approved). No editor and no buttons: in a chat the user acts by asking the agent, or on the
// Proposals screen. Read live, so a revision the agent makes shows here at once.
export function ProposalInChat({ proposalId }: { proposalId: string }) {
	const [card] = useCommand(() => api.proposal(proposalId), proposalId);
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
	return <ActivityBody activity={activity} isNew={false} />;
}

// What was approved, once it was; otherwise the choices, which an unwritten proposal has none of.
function Content({ proposal }: { proposal: Proposal }) {
	if (proposal.text !== null) {
		return <Clamped text={proposal.text} lines={6} className="text-body-md text-ink" />;
	}
	if (proposal.choices.length === 0) return null;
	return <ChoiceList choices={proposal.choices} />;
}
