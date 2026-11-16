import { ChoiceList, IconButton, Skeleton } from "@xsocial/ui";
import { RotateCcw, X } from "lucide-react";
import { startTransition, useOptimistic } from "react";

import { type Activity, api, type ProposalCard, type Proposal as ProposalData } from "@/api";
import { ActivityBody } from "@/components/feed/activity";
import { Composer } from "@/components/feed/composer";
import { Settle } from "@/components/feed/settle";
import { Transcript } from "@/components/proposals/transcript";
import { useItem } from "@/hooks/optimistic/item";

/**
 * One proposal: the lead's post or comment it answers, as the feed shows it, then where writing
 * it stands.
 */
export function Proposal({ card }: { card: ProposalCard }) {
	return (
		<article className="rounded-md border border-hairline bg-canvas-elevated px-5 py-4">
			<Answered card={card} />
			<div className="mt-4 border-hairline border-t pt-4">
				<Outcome proposal={card.proposal} activity={card.activity} />
			</div>
		</article>
	);
}

/** The post or comment the proposal answers; "The post is gone." for one no longer there. */
function Answered({ card }: { card: ProposalCard }) {
	if (card.activity === null) return <p className="text-body-md text-mute">The post is gone.</p>;
	return <ActivityBody activity={card.activity} />;
}

/**
 * Where writing a proposal stands: the skeleton of what is on its way with Cancel, why it failed
 * or that it was cancelled with Retry, or what Xsocial wrote, to compose the engagement from
 * (composer.tsx). A written proposal whose activity is gone, which the app never deletes, only
 * lists its choices. Shown on its own card here, and folded under the activity's card in the
 * feed (answer.tsx).
 *
 * Retry and Cancel are optimistic (hooks/optimistic/item.ts): Retry shows the skeleton at once,
 * Cancel takes the card off Writing (elsewhere, shows it cancelled), each held until the list
 * loads again; a refusal toasts, and the reload shows it as it was.
 */
export function Outcome({
	proposal,
	activity,
}: {
	/** The proposal, as last loaded. */
	proposal: ProposalData;
	/** The post or comment it answers; null for one gone. */
	activity: Activity | null;
}) {
	const item = useItem();
	const [status, showStatus] = useOptimistic(proposal.status);

	/** Shows the skeleton at once, then asks the app to write the proposal again. */
	function retry() {
		startTransition(async () => {
			showStatus("writing");
			await item.hold(api.retryProposal(proposal.id));
		});
	}

	/** Shows it cancelled, or off the list, at once, then asks the app to stop writing it. */
	function cancel() {
		startTransition(async () => {
			showStatus("cancelled");
			await item.leave(api.cancelProposal(proposal.id));
		});
	}

	if (status === "writing") return <Writing onCancel={cancel} />;
	if (status === "failed") {
		return <Failed proposal={proposal} activity={activity} onRetry={retry} />;
	}
	if (status === "cancelled") return <Cancelled activity={activity} onRetry={retry} />;
	if (activity === null) return <ChoiceList choices={proposal.choices} />;
	return <Composer key={proposal.updatedAt} proposal={proposal} activity={activity} />;
}

/**
 * The suggestion on its way, in the shape of three choices, with Cancel; Claude writes one
 * proposal at a time, so this can take a few minutes behind others.
 *
 *   [ ░░░░░░░░░░ ]
 *   [ ░░░░░░░░░░ ]
 *   [ ░░░░░░░░░░ ]
 *   (×)
 */
function Writing({ onCancel }: { /** Stops writing it. */ onCancel: () => void }) {
	return (
		<div className="flex flex-col gap-3">
			<div className="flex flex-col gap-2">
				<Skeleton className="h-16 w-full" label="Xsocial is writing its suggestion" />
				<Skeleton className="h-16 w-full" />
				<Skeleton className="h-16 w-full" />
			</div>
			<div className="flex gap-2">
				<IconButton
					label="Cancel"
					hint="Stops writing this suggestion. Retry writes it again."
					icon={<X className="size-4" aria-hidden="true" />}
					tone="outline"
					onClick={onCancel}
				/>
			</div>
		</div>
	);
}

/**
 * Cancelled before it was written, with a retry, which writes it again, and Settled.
 *
 *   Suggestion cancelled.
 *   (↻) (✓)
 */
function Cancelled({
	activity,
	onRetry,
}: {
	/** The post or comment it answers; null for one gone, which leaves nothing to settle. */
	activity: Activity | null;
	/** Writes the proposal again. */
	onRetry: () => void;
}) {
	return (
		<div className="flex flex-col gap-3">
			<p className="text-body-md text-mute">Suggestion cancelled.</p>
			<div className="flex gap-2">
				<Retry onRetry={onRetry} />
				<GiveUp activity={activity} />
			</div>
		</div>
	);
}

/** Retry, which writes the proposal again. */
function Retry({ onRetry }: { /** Writes the proposal again. */ onRetry: () => void }) {
	return (
		<IconButton
			label="Retry"
			hint="Writes the suggestion again."
			icon={<RotateCcw className="size-4" aria-hidden="true" />}
			tone="outline"
			onClick={onRetry}
		/>
	);
}

/**
 * Why writing it failed, in the app's words, with a retry, which writes it again, and Settled,
 * which gives up on it: the user engages with the post on their own, or not at all, and it
 * leaves Writing. With the advanced setting on, the transcript follows, to see where it went
 * wrong (a written one has it in the composer's toolbar instead).
 *
 *   The suggestions were refused: choice 1 breaks userInstructions: …
 *   (↻) (✓) {}
 */
function Failed({
	proposal,
	activity,
	onRetry,
}: {
	/** The proposal that failed, its error in the app's words. */
	proposal: ProposalData;
	/** The post or comment it answers; null for one gone, which leaves nothing to settle. */
	activity: Activity | null;
	/** Writes the proposal again. */
	onRetry: () => void;
}) {
	return (
		<div className="flex flex-col gap-3">
			<p className="text-body-md text-error">{proposal.error}</p>
			<div className="flex gap-2">
				<Retry onRetry={onRetry} />
				<GiveUp activity={activity} />
				<Transcript proposalId={proposal.id} size="md" />
			</div>
		</div>
	);
}

/**
 * Settled, for a failure whose post is still there and not settled yet: in the feed, where
 * settled activities show too, an activity settled already has nothing left to settle.
 */
function GiveUp({ activity }: { activity: Activity | null }) {
	if (activity === null || activity.settledAt !== null) return null;
	return (
		<Settle
			activityId={activity.id}
			hint="Takes it off Writing without a suggestion: you engage with it on your own, or not at all. What is scheduled for it still goes out."
		/>
	);
}
