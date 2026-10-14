import type { Activity, Choice, ProposalCard, Reaction } from "@xsocial/common";
import { Avatar, Button, Clamped, IconButton, Notice, REACTION_LOOKS } from "@xsocial/ui";
import { Check, Copy, MessageSquare, Repeat2 } from "lucide-react";
import { useState } from "react";

import { type Step, steps } from "@/panel/proposals/steps";

const when = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

// How long "Copied" shows on a copy button after it was pressed.
const COPIED_FOR = 2000;

type CardProps = {
	card: ProposalCard;
	decline: (id: string) => Promise<string | null>;
};

// One proposal, as a to-do for the user on LinkedIn: whose post (or comment) it is and what it
// says, why Xsocial suggests what it does, the steps to take (react, repost, comment or reply,
// with each comment to copy), then opening the post to do them, or skipping it.
export function Card({ card, decline }: CardProps) {
	const { proposal, activity } = card;
	const [error, setError] = useState<string | null>(null);
	const [declining, setDeclining] = useState(false);

	async function skip() {
		setDeclining(true);
		setError(await decline(proposal.id));
		setDeclining(false);
	}

	return (
		<li className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<Lead activity={activity} />
			<Answered activity={activity} />
			<Reason reason={proposal.suggestion?.reason} />
			<ol className="flex flex-col gap-3">
				{steps(proposal).map((step) => (
					<StepItem key={step.kind} step={step} />
				))}
			</ol>
			<Failure error={error} />
			<div className="flex gap-2">
				<Open activity={activity} />
				<Button variant="ghost" disabled={declining} onClick={skip}>
					Skip
				</Button>
			</div>
		</li>
	);
}

// The lead whose post or comment it is, and when they wrote it.
function Lead({ activity }: { activity: Activity | null }) {
	if (!activity) return null;
	const name = activity.leadName ?? activity.leadUrl;
	return (
		<div className="flex items-center gap-3">
			<Avatar label={name} url={activity.leadPicture} size="md" />
			<div className="min-w-0 flex-1">
				<p className="truncate text-label-sm text-ink">
					<bdi>{name}</bdi>
				</p>
				<Written activity={activity} />
			</div>
		</div>
	);
}

function Written({ activity }: { activity: Activity }) {
	const verb = activity.kind === "post" ? "Posted" : "Commented";
	if (activity.occurredAt === null) return <p className="text-body-sm text-mute">{verb}</p>;
	return (
		<p className="text-body-sm text-mute">
			{verb} {when.format(activity.occurredAt)}
		</p>
	);
}

// What the proposal answers: the lead's post, or their comment under the post it is on.
function Answered({ activity }: { activity: Activity | null }) {
	if (!activity) return null;
	return (
		<div className="flex flex-col gap-2">
			<OnPost activity={activity} />
			<Text text={activity.text} />
		</div>
	);
}

// For a comment, the post it is on, quieter, so the lead's own words stand out below it.
function OnPost({ activity }: { activity: Activity }) {
	const target = activity.target;
	if (activity.kind !== "comment" || !target?.text) return null;
	return (
		<div className="border-hairline border-s-2 ps-3">
			<p className="text-body-sm text-mute">{onWhose(target.author)}</p>
			<Clamped text={target.text} lines={3} className="text-body-sm text-mute" />
		</div>
	);
}

// Whose post the comment is on: "On Acme's post:", or "On a post:" when its author is unknown.
function onWhose(author: string | null): string {
	if (author === null) return "On a post:";
	return `On ${author}'s post:`;
}

function Text({ text }: { text: string | null }) {
	if (!text) return null;
	return <Clamped text={text} lines={3} className="text-body-md text-ink" />;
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

function StepItem({ step }: { step: Step }) {
	if (step.kind === "react") return <ReactStep reaction={step.reaction} done={step.done} />;
	if (step.kind === "repost") return <RepostStep done={step.done} />;
	return <CommentStep kind={step.kind} choices={step.choices} done={step.done} />;
}

function ReactStep({ reaction, done }: { reaction: Reaction; done: boolean }) {
	const { label, Icon } = REACTION_LOOKS[reaction];
	return (
		<li className="flex items-center gap-2 text-label-sm text-ink">
			<Icon className="size-4 text-link" aria-hidden="true" />
			React with {label}
			<Done done={done} />
		</li>
	);
}

function RepostStep({ done }: { done: boolean }) {
	return (
		<li className="flex items-center gap-2 text-label-sm text-ink">
			<Repeat2 className="size-4 text-link" aria-hidden="true" />
			Repost it
			<Done done={done} />
		</li>
	);
}

// The comment to write, or the reply: Claude's choices, each to copy and paste on LinkedIn.
function CommentStep({
	kind,
	choices,
	done,
}: {
	kind: "comment" | "reply";
	choices: Choice[];
	done: boolean;
}) {
	const title = kind === "comment" ? "Comment with one of these" : "Reply with one of these";
	return (
		<li className="flex flex-col gap-2">
			<p className="flex items-center gap-2 text-label-sm text-ink">
				<MessageSquare className="size-4 text-link" aria-hidden="true" />
				{title}
				<Done done={done} />
			</p>
			<ul className="flex flex-col gap-2">
				{choices.map((choice) => (
					<ChoiceItem key={choice.id} choice={choice} />
				))}
			</ul>
		</li>
	);
}

// One of Claude's comments, its reason under it, and a button to copy it.
function ChoiceItem({ choice }: { choice: Choice }) {
	return (
		<li className="flex items-start gap-2 rounded-sm border border-hairline p-3">
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<p dir="auto" className="whitespace-pre-line text-body-md text-ink">
					{choice.text}
				</p>
				<p dir="auto" className="flex items-center gap-2 text-body-sm text-mute">
					<Pick pick={choice.pick} />
					{choice.reason}
				</p>
			</div>
			<CopyButton text={choice.text} />
		</li>
	);
}

function Pick({ pick }: { pick: boolean }) {
	if (!pick) return null;
	return (
		<span className="shrink-0 rounded-full bg-link-soft px-2 font-mono text-eyebrow text-link-deep uppercase">
			My pick
		</span>
	);
}

// Copies a comment to paste on LinkedIn; a check for a moment once it is copied.
function CopyButton({ text }: { text: string }) {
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
			onClick={copy}
		/>
	);
}

function CopyIcon({ copied }: { copied: boolean }) {
	if (copied) return <Check className="size-4" aria-hidden="true" />;
	return <Copy className="size-4" aria-hidden="true" />;
}

// A check after a step the app has recorded as done.
function Done({ done }: { done: boolean }) {
	if (!done) return null;
	return (
		<span className="flex items-center gap-1 text-body-sm text-link">
			<Check className="size-4" aria-hidden="true" />
			Done
		</span>
	);
}

// Opens the post (or the comment) in the tab beside the panel, so the panel stays open on it.
function Open({ activity }: { activity: Activity | null }) {
	if (!activity) return null;
	const url = activity.url;
	async function open() {
		const tab = (await chrome.tabs.query({ active: true, currentWindow: true })).at(0);
		if (tab?.id === undefined) {
			await chrome.tabs.create({ url });
			return;
		}
		await chrome.tabs.update(tab.id, { url });
	}
	return (
		<Button variant="primary" onClick={open}>
			Open on LinkedIn
		</Button>
	);
}

function Failure({ error }: { error: string | null }) {
	if (!error) return null;
	return (
		<Notice tone="warning" title="Could not skip it">
			{error}
		</Notice>
	);
}
