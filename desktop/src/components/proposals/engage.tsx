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

// Engaging with the lead's post itself, beside the comment: its reaction, which every post
// gets, and its repost. Posts only: a reply answers a lead's comment.
//
// In review, the buttons change what approving does; nothing goes out until then. On a
// settled post (published or declined), with nothing left to approve, they act on LinkedIn at
// once. A queued post shows what is due instead (Scheduled), and is cancelled to be changed.

const ICON = "size-4";

type Run = (action: () => Promise<unknown>) => Promise<void>;

// The reaction and the repost approving a post in review will make:
//
//   [Like ✓] [⟳]   →   [Like ✓] ( 👍 🎉 🫶 ❤ 💡 😄 ) [⟳]
//
// Ringed in blue: what it will do.
export function PlanActions({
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
			<PlannedReaction proposal={proposal} busy={busy} run={run} />
			<PlannedRepost proposal={proposal} busy={busy} run={run} />
		</>
	);
}

// React and Repost on a settled post, at once.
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
	if (proposal.status !== "published" && proposal.status !== "declined") return null;
	return (
		<>
			<Reactions proposal={proposal} busy={busy} run={run} />
			<Repost proposal={proposal} busy={busy} run={run} />
		</>
	);
}

// The reaction approving gives, opening the six to pick another from. Every post gets one, so
// picking the chosen one again changes nothing. A post written before Xsocial suggested
// reactions has none until one is picked.
function PlannedReaction({ proposal, busy, run }: { proposal: Proposal; busy: boolean; run: Run }) {
	const [open, setOpen] = useState(false);
	const planned = proposal.plannedReaction;
	async function pick(reaction: Reaction) {
		setOpen(false);
		if (reaction === planned) return;
		return run(() => api.reactProposal({ id: proposal.id, reaction }));
	}
	return (
		<>
			<IconButton
				label={plannedLabel(planned)}
				hint="The reaction approving gives the post. Pick another to change it."
				icon={<ReactionIcon reaction={planned} />}
				tone={plannedTone(planned)}
				aria-expanded={open}
				disabled={busy}
				onClick={() => setOpen(!open)}
			/>
			<Picker open={open} proposal={proposal} chosen={planned} takesBack={false} pick={pick} />
		</>
	);
}

// "Reacts with Like", or "Add a reaction" for a post that has none yet.
function plannedLabel(planned: Reaction | null): string {
	if (planned === null) return "Add a reaction";
	return `Reacts with ${REACTION_LOOKS[planned].label}`;
}

function plannedTone(planned: Reaction | null) {
	if (planned === null) return "outline";
	return "accent";
}

// Whether approving reposts the post; pressing it adds or drops the repost. A post already
// reposted (on its own, Settings) stays reposted.
function PlannedRepost({ proposal, busy, run }: { proposal: Proposal; busy: boolean; run: Run }) {
	if (proposal.repostedAt !== null) return <Repost proposal={proposal} busy={busy} run={run} />;
	if (proposal.plannedRepost) {
		return (
			<IconButton
				label="Reposts it"
				hint="Approving reposts the post to your network, with no text of your own. Press to drop the repost."
				icon={<Repeat2 className={ICON} aria-hidden="true" />}
				tone="accent"
				disabled={busy}
				onClick={() => run(() => api.unrepostProposal(proposal.id))}
			/>
		);
	}
	return (
		<IconButton
			label="Repost too"
			hint="Approving will also repost the post to your network, with no text of your own."
			icon={<Repeat2 className={ICON} aria-hidden="true" />}
			tone="outline"
			disabled={busy}
			onClick={() => run(() => api.repostProposal(proposal.id))}
		/>
	);
}

// One button showing the reaction given (or a thumbs up when there is none), which opens the
// six to pick from. Picking one reacts with it at once, in place of the one before; picking the
// one given takes it back.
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
				icon={<ReactionIcon reaction={given} />}
				tone={givenTone(given)}
				aria-expanded={open}
				disabled={busy}
				onClick={() => setOpen(!open)}
			/>
			<Picker open={open} proposal={proposal} chosen={given} takesBack pick={pick} />
		</>
	);
}

// The reaction's icon, or a thumbs up while there is none.
function ReactionIcon({ reaction }: { reaction: Reaction | null }) {
	if (reaction === null) return <ThumbsUp className={ICON} aria-hidden="true" />;
	const { Icon } = REACTION_LOOKS[reaction];
	return <Icon className={ICON} aria-hidden="true" />;
}

// "React" until a reaction is given, then which and when: "Celebrate, Sat 8:00 AM".
function reactedLabel(proposal: Proposal): string {
	if (proposal.reaction === null || proposal.reactedAt === null) return "React";
	return `${REACTION_LOOKS[proposal.reaction].label}, ${upcoming(proposal.reactedAt)}`;
}

function reactHint(proposal: Proposal): string {
	if (proposal.reaction !== null)
		return "Change your reaction on LinkedIn at once, or take it back.";
	return "Pick a reaction to give on LinkedIn at once.";
}

function givenTone(given: Reaction | null) {
	if (given === null) return "outline";
	return "accent";
}

// The six reactions, the chosen one ringed, and the one Xsocial suggested saying so. With
// `takesBack`, picking the chosen one takes it back, which its label says.
function Picker({
	open,
	proposal,
	chosen,
	takesBack,
	pick,
}: {
	open: boolean;
	proposal: Proposal;
	chosen: Reaction | null;
	takesBack: boolean;
	pick: (reaction: Reaction) => void;
}) {
	if (!open) return null;
	return (
		<fieldset className="flex rounded-full border border-hairline">
			<legend className="sr-only">Reactions</legend>
			{REACTIONS.map((reaction) => (
				<ReactionOption
					key={reaction}
					reaction={reaction}
					proposal={proposal}
					chosen={chosen}
					takesBack={takesBack}
					pick={pick}
				/>
			))}
		</fieldset>
	);
}

function ReactionOption({
	reaction,
	proposal,
	chosen,
	takesBack,
	pick,
}: {
	reaction: Reaction;
	proposal: Proposal;
	chosen: Reaction | null;
	takesBack: boolean;
	pick: (reaction: Reaction) => void;
}) {
	const { label, Icon } = REACTION_LOOKS[reaction];
	return (
		<IconButton
			label={optionLabel(label, takesBack && reaction === chosen)}
			hint={optionHint(proposal.suggestion, reaction)}
			icon={<Icon className={ICON} aria-hidden="true" />}
			tone={optionTone(reaction === chosen)}
			onClick={() => pick(reaction)}
		/>
	);
}

function optionLabel(label: string, takesBack: boolean): string {
	if (takesBack) return `Take back ${label}`;
	return label;
}

// Says when it is the reaction Xsocial suggested, and why.
function optionHint(suggestion: SuggestionData | null, reaction: Reaction): string | undefined {
	if (suggestion?.reaction !== reaction) return undefined;
	return `Xsocial suggested this one: ${suggestion.reason}`;
}

function optionTone(chosen: boolean) {
	if (chosen) return "accent";
	return "ghost";
}

// Reposts a settled post once, at once, with no text of its own.
function Repost({ proposal, busy, run }: { proposal: Proposal; busy: boolean; run: Run }) {
	return (
		<IconButton
			label={repostLabel(proposal.repostedAt)}
			hint={repostHint(proposal.repostedAt)}
			icon={<Repeat2 className={ICON} aria-hidden="true" />}
			tone={repostTone(proposal.repostedAt)}
			disabled={busy || proposal.repostedAt !== null}
			onClick={() => run(() => api.repostProposal(proposal.id))}
		/>
	);
}

function repostLabel(at: number | null): string {
	if (at === null) return "Repost";
	return `Reposted ${upcoming(at)}`;
}

function repostTone(at: number | null) {
	if (at === null) return "outline";
	return "accent";
}

// What pressing it does; nothing more once reposted, which the label says.
function repostHint(at: number | null): string | undefined {
	if (at !== null) return undefined;
	return "Shares the post with your network on LinkedIn at once, with no text of your own.";
}

// "✦ Xsocial suggests reacting with Like and reposting: Useful to your audience." above the
// review's actions; nothing for a reply or a proposal written before Xsocial suggested one.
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

// What a suggestion reads as:
//
//   { reaction: "celebrate", action: "none" }  → "reacting with Celebrate"
//   { reaction: "like", action: "repost" }     → "reacting with Like and reposting"
//   { reaction: "like", action: "comment" }    → "reacting with Like and commenting"
function suggested(suggestion: SuggestionData): string {
	const reacting = `reacting with ${REACTION_LOOKS[suggestion.reaction].label}`;
	if (suggestion.action === "repost") return `${reacting} and reposting`;
	if (suggestion.action === "comment") return `${reacting} and commenting`;
	return reacting;
}

// What is due and when, one line each, the exact time on hover:
//
//   ◷ Reacts with Like in 12 min.
//   ◷ Reposts it in 30 min.
//   ◷ Comments in 48 min.
//
// In review, only what the app makes on its own (Settings), which the lines say; once queued,
// everything approved and not made yet. Nothing once settled.
export function Scheduled({ proposal }: { proposal: Proposal }) {
	const now = Date.now();
	const parts = due(proposal);
	if (parts.length === 0) return null;
	return (
		<ul className="flex flex-col gap-1">
			{parts.map((part) => (
				<DueLine key={part.what} part={part} now={now} onItsOwn={proposal.status === "proposed"} />
			))}
		</ul>
	);
}

type Due = { what: string; at: number };

// The parts of a proposal in review or queued still due, in the order they go out.
//
// | proposal                                          | due                               |
// | ------------------------------------------------- | --------------------------------- |
// | queued: like at 10:20, comment at 10:40           | Reacts with Like 10:20, Comments 10:40 |
// | queued: like given, repost at 10:35               | Reposts it 10:35                  |
// | in review: like planned on its own at 10:20       | Reacts with Like 10:20            |
// | published, declined, failed                       | nothing                           |
function due(proposal: Proposal): Due[] {
	if (proposal.status !== "proposed" && proposal.status !== "queued") return [];
	return [
		reactionDue(proposal),
		dueAt("Reposts it", proposal.repostDueAt),
		dueAt("Comments", commentDueAt(proposal)),
	].flat();
}

function reactionDue(proposal: Proposal): Due[] {
	if (proposal.plannedReaction === null) return [];
	return dueAt(
		`Reacts with ${REACTION_LOOKS[proposal.plannedReaction].label}`,
		proposal.reactionDueAt,
	);
}

function commentDueAt(proposal: Proposal): number | null {
	if (proposal.status !== "queued" || proposal.publishedAt !== null) return null;
	return proposal.scheduledAt;
}

function dueAt(what: string, at: number | null): Due[] {
	if (at === null) return [];
	return [{ what, at }];
}

function DueLine({ part, now, onItsOwn }: { part: Due; now: number; onItsOwn: boolean }) {
	return (
		<li className="flex items-start gap-2 text-body-sm text-mute" title={date(part.at)}>
			<Clock aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
			<span className="text-ink">{dueText(part, now, onItsOwn)}</span>
		</li>
	);
}

// "Reacts with Like in 12 min.", or, in review, "Reacts with Like on its own in 12 min., unless
// you decline it first."
function dueText(part: Due, now: number, onItsOwn: boolean): string {
	if (onItsOwn)
		return `${part.what} on its own ${ahead(part.at, now)}, unless you decline it first.`;
	return `${part.what} ${ahead(part.at, now)}`;
}
