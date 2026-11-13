import { type Draft, engageOf, isEmpty, suggested } from "@xsocial/common";
import {
	AgentIcon,
	Button,
	Choices,
	IconButton,
	ReactionPicker,
	revisionDraft,
	Tooltip,
	useAgent,
} from "@xsocial/ui";
import { CalendarClock, Send } from "lucide-react";
import { type ReactNode, useState } from "react";

import { type Activity, api, type Choice, type Proposal, toastFailure } from "@/api";
import { Suggestion } from "@/components/proposals/suggestion";
import { Transcript } from "@/components/proposals/transcript";
import { leadLabel } from "@/format";

// The engagement the user composes for an activity, from what Xsocial suggests, and schedules,
// drawn quiet and dense, Linear-style, as the extension's card draws it:
//
//   ✦ Xsocial suggests reacting with Insightful and commenting: Asks a question.
//   (•) Agreed.                                               PICK  ← Xsocial's choices: picking
//       Short and warm.                                             one loads it below, its
//   ( ) Well put.                                                   reason under the one picked
//   ┌────────────────────────────────────────────────────────────┐
//   │ Agreed.                                                    │  ← sent as written; left
//   │ 👍 🎉 🫶 ❤ [💡] 😄 │ ⟳              {}  ✦  ➤  (🗓 Schedule) │    empty, no comment
//   └────────────────────────────────────────────────────────────┘
//                                                           [more]  ← the review's: Archive, …
//
// Nothing is written on the proposal: it stays what Xsocial proposed, and what goes out is a
// schedule of its own (Schedules). The composer starts from the suggestion (@xsocial/common's
// engage.ts, which the extension's card shares). Its box is the card's white, so it lifts off
// the feed card's footer band, a step down (answer.tsx). `more` is a line of its own under the box, at
// its far side: the review puts Archive, Snooze and Settle there. `pinned` keeps that line at the
// foot of what scrolls (the inbox's activity open), so it is always at hand.
export function Composer({
	proposal,
	activity,
	more,
	pinned = false,
}: {
	proposal: Proposal;
	activity: Activity;
	more?: ReactNode;
	pinned?: boolean;
}) {
	const [draft, setDraft] = useState<Draft>(() => suggested(proposal));
	const [selected, setSelected] = useState(() => proposal.choices.find((choice) => choice.pick));

	// Picking one of Xsocial's choices loads its words into the editor, over what was there.
	function pick(choice: Choice) {
		setSelected(choice);
		setDraft({ ...draft, comment: choice.text });
	}

	return (
		<div className="flex flex-col gap-3">
			<Suggestion suggestion={proposal.suggestion} />
			<Picks proposal={proposal} selected={selected} onPick={pick} />
			<div className="flex flex-col rounded-md border border-hairline bg-canvas-elevated transition-colors focus-within:border-mute">
				<Editor
					proposal={proposal}
					text={draft.comment}
					onText={(comment) => setDraft({ ...draft, comment })}
				/>
				<div className="flex flex-wrap items-center gap-1 px-2 pb-2">
					<OnThePost proposal={proposal} draft={draft} onDraft={setDraft} />
					<Actions proposal={proposal} activity={activity} draft={draft} />
				</div>
			</div>
			<More more={more} pinned={pinned} />
		</div>
	);
}

// The reaction to give the post and the repost, as small icons in the composer's toolbar
// (@xsocial/ui's `ReactionPicker`, bare). A post only: a lead's comment only gets a reply.
function OnThePost({
	proposal,
	draft,
	onDraft,
}: {
	proposal: Proposal;
	draft: Draft;
	onDraft: (draft: Draft) => void;
}) {
	if (proposal.kind !== "comment") return null;
	return (
		<ReactionPicker
			reaction={draft.reaction}
			repost={draft.repost}
			onReaction={(reaction) => onDraft({ ...draft, reaction })}
			onRepost={(repost) => onDraft({ ...draft, repost })}
		/>
	);
}

// Xsocial's choices of comment as quiet rows, the picked one loaded into the editor. None for a
// post Xsocial suggests no comment on.
function Picks({
	proposal,
	selected,
	onPick,
}: {
	proposal: Proposal;
	selected: Choice | undefined;
	onPick: (choice: Choice) => void;
}) {
	if (selected === undefined) return null;
	return (
		<Choices group={proposal.id} choices={proposal.choices} selected={selected} onSelect={onPick} />
	);
}

// What the editor is called, read to screen readers, and what it says while empty.
const EDITOR_LABELS = { comment: "Your comment", reply: "Your reply" };
const EDITOR_EMPTY = {
	comment: "Write a comment… (left empty, none is sent)",
	reply: "Write a reply… (left empty, none is sent)",
};

// The comment (or reply) as it will go out, to edit: borderless inside the composer's box,
// growing with what it holds rather than offering a corner to drag.
function Editor({
	proposal,
	text,
	onText,
}: {
	proposal: Proposal;
	text: string;
	onText: (text: string) => void;
}) {
	return (
		<textarea
			aria-label={EDITOR_LABELS[proposal.kind]}
			placeholder={EDITOR_EMPTY[proposal.kind]}
			dir="auto"
			rows={2}
			value={text}
			onChange={(event) => onText(event.currentTarget.value)}
			className="field-sizing-content min-h-16 resize-none bg-transparent px-3 pt-2.5 pb-1 text-body-md text-ink placeholder:text-faint focus:outline-none"
		/>
	);
}

// What to do with what was composed, at the toolbar's far side: the transcript of how Xsocial
// wrote the suggestion, with the advanced setting on (transcript.tsx); Revise opens the agent,
// its draft naming this suggestion; Post now sends it at once; Schedule, the primary action, the one
// labelled, paces it in the queue, each part 10 to 20 minutes after the one before, at any hour,
// spinning as it goes. Post now and Schedule hold still while one goes, and ask for something
// to send first.
//
//   {}  ✦  ➤  (🗓 Schedule)
function Actions({
	proposal,
	activity,
	draft,
}: {
	proposal: Proposal;
	activity: Activity;
	draft: Draft;
}) {
	const ask = useAgent();
	const [busy, setBusy] = useState(false);
	const blocked = busy || isEmpty(draft);

	// Schedules the draft, or sends it at once (`now`); a refusal shows as a toast (`toastFailure`).
	async function schedule(now: boolean) {
		setBusy(true);
		const engage = engageOf(draft);
		await toastFailure(api.scheduleEngagement({ activityId: activity.id, engage, now }));
		setBusy(false);
	}

	return (
		<div className="ms-auto flex items-center gap-1">
			<Transcript proposalId={proposal.id} size="sm" />
			<IconButton
				label="Revise with Xsocial"
				hint="Opens a chat with Xsocial about this suggestion, to rewrite its comments."
				icon={<AgentIcon />}
				size="sm"
				onClick={() => ask(revision(proposal, activity))}
			/>
			<IconButton
				label="Post now"
				hint="Sends it on LinkedIn at once, skipping the queue and the hours."
				icon={<Send aria-hidden="true" />}
				size="sm"
				disabled={blocked}
				onClick={() => schedule(true)}
			/>
			<Tooltip
				label="Schedule"
				hint="Queues it to go out later, each part 10 to 20 minutes after the one before, at any hour."
			>
				<Button
					variant="primary"
					icon={<CalendarClock aria-hidden="true" />}
					busy={busy}
					disabled={blocked}
					onClick={() => schedule(false)}
					className="ms-1"
				>
					Schedule
				</Button>
			</Tooltip>
		</div>
	);
}

// The line under the composer holding `more` at its far side, pinned to the foot of what
// scrolls, over a hairline, as wide as the inbox's page (its 2rem sides); in the flow when not
// pinned; nothing without `more`.
function More({ more, pinned }: { more: ReactNode; pinned: boolean }) {
	if (more === undefined) return null;
	return <div className={`flex justify-end ${morePlace(pinned)}`}>{more}</div>;
}

function morePlace(pinned: boolean): string {
	if (!pinned) return "";
	return "sticky bottom-0 -mx-8 border-hairline border-t bg-canvas-elevated px-8 py-3";
}

// What Revise with Xsocial opens the agent with: the line naming what to revise (`revisionDraft`),
// and the proposal attached.
function revision(proposal: Proposal, activity: Activity) {
	const lead = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	return { draft: revisionDraft({ proposal, activity, lead }), proposalId: proposal.id };
}
