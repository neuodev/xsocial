import { Button, Clamped, Skeleton } from "@xsocial/ui";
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
import { leadLabel, shortDate, upcoming } from "@/format";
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

// What became of a proposal, by its status: Claude's choices to review, the skeleton of those
// being written, why it failed, what was declined, or what was approved and when it publishes.
// Shown on its own card here, and folded under the activity's card in the feed (answer.tsx).
export function Outcome({
	proposal,
	activity,
}: {
	proposal: ProposalData;
	activity: Activity | null;
}) {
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

// Approve queues it a random 20 to 90 minutes after the comments already queued, from 9am to
// 9pm. Post now publishes it on LinkedIn at once, skipping the queue and the hours; both buttons
// hold still while it goes out. Revise with Xsocial opens the agent, the draft naming this
// proposal in its box.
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
	const [posting, setPosting] = useState(false);
	const blocked = text.trim() === "" || posting;
	const approve = (now: boolean) =>
		attempt(() => api.approveProposal({ id: proposal.id, text, now }));
	async function postNow() {
		setPosting(true);
		await approve(true);
		setPosting(false);
	}
	return (
		<div className="flex flex-wrap gap-2">
			<Button variant="primary" disabled={blocked} onClick={() => approve(false)}>
				Approve
			</Button>
			<Button variant="ghost" disabled={blocked} onClick={postNow}>
				<PostNowLabel posting={posting} />
			</Button>
			<Button
				variant="ghost"
				className="flex items-center gap-1.5"
				onClick={() => ask({ draft, proposalId: proposal.id })}
			>
				<AgentIcon />
				Revise with Xsocial
			</Button>
			<Button
				variant="ghost"
				className="ms-auto"
				onClick={() => attempt(() => api.declineProposal(proposal.id))}
			>
				Decline
			</Button>
		</div>
	);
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
				<Button variant="primary" onClick={() => attempt(() => api.retryProposal(proposal.id))}>
					Retry
				</Button>
				<Button variant="ghost" onClick={() => attempt(() => api.declineProposal(proposal.id))}>
					Decline
				</Button>
			</div>
		</div>
	);
}

// What Claude proposed and the user turned down. A proposal declined after failing to be
// written has no choices, so it only says it was declined.
function Declined({ proposal }: { proposal: ProposalData }) {
	return (
		<div className="flex flex-col gap-3">
			<p className="text-body-sm text-mute">You declined these.</p>
			<ChoiceList choices={proposal.choices} />
		</div>
	);
}

function PostNowLabel({ posting }: { posting: boolean }) {
	if (posting) return "Posting…";
	return "Post now";
}

// What was approved, and when it publishes or published; while it waits in the queue, what can
// still be done about it.
function Approved({ proposal }: { proposal: ProposalData }) {
	return (
		<div className="flex flex-col gap-2">
			<When proposal={proposal} />
			<ApprovedText text={proposal.text} />
			<QueuedActions proposal={proposal} />
		</div>
	);
}

// A queued comment can still go out at once, skipping the queue and the hours, or come out of the
// queue: Cancel takes it back to To review with its choices, to approve again or decline. Both
// buttons hold still while it is being posted. The app refuses either once the publisher has
// started sending it, which shows as a toast.
function QueuedActions({ proposal }: { proposal: ProposalData }) {
	const [posting, setPosting] = useState(false);
	if (proposal.status !== "queued") return null;
	async function postNow() {
		setPosting(true);
		await attempt(() => api.publishProposalNow(proposal.id));
		setPosting(false);
	}
	return (
		<div className="mt-2 flex flex-wrap gap-2">
			<Button variant="primary" disabled={posting} onClick={postNow}>
				<PostNowLabel posting={posting} />
			</Button>
			<Button
				variant="ghost"
				disabled={posting}
				title="Take it out of the queue, back to To review"
				onClick={() => attempt(() => api.cancelProposal(proposal.id))}
			>
				Cancel
			</Button>
		</div>
	);
}

// Always set once approved; the null case only satisfies the type.
function ApprovedText({ text }: { text: string | null }) {
	if (text === null) return null;
	return <Clamped text={text} lines={6} className="text-body-md text-ink" />;
}

function When({ proposal }: { proposal: ProposalData }) {
	if (proposal.publishedAt !== null) {
		return <p className="text-body-sm text-mute">Published {upcoming(proposal.publishedAt)}</p>;
	}
	if (proposal.scheduledAt === null) return null;
	return <p className="text-body-sm text-mute">Publishes {upcoming(proposal.scheduledAt)}</p>;
}
