import { IconButton } from "@xsocial/ui";
import { Clock, Repeat2, Sparkles, ThumbsUp } from "lucide-react";
import { useState } from "react";

import {
	api,
	type Proposal,
	REACTIONS,
	type Reaction,
	type Suggestion as SuggestionData,
} from "@/api";
import { REACTION_LOOKS } from "@/components/common/reaction";
import { ahead, date, upcoming } from "@/format";

// Engaging with the lead's post itself, beside the comment: reacting to it and reposting it,
// both at once through Publora, and what Xsocial suggests doing with it. Posts only: a reply
// answers a lead's comment.

const ICON = "size-4";

type Run = (action: () => Promise<unknown>) => Promise<void>;

// React and Repost, for a post, on any of its cards: in review, queued, published or declined.
// On a post still in review, either settles it without a comment.
export function PostActions({
	proposal,
	busy,
	run,
}: {
	proposal: Proposal;
	busy: boolean;
	run: Run;
}) {
	if (proposal.kind !== "comment") return null;
	return (
		<>
			<Reactions proposal={proposal} busy={busy} run={run} />
			<Repost proposal={proposal} busy={busy} run={run} />
		</>
	);
}

// One button showing the user's reaction (or a thumbs up when there is none), which opens the
// six to pick from:
//
//   [👍]  →  [👍] ( 👍 🎉 🫶 ❤ 💡 😄 )
//
// Picking one reacts with it, in place of the one before; picking the one given takes it back.
// The suggested reaction and the given one are ringed in blue.
function Reactions({ proposal, busy, run }: { proposal: Proposal; busy: boolean; run: Run }) {
	const [open, setOpen] = useState(false);
	const given = proposal.reaction;
	async function pick(reaction: Reaction) {
		setOpen(false);
		if (reaction === given) return run(() => api.unreactProposal(proposal.id));
		return run(() => api.reactProposal({ id: proposal.id, reaction }));
	}
	return (
		<>
			<IconButton
				label={reactedLabel(proposal)}
				hint={reactHint(proposal)}
				icon={<GivenIcon reaction={given} />}
				tone={pickerTone(proposal)}
				aria-expanded={open}
				disabled={busy}
				onClick={() => setOpen(!open)}
			/>
			<Picker open={open} proposal={proposal} pick={pick} />
		</>
	);
}

// The reaction given, or a thumbs up while there is none.
function GivenIcon({ reaction }: { reaction: Reaction | null }) {
	if (reaction === null) return <ThumbsUp className={ICON} aria-hidden="true" />;
	const { Icon } = REACTION_LOOKS[reaction];
	return <Icon className={ICON} aria-hidden="true" />;
}

// "React" until a reaction is given, then which and when: "Celebrate, 2 hr ago".
function reactedLabel(proposal: Proposal): string {
	if (proposal.reaction === null || proposal.reactedAt === null) return "React";
	return `${REACTION_LOOKS[proposal.reaction].label}, ${upcoming(proposal.reactedAt)}`;
}

// What pressing it does, which depends on whether a reaction is given and the post in review.
function reactHint(proposal: Proposal): string {
	if (proposal.reaction !== null) return "Change your reaction on LinkedIn, or take it back.";
	if (proposal.status === "proposed") {
		return "Pick a reaction to give on LinkedIn at once. It settles this post without a comment.";
	}
	return "Pick a reaction to give on LinkedIn at once.";
}

function Picker({
	open,
	proposal,
	pick,
}: {
	open: boolean;
	proposal: Proposal;
	pick: (reaction: Reaction) => void;
}) {
	if (!open) return null;
	return (
		<fieldset className="flex rounded-full border border-hairline">
			<legend className="sr-only">Reactions</legend>
			{REACTIONS.map((reaction) => (
				<ReactionOption key={reaction} reaction={reaction} proposal={proposal} pick={pick} />
			))}
		</fieldset>
	);
}

function ReactionOption({
	reaction,
	proposal,
	pick,
}: {
	reaction: Reaction;
	proposal: Proposal;
	pick: (reaction: Reaction) => void;
}) {
	const { label, Icon } = REACTION_LOOKS[reaction];
	return (
		<IconButton
			label={optionLabel(label, reaction === proposal.reaction)}
			hint={optionHint(proposal, reaction)}
			icon={<Icon className={ICON} aria-hidden="true" />}
			tone={optionTone(proposal, reaction)}
			onClick={() => pick(reaction)}
		/>
	);
}

function optionLabel(label: string, given: boolean): string {
	if (given) return `Take back ${label}`;
	return label;
}

// Says when it is the reaction Xsocial suggests, and why.
function optionHint(proposal: Proposal, reaction: Reaction): string | undefined {
	if (suggestedReaction(proposal.suggestion) !== reaction) return undefined;
	return `Xsocial suggests this one: ${proposal.suggestion?.reason}`;
}

// The picker's button is ringed once a reaction is given, or while Xsocial suggests reacting.
function pickerTone(proposal: Proposal) {
	if (proposal.reaction !== null || proposal.suggestion?.action === "react") return "accent";
	return "outline";
}

// A reaction in the picker is ringed when it is the one given, or the one Xsocial suggests.
function optionTone(proposal: Proposal, reaction: Reaction) {
	if (reaction === proposal.reaction) return "accent";
	if (suggestedReaction(proposal.suggestion) === reaction) return "accent";
	return "ghost";
}

function suggestedReaction(suggestion: SuggestionData | null): Reaction | null {
	if (suggestion?.action !== "react") return null;
	return suggestion.reaction;
}

// Reposts the post once, with no text of its own.
function Repost({ proposal, busy, run }: { proposal: Proposal; busy: boolean; run: Run }) {
	return (
		<IconButton
			label={repostLabel(proposal.repostedAt)}
			hint={repostHint(proposal)}
			icon={<Repeat2 className={ICON} aria-hidden="true" />}
			tone={repostTone(proposal)}
			disabled={busy || proposal.repostedAt !== null}
			onClick={() => run(() => api.repostProposal(proposal.id))}
		/>
	);
}

function repostLabel(at: number | null): string {
	if (at === null) return "Repost";
	return `Reposted ${upcoming(at)}`;
}

function repostTone(proposal: Proposal) {
	if (proposal.repostedAt !== null || proposal.suggestion?.action === "repost") return "accent";
	return "outline";
}

// What pressing it does; nothing more once reposted, which the label says.
function repostHint(proposal: Proposal): string | undefined {
	if (proposal.repostedAt !== null) return undefined;
	if (proposal.status === "proposed") {
		return "Shares the post with your network on LinkedIn at once, with no text of your own. It settles this post without a comment.";
	}
	return "Shares the post with your network on LinkedIn at once, with no text of your own.";
}

// "✦ Xsocial suggests reacting with Celebrate: A milestone to cheer." above the review's
// actions; nothing for a reply or a proposal written before Xsocial suggested one.
export function Suggestion({ suggestion }: { suggestion: SuggestionData | null }) {
	if (suggestion === null) return null;
	return (
		<p className="flex items-start gap-2 text-body-sm text-mute">
			<Sparkles aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-link" />
			<span>
				<span className="text-ink">Xsocial suggests {suggested(suggestion)}</span>:{" "}
				{suggestion.reason}
			</span>
		</p>
	);
}

// "◷ Reacts with Like on its own in 12 min." under the suggestion, when the user's settings
// planned it, with the exact time on hover; reacting, reposting, approving or declining first
// cancels it, which the line says. Nothing once the post is settled, as the plan is then left
// undone.
export function Planned({ proposal }: { proposal: Proposal }) {
	if (proposal.plan === null || proposal.status !== "proposed") return null;
	const { plan } = proposal;
	return (
		<p className="flex items-start gap-2 text-body-sm text-mute" title={date(plan.at)}>
			<Clock aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
			<span>
				<span className="text-ink">
					{planned(plan)} on its own {ahead(plan.at, Date.now())}
				</span>
				, unless you act on it first.
			</span>
		</p>
	);
}

// "Reacts with Like", "Reposts it".
function planned(plan: NonNullable<Proposal["plan"]>): string {
	if (plan.action === "repost") return "Reposts it";
	return `Reacts with ${REACTION_LOOKS[plan.reaction].label}`;
}

// What a suggestion reads as:
//
//   { action: "react", reaction: "celebrate" } → "reacting with Celebrate"
//   { action: "repost" }                       → "a repost"
//   { action: "comment" }                      → "a comment"
function suggested(suggestion: SuggestionData): string {
	if (suggestion.action === "react") {
		return `reacting with ${REACTION_LOOKS[suggestion.reaction].label}`;
	}
	if (suggestion.action === "repost") return "a repost";
	return "a comment";
}
