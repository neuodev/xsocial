import {
	type ActivityCard,
	type Choice,
	type Draft,
	engageOf,
	isEmpty,
	type Proposal,
	suggested,
} from "@xsocial/common";
import { Button, Choices, IconButton, ReactionPicker } from "@xsocial/ui";
import { CalendarClock, Check, Copy, Send } from "lucide-react";
import { useState } from "react";

import type { Schedule } from "@/panel/review/load";

// How long "Copied" shows on a copy button after it was pressed.
const COPIED_FOR = 2000;

// What Xsocial suggests for the activity, for the user to choose what goes out and schedule it,
// as the desktop window's composer does (both start from @xsocial/common's `suggested`):
//
//   Asks a question.                                ← why Xsocial suggests it, in a line
//   (👍 🎉 🫶 ❤ [💡] 😄)  [⟳]                       ← the reaction and the repost: a post only
//   (•) Agreed.           MY PICK Short.            ← its choices: picking one loads it below
//   ( ) Well put.         Warm.
//   [Agreed.________________________]               ← the comment, sent as written; empty, none
//   (🗓 Schedule) (➤) (⧉)                            ← queue it, post it now, copy the comment
//
// Nothing for an activity Xsocial proposed nothing for. Keyed by when the proposal last changed,
// so a revision starts it afresh from the new suggestion.
export function Compose({ card, schedule }: { card: ActivityCard; schedule: Schedule }) {
	const { proposal } = card;
	if (proposal === null) return null;
	return (
		<Composing
			key={proposal.updatedAt}
			proposal={proposal}
			activityId={card.activity.id}
			schedule={schedule}
		/>
	);
}

function Composing({
	proposal,
	activityId,
	schedule,
}: {
	proposal: Proposal;
	activityId: string;
	schedule: Schedule;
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
			<Reason reason={proposal.suggestion?.reason} />
			<OnThePost proposal={proposal} draft={draft} onDraft={setDraft} />
			<Picks proposal={proposal} selected={selected} onPick={pick} />
			<Editor
				proposal={proposal}
				text={draft.comment}
				onText={(comment) => setDraft({ ...draft, comment })}
			/>
			<Actions activityId={activityId} draft={draft} schedule={schedule} />
		</div>
	);
}

// Why Xsocial suggests what it does, in a line.
function Reason({ reason }: { reason: string | undefined }) {
	if (!reason) return null;
	return (
		<p dir="auto" className="text-body-sm text-mute">
			{reason}
		</p>
	);
}

// The reaction to give the post and the repost; a lead's comment only gets a reply.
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

// Xsocial's choices of comment, the one picked loaded into the editor; none for a post it
// suggests no comment on.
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

const EDITOR_LABELS = { comment: "Your comment", reply: "Your reply" };

// The comment (or reply) as it will go out, to edit; left empty, none is sent.
function Editor({
	proposal,
	text,
	onText,
}: {
	proposal: Proposal;
	text: string;
	onText: (text: string) => void;
}) {
	const id = `compose-${proposal.id}`;
	return (
		<div className="flex flex-col gap-2">
			<label htmlFor={id} className="text-label-sm text-ink">
				{EDITOR_LABELS[proposal.kind]}
				<span className="text-body-sm text-mute"> · left empty, none is sent</span>
			</label>
			<textarea
				id={id}
				dir="auto"
				rows={3}
				value={text}
				onChange={(event) => onText(event.currentTarget.value)}
				className="rounded-sm border border-hairline bg-canvas-elevated p-3 text-body-md text-ink focus:border-mute focus:outline-none"
			/>
		</div>
	);
}

// Schedule, the card's one labelled primary button, queues what was composed in the app's paced
// queue, spinning as it goes; Post now sends it at once; Copy copies the comment, to post it by
// hand. Schedule and Post now ask for something to send first, and hold still while one goes;
// why the app refused (scheduling off, in the window's Settings) shows under them.
function Actions({
	activityId,
	draft,
	schedule,
}: {
	activityId: string;
	draft: Draft;
	schedule: Schedule;
}) {
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const blocked = busy || isEmpty(draft);

	// Schedules the draft, or sends it at once (`now`), keeping why it could not.
	async function send(now: boolean) {
		setBusy(true);
		setError(await schedule({ activityId, engage: engageOf(draft), now }));
		setBusy(false);
	}

	return (
		<div className="flex flex-col gap-2">
			<div className="flex flex-wrap items-center gap-2">
				<Button
					variant="primary"
					icon={<CalendarClock aria-hidden="true" />}
					busy={busy}
					disabled={blocked}
					onClick={() => send(false)}
				>
					Schedule
				</Button>
				<IconButton
					label="Post now"
					hint="Sends it on LinkedIn at once, skipping the queue."
					icon={<Send className="size-4" aria-hidden="true" />}
					tone="outline"
					disabled={blocked}
					onClick={() => send(true)}
				/>
				<CopyButton text={draft.comment} />
			</div>
			<Refused error={error} />
		</div>
	);
}

// Why the app refused to schedule it, in the error's red; nothing once it did.
function Refused({ error }: { error: string | null }) {
	if (error === null) return null;
	return <p className="text-body-sm text-error">{error}</p>;
}

// Copies a comment to paste on LinkedIn; a check for a moment once it is copied. Held still with
// nothing to copy.
export function CopyButton({ text }: { text: string }) {
	const [copied, setCopied] = useState(false);
	async function copy() {
		await navigator.clipboard.writeText(text);
		setCopied(true);
		setTimeout(() => setCopied(false), COPIED_FOR);
	}
	return (
		<IconButton
			label={copied ? "Copied" : "Copy"}
			icon={<CopyIcon copied={copied} />}
			tone="outline"
			disabled={text.trim() === ""}
			onClick={copy}
		/>
	);
}

function CopyIcon({ copied }: { copied: boolean }) {
	if (copied) return <Check className="size-4" aria-hidden="true" />;
	return <Copy className="size-4" aria-hidden="true" />;
}
