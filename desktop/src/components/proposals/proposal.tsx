import { Clamped, IconButton, Skeleton } from "@xsocial/ui";
import { Check, RotateCcw, Send, Undo2, X } from "lucide-react";
import { useState } from "react";

import {
	type Activity,
	api,
	attempt,
	type Choice,
	type ProposalCard,
	type Proposal as ProposalData,
} from "@/api";
import { AgentIcon } from "@/components/agent/icon";
import { ActivityBody } from "@/components/feed/activity";
import { ChoiceList, Choices } from "@/components/proposals/choices";
import { Planned, PostActions, Suggestion } from "@/components/proposals/engage";
import { Transcript } from "@/components/proposals/transcript";
import { ago, ahead, date, leadLabel, shortDate } from "@/format";
import { useAgent } from "@/hooks/agent";

// One proposal: the lead's post or comment it answers, as the feed shows it, then what became of
// it, which depends on its status.
export function Proposal({ card }: { card: ProposalCard }) {
	return (
		<article className="rounded-md border border-hairline bg-canvas-elevated p-5 shadow-whisper">
			<Answered card={card} />
			<div className="mt-5 border-hairline border-t pt-5">
				<Outcome proposal={card.proposal} activity={card.activity} />
			</div>
		</article>
	);
}

function Answered({ card }: { card: ProposalCard }) {
	if (card.activity === null) return <p className="text-body-md text-mute">The post is gone.</p>;
	return <ActivityBody activity={card.activity} isNew={false} />;
}

// What became of a proposal, under the button to its transcript (shown only with the advanced
// setting on): Claude's choices to review, the skeleton of those being written, why it failed,
// what was declined, or what was approved and when it publishes. Shown on its own card here, and
// folded under the activity's card in the feed (answer.tsx).
export function Outcome({
	proposal,
	activity,
}: {
	proposal: ProposalData;
	activity: Activity | null;
}) {
	return (
		<>
			<Transcript proposalId={proposal.id} />
			<ByStatus proposal={proposal} activity={activity} />
		</>
	);
}

function ByStatus({ proposal, activity }: { proposal: ProposalData; activity: Activity | null }) {
	if (proposal.status === "proposed") {
		return <Review proposal={proposal} draft={revisionDraft(proposal, activity)} />;
	}
	if (proposal.status === "writing") return <Writing />;
	if (proposal.status === "failed") return <Failed proposal={proposal} />;
	if (proposal.status === "declined") return <Declined proposal={proposal} />;
	return <Approved proposal={proposal} />;
}

// What Revise with Xsocial starts the agent's chat with: one clean line naming the lead and the
// day of what the suggestions answer, enough for the agent to find it, and nothing quoted from it
// (a quote in another script scrambles the line). The user adds what to change before sending.
//
// | answers                              | draft                                                           |
// | ------------------------------------ | --------------------------------------------------------------- |
// | Mohamed Hatem's comment of 9 Oct     | `Let's revise the suggested replies to Mohamed Hatem's comment from Oct 9. ` |
// | a post with no date                  | `Let's revise the suggested comments on Jane Doe's post. `      |
// | an activity no longer stored         | `Let's revise these suggestions. `                              |
function revisionDraft(proposal: ProposalData, activity: Activity | null): string {
	const what = proposal.kind === "comment" ? "suggested comments on" : "suggested replies to";
	if (activity === null) return "Let's revise these suggestions. ";
	const name = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	const kind = activity.kind === "post" ? "post" : "comment";
	return `Let's revise the ${what} ${name}'s ${kind}${from(activity.occurredAt)}. `;
}

// " from Oct 9", or nothing when the activity has no date.
function from(ms: number | null): string {
	if (ms === null) return "";
	return ` from ${shortDate(ms)}`;
}

// Claude's three choices, its pick loaded into an editor to change before approving. Picking
// another choice loads it instead, replacing any edit. A proposal always has a pick once
// written (the native side refuses one without); should one arrive without, it says so.
function Review({ proposal, draft }: { proposal: ProposalData; draft: string }) {
	const pick = proposal.choices.find((choice) => choice.pick);
	if (pick === undefined) {
		return <p className="text-body-md text-error">Its choices are missing. Decline it.</p>;
	}
	return <Reviewing proposal={proposal} pick={pick} draft={draft} />;
}

function Reviewing({
	proposal,
	pick,
	draft,
}: {
	proposal: ProposalData;
	pick: Choice;
	draft: string;
}) {
	const [selected, setSelected] = useState(pick);
	const [text, setText] = useState(pick.text);

	function select(choice: Choice) {
		setSelected(choice);
		setText(choice.text);
	}

	return (
		<div className="flex flex-col gap-4">
			<Choices
				group={proposal.id}
				choices={proposal.choices}
				selected={selected}
				onSelect={select}
			/>
			<Editor proposal={proposal} text={text} onText={setText} />
			<Suggestion suggestion={proposal.suggestion} />
			<Planned proposal={proposal} />
			<ReviewActions proposal={proposal} text={text} draft={draft} />
		</div>
	);
}

const EDITOR_LABELS = { comment: "Your comment", reply: "Your reply" };

function Editor({
	proposal,
	text,
	onText,
}: {
	proposal: ProposalData;
	text: string;
	onText: (text: string) => void;
}) {
	const id = `editor-${proposal.id}`;
	return (
		<div className="flex flex-col gap-2">
			<label htmlFor={id} className="text-label-sm text-ink">
				{EDITOR_LABELS[proposal.kind]}
			</label>
			<textarea
				id={id}
				dir="auto"
				rows={3}
				value={text}
				onChange={(event) => onText(event.currentTarget.value)}
				className="rounded-sm border border-hairline bg-canvas-elevated p-3 text-body-md text-ink"
			/>
		</div>
	);
}

// The review's actions, as icons named by their tooltips:
//
//   [✓ Approve] [➤ Post now] [👍 React] [⟳ Repost] [✦ Revise with Xsocial]       [✕ Decline]
//
// Approve queues the comment a random 10 to 20 minutes after the ones already queued, from 9am to
// 9pm; Post now publishes it at once, skipping the queue and the hours. React (any of LinkedIn's
// six reactions) and Repost act on the post at once and settle the review without a comment, for
// a post that only deserves that (posts only, not replies; engage.tsx). Revise opens the agent,
// its draft naming this proposal. Whatever Xsocial suggests is ringed in blue. The buttons hold
// still while something goes out.
function ReviewActions({
	proposal,
	text,
	draft,
}: {
	proposal: ProposalData;
	text: string;
	draft: string;
}) {
	const ask = useAgent();
	const [busy, run] = useBusy();
	const blocked = text.trim() === "" || busy;
	const approve = (now: boolean) => run(() => api.approveProposal({ id: proposal.id, text, now }));
	return (
		<div className="flex flex-wrap items-center gap-2">
			<IconButton
				label="Approve"
				hint="Queues your comment to go out later, 10 to 20 minutes after the others, between 9am and 9pm."
				icon={<Check className={ICON} aria-hidden="true" />}
				tone="primary"
				disabled={blocked}
				onClick={() => approve(false)}
			/>
			<IconButton
				label="Post now"
				hint="Publishes your comment on LinkedIn at once, skipping the queue and the hours."
				icon={<Send className={ICON} aria-hidden="true" />}
				tone={commentTone(proposal)}
				disabled={blocked}
				onClick={() => approve(true)}
			/>
			<PostActions proposal={proposal} busy={busy} run={run} />
			<IconButton
				label="Revise with Xsocial"
				hint="Opens a chat to rewrite these three suggestions with you."
				icon={<AgentIcon />}
				tone="outline"
				onClick={() => ask({ draft, proposalId: proposal.id })}
			/>
			<IconButton
				label="Decline"
				hint="Posts nothing and moves it to Declined. You can still react or repost from there."
				icon={<X className={ICON} aria-hidden="true" />}
				tone="outline"
				disabled={busy}
				className="ms-auto"
				onClick={() => attempt(() => api.declineProposal(proposal.id))}
			/>
		</div>
	);
}

const ICON = "size-4";

// Runs one action at a time: `busy` while it goes out, so the buttons hold still. A failure
// shows as a toast (`attempt`).
function useBusy() {
	const [busy, setBusy] = useState(false);
	async function run(action: () => Promise<unknown>) {
		setBusy(true);
		await attempt(action);
		setBusy(false);
	}
	return [busy, run] as const;
}

// Post now is ringed when Xsocial suggests commenting.
function commentTone(proposal: ProposalData) {
	if (proposal.suggestion?.action === "comment") return "accent";
	return "outline";
}

// Three choices on their way, in their shape; Claude writes one proposal at a time, so this can
// take a few minutes behind others.
function Writing() {
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="h-16 w-full" label="Xsocial is writing three choices" />
			<Skeleton className="h-16 w-full" />
			<Skeleton className="h-16 w-full" />
		</div>
	);
}

// Why it failed, in the app's words, with a retry from the step that failed.
function Failed({ proposal }: { proposal: ProposalData }) {
	return (
		<div className="flex flex-col gap-3">
			<p className="text-body-md text-error">{proposal.error}</p>
			<div className="flex gap-2">
				<IconButton
					label="Retry"
					hint="Tries again from the step that failed: writing the suggestions, or publishing the comment."
					icon={<RotateCcw className={ICON} aria-hidden="true" />}
					tone="primary"
					onClick={() => attempt(() => api.retryProposal(proposal.id))}
				/>
				<IconButton
					label="Decline"
					hint="Gives up on it and moves it to Declined."
					icon={<X className={ICON} aria-hidden="true" />}
					tone="outline"
					onClick={() => attempt(() => api.declineProposal(proposal.id))}
				/>
			</div>
		</div>
	);
}

// What Claude proposed and the user turned down, or settled with a like or a repost instead of
// a comment. A proposal declined after failing to be written has no choices, so it only says
// it was declined. The post can still be liked or reposted from here.
function Declined({ proposal }: { proposal: ProposalData }) {
	const [busy, run] = useBusy();
	return (
		<div className="flex flex-col gap-3">
			<p className="text-body-sm text-mute">{settled(proposal)}</p>
			<ChoiceList choices={proposal.choices} />
			<div className="flex gap-2">
				<PostActions proposal={proposal} busy={busy} run={run} />
			</div>
		</div>
	);
}

// How a proposal without a comment was settled:
//
//   reacted and reposted → "You reacted to and reposted the post, without a comment."
//   reacted              → "You reacted to the post, without a comment."
//   neither              → "You declined these."
function settled(proposal: ProposalData): string {
	const done = [
		proposal.reaction !== null ? "reacted to" : null,
		proposal.repostedAt !== null ? "reposted" : null,
	].filter((word) => word !== null);
	if (done.length === 0) return "You declined these.";
	return `You ${done.join(" and ")} the post, without a comment.`;
}

// What was approved, and when it publishes or published, then what can still be done: a queued
// comment can go out at once or come out of the queue, and the post can be liked or reposted.
function Approved({ proposal }: { proposal: ProposalData }) {
	const [busy, run] = useBusy();
	return (
		<div className="flex flex-col gap-2">
			<When proposal={proposal} />
			<ApprovedText text={proposal.text} />
			<div className="mt-2 flex flex-wrap gap-2">
				<QueuedActions proposal={proposal} busy={busy} run={run} />
				<PostActions proposal={proposal} busy={busy} run={run} />
			</div>
		</div>
	);
}

// A queued comment: Post now skips the queue and the hours; Cancel takes it back to To review
// with its choices, to approve again or decline. The app refuses either once the publisher has
// started sending it, which shows as a toast.
function QueuedActions({
	proposal,
	busy,
	run,
}: {
	proposal: ProposalData;
	busy: boolean;
	run: (action: () => Promise<unknown>) => Promise<void>;
}) {
	if (proposal.status !== "queued") return null;
	return (
		<>
			<IconButton
				label="Post now"
				hint="Publishes the comment on LinkedIn at once, instead of at its time."
				icon={<Send className={ICON} aria-hidden="true" />}
				tone="primary"
				disabled={busy}
				onClick={() => run(() => api.publishProposalNow(proposal.id))}
			/>
			<IconButton
				label="Cancel"
				hint="Takes the comment out of the queue, back to To review, to edit it or choose another."
				icon={<Undo2 className={ICON} aria-hidden="true" />}
				tone="outline"
				disabled={busy}
				onClick={() => run(() => api.cancelProposal(proposal.id))}
			/>
		</>
	);
}

// Always set once approved; the null case only satisfies the type.
function ApprovedText({ text }: { text: string | null }) {
	if (text === null) return null;
	return <Clamped text={text} lines={6} className="text-body-md text-ink" />;
}

// When the comment was or will be published, relative to now ("Published 3 hr. ago",
// "Publishes in 40 min."), the exact time on hover.
function When({ proposal }: { proposal: ProposalData }) {
	const now = Date.now();
	if (proposal.publishedAt !== null) {
		return (
			<p className="text-body-sm text-mute" title={date(proposal.publishedAt)}>
				Published {ago(proposal.publishedAt, now)}
			</p>
		);
	}
	if (proposal.scheduledAt === null) return null;
	return (
		<p className="text-body-sm text-mute" title={date(proposal.scheduledAt)}>
			Publishes {ahead(proposal.scheduledAt, now)}
		</p>
	);
}
