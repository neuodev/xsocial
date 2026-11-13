import { type Draft, engageOf, isEmpty, partsOf, suggested } from "@xsocial/common";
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
import { cva } from "class-variance-authority";
import { CalendarClock, Send } from "lucide-react";
import { type ReactNode, useState, useTransition } from "react";

import { type Activity, api, type Choice, type Proposal } from "@/api";
import { Suggestion } from "@/components/proposals/suggestion";
import { Transcript } from "@/components/proposals/transcript";
import { leadLabel } from "@/format";
import { useItem } from "@/hooks/optimistic/item";
import { useQueue } from "@/hooks/optimistic/queued";

/**
 * The engagement the user composes for an activity, from what Xsocial suggests, and schedules,
 * drawn quiet and dense, Linear-style, as the extension's card draws it:
 *
 *   ✦ Xsocial suggests reacting with Insightful and commenting: Asks a question.
 *   (•) Agreed.                                               PICK  ← Xsocial's choices: picking
 *       Short and warm.                                             one loads it below, its
 *   ( ) Well put.                                                   reason under the one picked
 *   ┌────────────────────────────────────────────────────────────┐
 *   │ Agreed.                                                    │  ← sent as written; left
 *   │ 👍 🎉 🫶 ❤ [💡] 😄 │ ⟳              {}  ✦  ➤  (🗓 Schedule) │    empty, no comment
 *   └────────────────────────────────────────────────────────────┘
 *                                                           [more]  ← the review's: Archive, …
 *
 * Nothing is written on the proposal: it stays what Xsocial proposed, and what goes out is a
 * schedule of its own (Schedules). The composer starts from the suggestion (@xsocial/common's
 * engage.ts, which the extension's card shares). Its box is the card's white, so it lifts off the
 * feed card's footer band, a step down (answer.tsx).
 */
export function Composer({
	proposal,
	activity,
	more,
	pinned = false,
}: {
	/** What Xsocial proposed, which the composer starts from and never changes. */
	proposal: Proposal;
	/** The lead's post or comment it answers. */
	activity: Activity;
	/** A line of its own under the box, at its far side: the review's Archive, Snooze, Settle. */
	more?: ReactNode;
	/** Keeps `more` at the foot of what scrolls (the inbox's activity open), always at hand. */
	pinned?: boolean;
}) {
	const [draft, setDraft] = useState<Draft>(() => suggested(proposal));
	const [selected, setSelected] = useState(() => proposal.choices.find((choice) => choice.pick));

	/** Picking one of Xsocial's choices loads its words into the editor, over what was there. */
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

/**
 * The reaction to give the post and the repost, as small icons in the composer's toolbar
 * (@xsocial/ui's `ReactionPicker`, bare). A post only: a lead's comment only gets a reply.
 */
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
 * Xsocial's choices of comment as quiet rows, the picked one loaded into the editor. None for a
 * post Xsocial suggests no comment on.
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
 * The comment (or reply) as it will go out, to edit: borderless inside the composer's box,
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
 * What to do with what was composed, at the toolbar's far side: the transcript of how Xsocial
 * wrote the suggestion, with the advanced setting on (transcript.tsx); Revise opens the agent, its
 * draft naming this suggestion; Post now sends it at once; Schedule, the primary action, the one
 * labelled, paces it in the queue, each part 10 to 20 minutes after the one before, at any hour.
 *
 * Both are optimistic (hooks/optimistic/queued.ts): the parts show under the activity's Scheduled
 * at once, "Queued" (or "Sending now…"), held until the list loads again with their times; a
 * refusal toasts and takes them off. Both rest while one is on its way, so a second press never
 * sends it twice, and ask for something to send first.
 *
 *   {}  ✦  ➤  (🗓 Schedule)
 */
function Actions({
	proposal,
	activity,
	draft,
}: {
	/** What Xsocial proposed, for its transcript and a revision. */
	proposal: Proposal;
	/** The lead's post or comment it answers. */
	activity: Activity;
	/** What is composed, to send. */
	draft: Draft;
}) {
	const ask = useAgent();
	const item = useItem();
	const queue = useQueue();
	const [sending, startSending] = useTransition();
	const blocked = sending || isEmpty(draft);

	/**
	 * Shows the draft's parts queued at once, then schedules them, or sends them at once (`now`),
	 * holding until the list loads again; a refusal toasts (`toastFailure`).
	 */
	function schedule(now: boolean) {
		const engage = engageOf(draft);
		startSending(async () => {
			queue?.({ parts: partsOf(engage), sending: now, at: Date.now() });
			await item.hold(api.scheduleEngagement({ activityId: activity.id, engage, now }));
		});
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

/**
 * The line holding `more`, at its far side: pinned to the foot of what scrolls, over a hairline,
 * as wide as the inbox's page (its 2rem sides); in the flow when not pinned.
 */
const moreLine = cva("flex justify-end", {
	variants: {
		pinned: {
			true: "sticky bottom-0 -mx-8 border-hairline border-t bg-canvas-elevated px-8 py-3",
			false: "",
		},
	},
});

/** The line under the composer holding `more`; nothing without `more`. */
function More({ more, pinned }: { more: ReactNode; pinned: boolean }) {
	if (more === undefined) return null;
	return <div className={moreLine({ pinned })}>{more}</div>;
}

/**
 * What Revise with Xsocial opens the agent with: the line naming what to revise
 * (`revisionDraft`), and the proposal attached.
 */
function revision(proposal: Proposal, activity: Activity) {
	const lead = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	return { draft: revisionDraft({ proposal, activity, lead }), proposalId: proposal.id };
}
