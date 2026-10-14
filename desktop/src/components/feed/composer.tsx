import { IconButton, REACTION_LOOKS } from "@xsocial/ui";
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
import { AgentIcon } from "@/components/agent/icon";
import { type Draft, engageOf, isEmpty, suggested } from "@/components/feed/engage";
import { Choices } from "@/components/proposals/choices";
import { Suggestion } from "@/components/proposals/suggestion";
import { leadLabel, shortDate } from "@/format";
import { useAgent } from "@/hooks/agent";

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
// ends the buttons' line, at its far side: the review puts Settle there.
export function Composer({
	proposal,
	activity,
	more,
}: {
	proposal: Proposal;
	activity: Activity;
	more?: ReactNode;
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
			<Actions proposal={proposal} activity={activity} draft={draft} more={more} />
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
// suggestion. The buttons hold still while it goes, and ask for something to send first.
function Actions({
	proposal,
	activity,
	draft,
	more,
}: {
	proposal: Proposal;
	activity: Activity;
	draft: Draft;
	more: ReactNode;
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
		<div className="flex flex-wrap items-center gap-2">
			<IconButton
				label="Schedule"
				hint="Queues it to go out later, each part 10 to 20 minutes after the one before, between 9am and 9pm."
				icon={<CalendarClock className={ICON} aria-hidden="true" />}
				tone="primary"
				disabled={blocked}
				onClick={() => schedule(false)}
			/>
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
				onClick={() => ask({ draft: revisionDraft(proposal, activity), proposalId: proposal.id })}
			/>
			<div className="ms-auto empty:hidden">{more}</div>
		</div>
	);
}

// What Revise with Xsocial starts the agent's chat with: one clean line naming the lead and the
// day of what the suggestion answers, nothing quoted from it (a quote in another script scrambles
// the line). The user adds what to change before sending.
//
//   Mohamed Hatem's comment of 9 Oct → "Let's revise the suggested replies to Mohamed Hatem's comment from Oct 9. "
//   a post with no date              → "Let's revise the suggested comments on Jane Doe's post. "
function revisionDraft(proposal: Proposal, activity: Activity): string {
	const what = proposal.kind === "comment" ? "suggested comments on" : "suggested replies to";
	const name = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	const kind = activity.kind === "post" ? "post" : "comment";
	return `Let's revise the ${what} ${name}'s ${kind}${from(activity.occurredAt)}. `;
}

// " from Oct 9", or nothing when the activity has no date.
function from(ms: number | null): string {
	if (ms === null) return "";
	return ` from ${shortDate(ms)}`;
}
