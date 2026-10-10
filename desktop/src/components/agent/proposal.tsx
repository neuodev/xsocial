import { type Activity, api } from "@/api";
import { Skeleton } from "@/components/common/skeleton";
import { Unavailable } from "@/components/common/unavailable";
import { ActivityBody } from "@/components/feed/activity";
import { Outcome } from "@/components/proposals/proposal";
import { useCommand } from "@/hooks/command";

// A proposal inside a chat, as the real card rather than a description of it: the lead's post or
// comment, then its choices with the editor and Approve, or what became of it. Read live, so a
// revision the agent makes, or an approval, shows here at once.
export function ProposalInChat({ proposalId }: { proposalId: string }) {
	const [card] = useCommand(() => api.proposal(proposalId), proposalId);
	if (card.state === "loading") {
		return <Skeleton className="h-40 w-full rounded-md" label="Loading the suggestions" />;
	}
	if (card.state === "failed") return <Unavailable what="the suggestions" />;
	if (card.data === null) {
		return <p className="text-body-sm text-mute">These suggestions are no longer there.</p>;
	}
	return (
		<article className="rounded-md border border-hairline bg-canvas-elevated p-4">
			<Answered activity={card.data.activity} />
			<div className="mt-4 border-hairline border-t pt-4">
				<Outcome proposal={card.data.proposal} activity={card.data.activity} />
			</div>
		</article>
	);
}

function Answered({ activity }: { activity: Activity | null }) {
	if (activity === null) return <p className="text-body-sm text-mute">The post is gone.</p>;
	return <ActivityBody activity={activity} isNew={false} />;
}
