import { Skeleton } from "@xsocial/ui";

import { api } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Proposal } from "@/components/proposals/proposal";
import { useCommand } from "@/hooks/command";

// Writing: the activities Xsocial is writing its suggestion for, each with the skeleton of what is
// on its way, then those it failed to write, with why and Retry. Once written, an activity moves
// to To review.
export function Writing() {
	const [writing] = useCommand(() => api.proposals("writing"));
	const [failed] = useCommand(() => api.proposals("failed"));
	if (writing.state === "loading" || failed.state === "loading") return <WritingSkeleton />;
	if (writing.state === "failed" || failed.state === "failed") {
		return <Unavailable what="what Xsocial is writing" />;
	}
	const cards = [...writing.data, ...failed.data];
	if (cards.length === 0) {
		return (
			<p className="py-12 text-center text-body-md text-mute">
				Xsocial is not writing anything right now.
			</p>
		);
	}
	return (
		<div className="flex flex-col gap-4">
			{cards.map((card) => (
				<Proposal key={card.proposal.id} card={card} />
			))}
		</div>
	);
}

function WritingSkeleton() {
	return (
		<div className="flex flex-col gap-4">
			<Skeleton className="h-64 w-full rounded-md" label="Loading what Xsocial is writing" />
		</div>
	);
}
