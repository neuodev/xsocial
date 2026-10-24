import {
	AgentIcon,
	Button,
	IconButton,
	REACTION_LOOKS,
	revisionDraft,
	Tooltip,
	useAgent,
} from "@xsocial/ui";
import { CalendarClock, Repeat2, Send } from "lucide-react";
import { type ReactNode, useState } from "react";

import {
	type Activity,
	api,
	attempt,
	type Choice,
	type Proposal,
	REACTIONS,
	type Reaction,
} from "@/api";
import { type Draft, engageOf, isEmpty, suggested } from "@/components/feed/engage";
import { Choices } from "@/components/proposals/choices";
import { Suggestion } from "@/components/proposals/suggestion";
import { leadLabel } from "@/format";

const ICON = "size-4";

// The engagement the user composes for an activity, from what Xsocial suggests, and schedules:
//
//   ✦ Xsocial suggests reacting with Insightful and commenting: Asks a question.
//   (👍 🎉 🫶 ❤ [💡] 😄)  [⟳]                ← the reaction to give, and the repost: a post only
//   ( ) Agreed.             MY PICK …         ← Xsocial's choices: picking one loads it below
//   ( ) Well put.            …
//   Your comment  [Agreed.______________]     ← sent as written; left empty, no comment
//   [▣ Schedule] [➤ Post now] [✦ Revise with Xsocial]                 [more]
//
// Nothing is written on the proposal: it stays what Xsocial proposed, and what goes out is a
// schedule of its own (Schedules). The composer starts from the suggestion (engage.ts). `more`
// ends the buttons' line, at its far side: the review puts Settle there. `pinned` keeps the
// buttons' line at the foot of what scrolls (the inbox's activity open), so it is always at hand.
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

	function pick(choice: Choice) {
		setSelected(choice);
		setDraft({ ...draft, comment: choice.text });
	}

	return (
		<div className="flex flex-col gap-4">
			<Suggestion suggestion={proposal.suggestion} />
			<OnThePost proposal={proposal} draft={draft} onDraft={setDraft} />
			<Picks proposal={proposal} selected={selected} onPick={pick} />
			<Editor
				proposal={proposal}
				text={draft.comment}
				onText={(comment) => setDraft({ ...draft, comment })}
			/>
			<Actions proposal={proposal} activity={activity} draft={draft} more={more} pinned={pinned} />
		</div>
	);
}

// The reaction to give the post, one of six or none (pressing the chosen one drops it), and the
// repost, on or off. A post only: a lead's comment only gets a reply.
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
	function react(reaction: Reaction) {
		onDraft({ ...draft, reaction: draft.reaction === reaction ? null : reaction });
	}
	return (
		<div className="flex flex-wrap items-center gap-2">
			<fieldset className="flex rounded-full border border-hairline">
				<legend className="sr-only">Reaction</legend>
				{REACTIONS.map((reaction) => (
					<ReactionOption
						key={reaction}
						reaction={reaction}
						chosen={draft.reaction === reaction}
						onPick={react}
					/>
				))}
			</fieldset>
			<IconButton
				label={draft.repost ? "Reposts it" : "Repost too"}
				hint="Reposts the post to your network, with no text of your own. Press to switch."
				icon={<Repeat2 className={ICON} aria-hidden="true" />}
				tone={draft.repost ? "accent" : "outline"}
				aria-pressed={draft.repost}
				onClick={() => onDraft({ ...draft, repost: !draft.repost })}
			/>
		</div>
	);
}

function ReactionOption({
	reaction,
	chosen,
	onPick,
}: {
	reaction: Reaction;
	chosen: boolean;
	onPick: (reaction: Reaction) => void;
}) {
	const { label, Icon } = REACTION_LOOKS[reaction];
	return (
		<IconButton
			label={chosen ? `Reacts with ${label}` : label}
			hint={chosen ? "Press again to send no reaction." : undefined}
			icon={<Icon className={ICON} aria-hidden="true" />}
			tone={chosen ? "accent" : "ghost"}
			aria-pressed={chosen}
			onClick={() => onPick(reaction)}
		/>
	);
}

// Xsocial's choices of comment, the picked one loaded into the editor. None for a post Xsocial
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

function Editor({
	proposal,
	text,
	onText,
}: {
	proposal: Proposal;
	text: string;
	onText: (text: string) => void;
}) {
	const id = `composer-${proposal.id}`;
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
				className="rounded-sm border border-hairline bg-canvas-elevated p-3 text-body-md text-ink"
			/>
		</div>
	);
}

// Schedule paces the engagement in the queue, each part 10 to 20 minutes after the one before,
// from 9am to 9pm; Post now sends it at once. Revise opens the agent, its draft naming this
// suggestion. Schedule, the primary action, is the one labelled, the primary pill, spinning as it
// goes; the rest are icons, named in their tooltips. They hold still while it goes, and ask for
// something to send first.
//
//   (🗓 Schedule) (➤) (✨)                                    ⋯
function Actions({
	proposal,
	activity,
	draft,
	more,
	pinned,
}: {
	proposal: Proposal;
	activity: Activity;
	draft: Draft;
	more: ReactNode;
	pinned: boolean;
}) {
	const ask = useAgent();
	const [busy, setBusy] = useState(false);
	const blocked = busy || isEmpty(draft);
	async function schedule(now: boolean) {
		setBusy(true);
		const engage = engageOf(draft);
		await attempt(() => api.scheduleEngagement({ activityId: activity.id, engage, now }));
		setBusy(false);
	}
	return (
		<div className={`flex flex-wrap items-center gap-2 ${actionsPlace(pinned)}`}>
			<Tooltip
				label="Schedule"
				hint="Queues it to go out later, each part 10 to 20 minutes after the one before, between 9am and 9pm."
			>
				<Button
					variant="primary"
					icon={<CalendarClock aria-hidden="true" />}
					busy={busy}
					disabled={blocked}
					onClick={() => schedule(false)}
				>
					Schedule
				</Button>
			</Tooltip>
			<IconButton
				label="Post now"
				hint="Sends it on LinkedIn at once, skipping the queue and the hours."
				icon={<Send className={ICON} aria-hidden="true" />}
				tone="outline"
				disabled={blocked}
				onClick={() => schedule(true)}
			/>
			<IconButton
				label="Revise with Xsocial"
				hint="Opens a chat with Xsocial about this suggestion, to rewrite its comments."
				icon={<AgentIcon />}
				tone="outline"
				onClick={() => ask(revision(proposal, activity))}
			/>
			<div className="ms-auto empty:hidden">{more}</div>
		</div>
	);
}

// Where the buttons' line sits: pinned to the foot of what scrolls, over a hairline, as wide as
// the inbox's page (its 2rem sides); else in the flow.
function actionsPlace(pinned: boolean): string {
	if (!pinned) return "";
	return "sticky bottom-0 -mx-8 border-hairline border-t bg-canvas-elevated px-8 py-3";
}

// What Revise with Xsocial opens the agent with: the line naming what to revise (`revisionDraft`),
// and the proposal attached.
function revision(proposal: Proposal, activity: Activity) {
	const lead = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	return { draft: revisionDraft({ proposal, activity, lead }), proposalId: proposal.id };
}
