import {
	type ActivityCard,
	type ActivityId,
	type Choice,
	type Draft,
	engageOf,
	isEmpty,
	type Proposal,
	partsOf,
	suggested,
} from "@xsocial/common";
import { Button, Choices, IconButton, ReactionPicker, toast } from "@xsocial/ui";
import { CalendarClock, Check, Copy, Send } from "lucide-react";
import { useState, useTransition } from "react";

import type { Schedule } from "@/panel/views/review/load";
import type { Queue } from "@/panel/views/review/queued";

/** How long "Copied" shows on a copy button after it was pressed, in milliseconds. */
const COPIED_FOR = 2000;

/**
 * What Xsocial suggests for the activity, for the user to choose what goes out and schedule it,
 * as the desktop window's composer does (both start from @xsocial/common's `suggested`), drawn
 * quiet and dense, Linear-style:
 *
 *   Asks a question.                                   ← why Xsocial suggests it
 *   (•) Agreed.                                  PICK  ← its choices: picking one loads it below
 *       Short and warm.                                ← the reason, of the selected one only
 *   ( ) Well put.
 *   ┌──────────────────────────────────────────────┐
 *   │ Agreed.                                      │  ← the comment, sent as written
 *   │ 👍 🎉 🫶 ❤ [💡] 😄 │ ⟳        ⧉  ➤  (Schedule) │  ← reaction and repost (a post only);
 *   └──────────────────────────────────────────────┘     copy, post now, schedule
 *
 * Nothing for an activity Xsocial proposed nothing for. Keyed by when the proposal last changed,
 * so a revision starts it afresh from the new suggestion.
 */
export function Compose({
	card,
	schedule,
	queue,
}: {
	/** The activity, its proposal among it. */
	card: ActivityCard;
	/** Schedules what is composed, or sends it now (load.ts). */
	schedule: Schedule;
	/** Shows what it sends under the card's Scheduled at once, queued (queued.ts). */
	queue: Queue;
}) {
	if (card.proposal === null) return null;
	return (
		<Composing
			key={card.proposal.updatedAt}
			proposal={card.proposal}
			activityId={card.activity.id}
			schedule={schedule}
			queue={queue}
		/>
	);
}

/** What `Composing` and the parts under it take: the proposal, its activity, and how to send. */
type Sending = {
	/** What Xsocial proposed, which the composer starts from and never changes. */
	proposal: Proposal;
	/** The activity it answers. */
	activityId: ActivityId;
	/** Schedules what is composed, or sends it now. */
	schedule: Schedule;
	/** Shows what it sends queued at once. */
	queue: Queue;
};

/** The suggestion's reason, its choices and the box, around the draft being composed. */
function Composing({ proposal, activityId, schedule, queue }: Sending) {
	const [draft, setDraft] = useState<Draft>(() => suggested(proposal));
	const [selected, setSelected] = useState(() => proposal.choices.find((choice) => choice.pick));

	/** Picking one of Xsocial's choices loads its words into the editor, over what was there. */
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
				queue={queue}
			/>
		</div>
	);
}

/**
 * The box the engagement is composed in, as Linear's comment box: the editor, then a toolbar of
 * what goes with it (the reaction and the repost, a post only) and, at its far side, what to do
 * with it. The hairline darkens while the editor has the focus.
 */
function Composer({
	proposal,
	activityId,
	draft,
	onDraft,
	schedule,
	queue,
}: Sending & {
	/** What is composed so far. */
	draft: Draft;
	/** Takes the draft as changed. */
	onDraft: (draft: Draft) => void;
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
				<Actions activityId={activityId} draft={draft} schedule={schedule} queue={queue} />
			</div>
		</div>
	);
}

/** Why Xsocial suggests what it does, in a line; nothing without a reason. */
function Reason({ reason }: { reason: string | undefined }) {
	if (!reason) return null;
	return (
		<p dir="auto" className="text-body-sm text-mute">
			{reason}
		</p>
	);
}

/** The reaction to give the post and the repost; a lead's comment only gets a reply. */
function OnThePost({
	proposal,
	draft,
	onDraft,
}: {
	/** What Xsocial proposed: a comment on a post, or a reply to a comment. */
	proposal: Proposal;
	/** What is composed so far. */
	draft: Draft;
	/** Takes the draft with the reaction or the repost changed. */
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

/**
 * Xsocial's choices of comment, the one picked loaded into the editor; none for a post it suggests
 * no comment on.
 */
function Picks({
	proposal,
	selected,
	onPick,
}: {
	/** What Xsocial proposed, its choices among it. */
	proposal: Proposal;
	/** The choice loaded into the editor; none when Xsocial suggests no comment. */
	selected: Choice | undefined;
	/** Loads a choice into the editor. */
	onPick: (choice: Choice) => void;
}) {
	if (selected === undefined) return null;
	return (
		<Choices group={proposal.id} choices={proposal.choices} selected={selected} onSelect={onPick} />
	);
}

/** What the editor is called, read to screen readers, by what it writes. */
const LABEL_BY_KIND = { comment: "Your comment", reply: "Your reply" };

/** What the editor says while empty, by what it writes. */
const PLACEHOLDER_BY_KIND = {
	comment: "Write a comment… (left empty, none is sent)",
	reply: "Write a reply… (left empty, none is sent)",
};

/**
 * The comment (or reply) as it will go out, to edit: borderless, inside the composer's box,
 * growing with what it holds rather than offering a corner to drag.
 */
function Editor({
	proposal,
	text,
	onText,
}: {
	/** What Xsocial proposed: whether this writes a comment or a reply. */
	proposal: Proposal;
	/** The words as they stand. */
	text: string;
	/** Takes the words as typed. */
	onText: (text: string) => void;
}) {
	return (
		<textarea
			aria-label={LABEL_BY_KIND[proposal.kind]}
			placeholder={PLACEHOLDER_BY_KIND[proposal.kind]}
			dir="auto"
			rows={2}
			value={text}
			onChange={(event) => onText(event.currentTarget.value)}
			className="field-sizing-content min-h-16 resize-none bg-transparent px-3 pt-2.5 pb-1 text-body-md text-ink placeholder:text-faint focus:outline-none"
		/>
	);
}

/**
 * What to do with what was composed, at the toolbar's far side: Copy copies the comment, to post
 * it by hand; Post now sends it at once; Schedule, the card's one labelled primary button, queues
 * it in the app's paced queue.
 *
 * Both are optimistic (queued.ts): the parts show under the card's Scheduled at once, "Queued"
 * (or "Sending now…"), held until the list is read again with their times; why the app refused
 * (scheduling off, in the window's Settings) shows as a toast, and they go. Both ask for something
 * to send first, and rest while one is on its way, so a second press never sends it twice.
 */
function Actions({
	activityId,
	draft,
	schedule,
	queue,
}: Omit<Sending, "proposal"> & {
	/** What is composed, to send. */
	draft: Draft;
}) {
	const [sending, startSending] = useTransition();
	const blocked = sending || isEmpty(draft);

	/**
	 * Shows the draft's parts queued at once, then schedules them, or sends them at once (`now`),
	 * holding until the list is read again; saying why the app refused, if it did.
	 */
	function send(now: boolean) {
		const engage = engageOf(draft);
		startSending(async () => {
			queue({ parts: partsOf(engage), sending: now, at: Date.now() });
			const refused = await schedule({ activityId, engage, now });
			if (refused !== null) toast(refused);
		});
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
				disabled={blocked}
				onClick={() => send(false)}
				className="ms-1"
			>
				Schedule
			</Button>
		</div>
	);
}

/**
 * Copies a comment to paste on LinkedIn; a check for a moment once it is copied. Resting with
 * nothing to copy.
 */
export function CopyButton({ text }: { text: string }) {
	const [copied, setCopied] = useState(false);

	/** Copies the words, then shows the check for `COPIED_FOR`. */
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

/** The copy button's icon: a check once copied, else the copy mark. */
function CopyIcon({ copied }: { copied: boolean }) {
	if (copied) return <Check className="size-4" aria-hidden="true" />;
	return <Copy className="size-4" aria-hidden="true" />;
}
