import {
	type ActivityCard,
	type Choice,
	type Draft,
	engageOf,
	isEmpty,
	type Proposal,
	suggested,
} from "@xsocial/common";
import { Button, Choices, IconButton, ReactionPicker, toast } from "@xsocial/ui";
import { CalendarClock, Check, Copy, Send } from "lucide-react";
import { useState } from "react";

import type { Schedule } from "@/panel/review/load";

// How long "Copied" shows on a copy button after it was pressed.
const COPIED_FOR = 2000;

// What Xsocial suggests for the activity, for the user to choose what goes out and schedule it,
// as the desktop window's composer does (both start from @xsocial/common's `suggested`), drawn
// quiet and dense, Linear-style:
//
//   Asks a question.                                   ← why Xsocial suggests it
//   (•) Agreed.                                  PICK  ← its choices: picking one loads it below
//       Short and warm.                                ← the reason, of the selected one only
//   ( ) Well put.
//   ┌──────────────────────────────────────────────┐
//   │ Agreed.                                      │  ← the comment, sent as written
//   │ 👍 🎉 🫶 ❤ [💡] 😄 │ ⟳        ⧉  ➤  (Schedule) │  ← reaction and repost (a post only);
//   └──────────────────────────────────────────────┘     copy, post now, schedule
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
		<div className="flex flex-col gap-2.5">
			<Reason reason={proposal.suggestion?.reason} />
			<Picks proposal={proposal} selected={selected} onPick={pick} />
			<Composer
				proposal={proposal}
				activityId={activityId}
				draft={draft}
				onDraft={setDraft}
				schedule={schedule}
			/>
		</div>
	);
}

// The box the engagement is composed in, as Linear's comment box: the editor, then a toolbar of
// what goes with it (the reaction and the repost, a post only) and, at its far side, what to do
// with it. The hairline darkens while the editor has the focus.
function Composer({
	proposal,
	activityId,
	draft,
	onDraft,
	schedule,
}: {
	proposal: Proposal;
	activityId: string;
	draft: Draft;
	onDraft: (draft: Draft) => void;
	schedule: Schedule;
}) {
	return (
		<div className="flex flex-col rounded-md border border-hairline transition-colors focus-within:border-mute">
			<Editor
				proposal={proposal}
				text={draft.comment}
				onText={(comment) => onDraft({ ...draft, comment })}
			/>
			<div className="flex flex-wrap items-center gap-1 px-2 pb-2">
				<OnThePost proposal={proposal} draft={draft} onDraft={onDraft} />
				<Actions activityId={activityId} draft={draft} schedule={schedule} />
			</div>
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
			look="bare"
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
		<Choices
			group={proposal.id}
			choices={proposal.choices}
			selected={selected}
			onSelect={onPick}
			look="rows"
		/>
	);
}

// What the editor is called, read to screen readers, and what it says while empty.
const EDITOR_LABELS = { comment: "Your comment", reply: "Your reply" };
const EDITOR_EMPTY = {
	comment: "Write a comment… (left empty, none is sent)",
	reply: "Write a reply… (left empty, none is sent)",
};

// The comment (or reply) as it will go out, to edit: borderless, inside the composer's box,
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

// What to do with what was composed, at the toolbar's far side: Copy copies the comment, to post
// it by hand; Post now sends it at once; Schedule, the card's one labelled primary button,
// queues it in the app's paced queue, spinning as it goes. Post now and Schedule ask for
// something to send first, and hold still while one goes; why the app refused (scheduling off,
// in the window's Settings) shows as a toast, the composer staying as it was.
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
	const blocked = busy || isEmpty(draft);

	// Schedules the draft, or sends it at once (`now`), saying why it could not.
	async function send(now: boolean) {
		setBusy(true);
		const refused = await schedule({ activityId, engage: engageOf(draft), now });
		setBusy(false);
		if (refused !== null) toast(refused);
	}

	return (
		<div className="ms-auto flex items-center gap-1">
			<CopyButton text={draft.comment} />
			<IconButton
				label="Post now"
				hint="Sends it on LinkedIn at once, skipping the queue."
				icon={<Send aria-hidden="true" />}
				size="sm"
				disabled={blocked}
				onClick={() => send(true)}
			/>
			<Button
				variant="primary"
				icon={<CalendarClock aria-hidden="true" />}
				busy={busy}
				disabled={blocked}
				onClick={() => send(false)}
				className="ms-1"
			>
				Schedule
			</Button>
		</div>
	);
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
			size="sm"
			disabled={text.trim() === ""}
			onClick={copy}
		/>
	);
}

function CopyIcon({ copied }: { copied: boolean }) {
	if (copied) return <Check className="size-4" aria-hidden="true" />;
	return <Copy className="size-4" aria-hidden="true" />;
}
