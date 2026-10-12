import { Clamped, IconButton, Skeleton } from "@xsocial/ui";
import { Check, MessageSquareOff, RotateCcw, Send, Undo2, X } from "lucide-react";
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
import { PlanActions, PostActions, Scheduled, Suggestion } from "@/components/proposals/engage";
import { Transcript } from "@/components/proposals/transcript";
import { ago, date, leadLabel, shortDate } from "@/format";
import { useAgent } from "@/hooks/agent";

// One proposal: the lead's post or comment it answers, as the feed shows it, then what became of
// it, which depends on its status.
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

// What approving will do, to change before approving: for a post, its reaction and repost, and
// Claude's three comments when it will comment, its pick loaded into an editor. Picking another
// choice loads it instead, replacing any edit. A post Claude or the user chose not to comment on
// has no comments, so approving sends only its reaction and repost. A reply always has its
// choices, a pick among them (the native side refuses one without); should one arrive without,
// it says so.
function Review({ proposal, draft }: { proposal: ProposalData; draft: string }) {
	if (proposal.choices.length === 0 && proposal.kind === "comment") {
		return <Uncommented proposal={proposal} draft={draft} />;
	}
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
			<Scheduled proposal={proposal} />
			<ReviewActions proposal={proposal} text={text} draft={draft} />
		</div>
	);
}

// A post without comments: what Xsocial suggests, what is due on its own, and the actions.
function Uncommented({ proposal, draft }: { proposal: ProposalData; draft: string }) {
	return (
		<div className="flex flex-col gap-4">
			<Suggestion suggestion={proposal.suggestion} />
			<Scheduled proposal={proposal} />
			<ReviewActions proposal={proposal} text={null} draft={draft} />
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
//   [✓ Approve] [➤ Post now] [👍 Reacts with Like] [⟳ Repost] [⊘ Remove comment] [✦ Revise]  [✕ Decline]
//
// Approve queues everything the proposal will do, each part a random 10 to 20 minutes after the
// one before, from 9am to 9pm: the reaction, the repost, then the comment (`text`, the editor's;
// null for a post without comments). Post now sends all of it at once instead, skipping the queue
// and the hours. The reaction and repost buttons change what approving does (engage.tsx); Remove
// comment drops the comments of a post, so approving sends none. Revise opens the agent, its
// draft naming this proposal. The buttons hold still while something goes out.
function ReviewActions({
	proposal,
	text,
	draft,
}: {
	proposal: ProposalData;
	text: string | null;
	draft: string;
}) {
	const ask = useAgent();
	const [busy, run] = useBusy();
	const blocked = text?.trim() === "" || busy;
	const approve = (now: boolean) => run(() => api.approveProposal({ id: proposal.id, text, now }));
	return (
		<div className="flex flex-wrap items-center gap-2">
			<IconButton
				label="Approve"
				hint={`Queues ${sending(proposal, text)} to go out later, each 10 to 20 minutes after the one before, between 9am and 9pm.`}
				icon={<Check className={ICON} aria-hidden="true" />}
				tone="primary"
				disabled={blocked}
				onClick={() => approve(false)}
			/>
			<IconButton
				label="Post now"
				hint={`Sends ${sending(proposal, text)} on LinkedIn at once, skipping the queue and the hours.`}
				icon={<Send className={ICON} aria-hidden="true" />}
				tone="outline"
				disabled={blocked}
				onClick={() => approve(true)}
			/>
			<PlanActions proposal={proposal} busy={busy} run={run} />
			<RemoveComment proposal={proposal} text={text} busy={busy} run={run} />
			<IconButton
				label="Revise with Xsocial"
				hint="Opens a chat with Xsocial about this suggestion, to rewrite its comments or write one after all."
				icon={<AgentIcon />}
				tone="outline"
				onClick={() => ask({ draft, proposalId: proposal.id })}
			/>
			<IconButton
				label="Decline"
				hint="Sends nothing and moves it to Declined. You can still react or repost from there."
				icon={<X className={ICON} aria-hidden="true" />}
				tone="outline"
				disabled={busy}
				className="ms-auto"
				onClick={() => attempt(() => api.declineProposal(proposal.id))}
			/>
		</div>
	);
}

// What approving sends, for its buttons' hints:
//
// | proposal                              | sending                                 |
// | ------------------------------------- | --------------------------------------- |
// | a post: like, a repost, a comment     | `its reaction, its repost and your comment` |
// | a post: like, no comment              | `its reaction`                          |
// | a reply                               | `your reply`                            |
function sending(proposal: ProposalData, text: string | null): string {
	if (proposal.kind === "reply") return "your reply";
	const parts = [
		proposal.plannedReaction === null ? null : "its reaction",
		proposal.plannedRepost ? "its repost" : null,
		text === null ? null : "your comment",
	].filter((part) => part !== null);
	if (parts.length === 0) return "nothing";
	return parts.join(", ").replace(/, ([^,]*)$/, " and $1");
}

// Drops the comments of a post in review, so approving sends only its reaction and repost; for
// a post with comments only (a reply is only its comment, so it is declined instead).
function RemoveComment({
	proposal,
	text,
	busy,
	run,
}: {
	proposal: ProposalData;
	text: string | null;
	busy: boolean;
	run: (action: () => Promise<unknown>) => Promise<void>;
}) {
	if (proposal.kind !== "comment" || text === null) return null;
	return (
		<IconButton
			label="Remove comment"
			hint="Drops the comments, so approving sends only the reaction and the repost. Revise with Xsocial to write new ones."
			icon={<MessageSquareOff className={ICON} aria-hidden="true" />}
			tone="outline"
			disabled={busy}
			onClick={() => run(() => api.removeComment(proposal.id))}
		/>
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

// Why it failed, in the app's words, with a retry from the step that failed.
function Failed({ proposal }: { proposal: ProposalData }) {
	return (
		<div className="flex flex-col gap-3">
			<p className="text-body-md text-error">{proposal.error}</p>
			<div className="flex gap-2">
				<IconButton
					label="Retry"
					hint="Tries again from the step that failed: writing the suggestion, or sending what was approved and is not out yet."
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

// What Claude proposed and the user turned down, then reacted to or reposted from here, at once.
// A proposal declined without comments (after failing to be written, or for a post Claude
// suggested no comment on) only says it was declined.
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

// What was approved: when its comment was published, the comment, and what is still due, then
// what can still be done: a queued proposal can go out at once or come out of the queue; a
// published post can be reacted to or reposted again, at once.
function Approved({ proposal }: { proposal: ProposalData }) {
	const [busy, run] = useBusy();
	return (
		<div className="flex flex-col gap-2">
			<When proposal={proposal} />
			<ApprovedText text={proposal.text} />
			<Scheduled proposal={proposal} />
			<div className="mt-2 flex flex-wrap gap-2">
				<QueuedActions proposal={proposal} busy={busy} run={run} />
				<PostActions proposal={proposal} busy={busy} run={run} />
			</div>
		</div>
	);
}

// A queued proposal: Post now sends what it has left at once, skipping the queue and the
// hours; Cancel takes it back to To review with its choices, to change and approve again or
// decline. The app refuses either once the publisher has started sending a part of it, which
// shows as a toast.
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
				hint="Sends what it has left on LinkedIn at once, instead of at its times."
				icon={<Send className={ICON} aria-hidden="true" />}
				tone="primary"
				disabled={busy}
				onClick={() => run(() => api.publishProposalNow(proposal.id))}
			/>
			<IconButton
				label="Cancel"
				hint="Takes it out of the queue, back to To review, to change it. What already went out stays."
				icon={<Undo2 className={ICON} aria-hidden="true" />}
				tone="outline"
				disabled={busy}
				onClick={() => run(() => api.cancelProposal(proposal.id))}
			/>
		</>
	);
}

// The approved comment; none for a post approved without one.
function ApprovedText({ text }: { text: string | null }) {
	if (text === null) return null;
	return <Clamped text={text} lines={6} className="text-body-md text-ink" />;
}

// When the comment was published, relative to now ("Published 3 hr. ago"), the exact time on
// hover; what is still due shows below it (Scheduled). A post published without a comment says
// so.
function When({ proposal }: { proposal: ProposalData }) {
	if (proposal.publishedAt !== null) {
		return (
			<p className="text-body-sm text-mute" title={date(proposal.publishedAt)}>
				Published {ago(proposal.publishedAt, Date.now())}
			</p>
		);
	}
	if (proposal.status === "published") {
		return <p className="text-body-sm text-mute">Done, without a comment.</p>;
	}
	return null;
}
