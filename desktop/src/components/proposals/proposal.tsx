import { IconButton, Skeleton } from "@xsocial/ui";
import { RotateCcw } from "lucide-react";

import {
	type Activity,
	api,
	attempt,
	type ProposalCard,
	type Proposal as ProposalData,
} from "@/api";
import { ActivityBody } from "@/components/feed/activity";
import { Composer } from "@/components/feed/composer";
import { Settle } from "@/components/feed/settle";
import { ChoiceList } from "@/components/proposals/choices";
import { Transcript } from "@/components/proposals/transcript";

// One proposal: the lead's post or comment it answers, as the feed shows it, then where writing
// it stands.
//
// With the advanced setting on, the transcript's button sits at the end of the line above the
// outcome; the line takes no room without it.
export function Proposal({ card }: { card: ProposalCard }) {
	return (
		<article className="rounded-md border border-hairline bg-canvas-elevated p-5 shadow-whisper">
			<Answered card={card} />
			<div className="mt-5 border-hairline border-t pt-5">
				<div className="flex justify-end">
					<Transcript proposalId={card.proposal.id} />
				</div>
				<Outcome proposal={card.proposal} activity={card.activity} />
			</div>
		</article>
	);
}

function Answered({ card }: { card: ProposalCard }) {
	if (card.activity === null) return <p className="text-body-md text-mute">The post is gone.</p>;
	return <ActivityBody activity={card.activity} />;
}

// Where writing a proposal stands: the skeleton of what is on its way, why it failed with Retry,
// or what Xsocial wrote, to compose the engagement from (composer.tsx). A written proposal whose
// activity is gone, which the app never deletes, only lists its choices. Shown on its own card
// here, and folded under the activity's card in the feed (answer.tsx).
export function Outcome({
	proposal,
	activity,
}: {
	proposal: ProposalData;
	activity: Activity | null;
}) {
	if (proposal.status === "writing") return <Writing />;
	if (proposal.status === "failed") return <Failed proposal={proposal} activity={activity} />;
	if (activity === null) return <ChoiceList choices={proposal.choices} />;
	return <Composer key={proposal.updatedAt} proposal={proposal} activity={activity} />;
}

// The suggestion on its way, in the shape of three choices; Claude writes one proposal at a
// time, so this can take a few minutes behind others.
function Writing() {
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="h-16 w-full" label="Xsocial is writing its suggestion" />
			<Skeleton className="h-16 w-full" />
			<Skeleton className="h-16 w-full" />
		</div>
	);
}

// Why writing it failed, in the app's words, with a retry, which writes it again, and Settled,
// which gives up on it: the user engages with the post on their own, or not at all, and it
// leaves Writing.
//
//   The suggestions were refused: choice 1 breaks userInstructions: …
//   (↻) (✓)
function Failed({ proposal, activity }: { proposal: ProposalData; activity: Activity | null }) {
	return (
		<div className="flex flex-col gap-3">
			<p className="text-body-md text-error">{proposal.error}</p>
			<div className="flex gap-2">
				<IconButton
					label="Retry"
					hint="Writes the suggestion again."
					icon={<RotateCcw className="size-4" aria-hidden="true" />}
					tone="outline"
					onClick={() => attempt(() => api.retryProposal(proposal.id))}
				/>
				<GiveUp activity={activity} />
			</div>
		</div>
	);
}

// Settled, for a failure whose post is still there and not settled yet: in the feed, where
// settled activities show too, an activity settled already has nothing left to settle.
function GiveUp({ activity }: { activity: Activity | null }) {
	if (activity === null || activity.settledAt !== null) return null;
	return (
		<Settle
			activityId={activity.id}
			hint="Takes it off Writing without a suggestion: you engage with it on your own, or not at all. What is scheduled for it still goes out."
		/>
	);
}
