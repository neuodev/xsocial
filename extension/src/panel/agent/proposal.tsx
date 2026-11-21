import type { Activity, Proposal } from "@xsocial/common";
import { Skeleton, useLoad } from "@xsocial/ui";

import { desktop } from "@/panel/connection";
import { Answered, ChoiceItem, Lead } from "@/panel/views/review/card";

// Where writing a proposal stands, said once above its choices.
const STATUS_LABELS: Record<Proposal["status"], string> = {
	writing: "Being written",
	written: "Written",
	failed: "Failed",
	cancelled: "Cancelled",
};

// A proposal inside a chat with the agent, as the To review card shows its parts rather than a
// description of it: the lead and their post or comment, where writing the proposal stands, and
// its choices with the pick marked, each to copy. Read again with the chat, so a revision the
// agent makes shows here at once.
export function ProposalInChat({ proposalId }: { proposalId: string }) {
	const card = useLoad(() => desktop().proposal(proposalId), proposalId);
	if (card.state === "loading") {
		return <Skeleton className="h-40 w-full rounded-md" label="Loading the suggestions" />;
	}
	if (card.state === "failed") {
		return <p className="text-body-sm text-mute">These suggestions could not load.</p>;
	}
	const { proposal, activity } = card.data;
	return (
		<article className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<Post activity={activity} />
			<p className="border-hairline border-t pt-3 text-body-sm text-mute">
				{STATUS_LABELS[proposal.status]}
			</p>
			<Choices proposal={proposal} />
		</article>
	);
}

function Post({ activity }: { activity: Activity | null }) {
	if (activity === null) return <p className="text-body-sm text-mute">The post is gone.</p>;
	return (
		<>
			<Lead activity={activity} />
			<Answered activity={activity} />
		</>
	);
}

// Its choices, which an unwritten proposal, or a post Xsocial suggests no comment on, has none of.
function Choices({ proposal }: { proposal: Proposal }) {
	if (proposal.choices.length === 0) return null;
	return (
		<ul className="flex flex-col gap-2">
			{proposal.choices.map((choice) => (
				<ChoiceItem key={choice.id} choice={choice} />
			))}
		</ul>
	);
}
