import { type ProposalId, safe } from "@xsocial/common";
import { Dialog, IconButton, Json, Markdown, Skeleton } from "@xsocial/ui";
import { Braces, ChevronRight } from "lucide-react";
import { type ReactNode, useState } from "react";

import {
	type Attempt,
	api,
	type Step,
	type Transcript as TranscriptData,
	toastFailure,
} from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { useAdvanced } from "@/hooks/advanced";
import { useCommand } from "@/hooks/command";

// A proposal's transcript behind a small button: what the AI engine was given and did while
// writing it, in a dialog. Only with the advanced setting on (Settings, then Advanced); nothing
// otherwise. Where the button sits, and its size, is up to the caller: the composer's toolbar
// (`sm`, beside its other actions), or a failed proposal's Retry (`md`).
export function Transcript({ proposalId, size }: { proposalId: ProposalId; size: "sm" | "md" }) {
	const advanced = useAdvanced();
	const [open, setOpen] = useState(false);
	if (!advanced) return null;
	return (
		<>
			<IconButton
				label="Transcript"
				hint="What the AI engine was given and did while writing this."
				icon={<Braces aria-hidden="true" />}
				size={size}
				onClick={() => setOpen(true)}
			/>
			<Dialog
				open={open}
				onOpenChange={setOpen}
				title="Transcript"
				description="The messages of the conversation that wrote this proposal, and the schema its answer had to match."
			>
				<Body proposalId={proposalId} />
			</Dialog>
		</>
	);
}

// The transcript, read when the dialog opens.
function Body({ proposalId }: { proposalId: ProposalId }) {
	const [transcript] = useCommand(() => api.proposalTranscript(proposalId), proposalId, {
		topics: ["proposals"],
	});
	if (transcript.state === "loading") return <BodySkeleton />;
	if (transcript.state === "failed") return <Unavailable what="the transcript" />;
	if (transcript.data === null) {
		return (
			<p className="text-body-md text-mute">
				No transcript yet: it is kept once the proposal is written, and was not for proposals
				written before.
			</p>
		);
	}
	return <Viewer transcript={transcript.data} />;
}

// The conversation as a list of messages, then the schema:
//
//   SYSTEM     the system prompt, as Markdown; the tools it could use
//   USER       the prompt: the lead, their activity, what to answer, as Markdown
//   ASSISTANT  what it wrote, as Markdown (its thinking quieter)
//   TOOL Grep  what it gave the tool, as a tree, and what the tool returned
//   ASSISTANT  its answer, as a tree
//   ▸ Schema   the schema the answer had to match, as a tree
//
// A proposal asked more than once (its first answer refused) shows each attempt's conversation
// under its own title, the last one, which decided the proposal, unfolded.
function Viewer({ transcript }: { transcript: TranscriptData }) {
	return (
		<div className="flex flex-col gap-3">
			<Attempts transcript={transcript} />
			<Section title="Schema">
				<Json value={transcript.schema} open={2} />
			</Section>
		</div>
	);
}

// One attempt's conversation as it is; several, each under its title.
function Attempts({ transcript }: { transcript: TranscriptData }) {
	const only = transcript.attempts.length === 1 ? transcript.attempts.at(0) : undefined;
	if (only !== undefined) return <Conversation transcript={transcript} attempt={only} />;
	const last = transcript.attempts.length - 1;
	return transcript.attempts.map((attempt, index) => (
		<Section
			// Attempts are only ever appended, so their position is their identity.
			// biome-ignore lint/suspicious/noArrayIndexKey: see above.
			key={index}
			title={`Attempt ${index + 1}`}
			detail={<AttemptLine attempt={attempt} />}
			open={index === last}
		>
			<Conversation transcript={transcript} attempt={attempt} />
		</Section>
	));
}

// The messages of one attempt, in order: the system prompt, the user's prompt, then what the
// assistant wrote and each tool it called, and its answer; with how it went above them.
function Conversation({ transcript, attempt }: { transcript: TranscriptData; attempt: Attempt }) {
	return (
		<div className="flex flex-col gap-3">
			<AttemptLine attempt={attempt} />
			<Reason attempt={attempt} />
			<Message from="System" detail={tools(transcript)}>
				<Text text={transcript.system} />
			</Message>
			<Message from="User">
				<Text text={transcript.prompt} />
				<Attached images={transcript.images} />
			</Message>
			{attempt.steps.map((step, index) => (
				// biome-ignore lint/suspicious/noArrayIndexKey: steps never move or change.
				<StepMessage key={index} step={step} />
			))}
			<Answer attempt={attempt} />
		</div>
	);
}

// The post's images attached after the prompt, as small thumbnails in order, so the user sees
// what Claude looked at. One whose link has expired since shows as a grey tile.
function Attached({ images }: { images: string[] }) {
	if (images.length === 0) return null;
	return (
		<div className="mt-3 flex flex-wrap gap-2">
			{images.map((url) => (
				<Thumbnail key={url} url={url} />
			))}
		</div>
	);
}

function Thumbnail({ url }: { url: string }) {
	return (
		<img
			src={url}
			alt="Attached to the prompt: the post's"
			referrerPolicy="no-referrer"
			className="size-20 rounded-sm border border-hairline bg-hairline-soft object-cover"
		/>
	);
}

// One message: who it is from in small capitals, its content in a hairline card. Each sender its
// own colour, so the turns read apart at a glance.
//
//   ASSISTANT · thinking
//   ┌──────────────────────────────┐
//   │ …                            │
//   └──────────────────────────────┘
export function Message({
	from,
	detail,
	failed = false,
	children,
}: {
	from: keyof typeof SENDER_COLORS;
	detail?: string;
	failed?: boolean;
	children: ReactNode;
}) {
	const color = failed ? "text-error" : SENDER_COLORS[from];
	return (
		<section className="flex flex-col gap-1">
			<p className="flex items-baseline gap-2 font-mono text-eyebrow uppercase">
				<span className={color}>{from}</span>
				<Detail text={detail} />
			</p>
			<div className="flex flex-col gap-2 rounded-sm border border-hairline p-3">{children}</div>
		</section>
	);
}

const SENDER_COLORS = {
	System: "text-mute",
	User: "text-ink",
	Assistant: "text-link",
	Tool: "text-warning-deep",
};

function Detail({ text }: { text: string | undefined }) {
	if (text === undefined) return null;
	return <span className="text-faint normal-case">{text}</span>;
}

// "tools: Read, Grep, Glob", or "no tools".
function tools(transcript: TranscriptData): string {
	if (transcript.tools.length === 0) return "no tools";
	return `tools: ${transcript.tools.join(", ")}`;
}

// Markdown in a transcript, its links opened in the browser.
function Text({ text }: { text: string }) {
	return <Markdown text={text} openLink={(url) => toastFailure(api.openLink(url))} />;
}

// A step as its message: what the assistant wrote, what it thought (quieter), or a tool call
// with what it was given and what it returned.
function StepMessage({ step }: { step: Step }) {
	if (step.kind === "text") {
		return (
			<Message from="Assistant">
				<Text text={step.text} />
			</Message>
		);
	}
	if (step.kind === "thinking") {
		return (
			<Message from="Assistant" detail="thinking">
				<div className="text-mute italic">
					<Text text={step.text} />
				</div>
			</Message>
		);
	}
	return (
		<Message from="Tool" detail={step.name} failed={step.failed}>
			<Json value={step.input} open={1} />
			<Output output={step.output} />
		</Message>
	);
}

// What a tool returned, under a hairline: a tree when it is JSON, otherwise its text.
function Output({ output }: { output: string | null }) {
	if (output === null) {
		return <p className="text-body-sm text-mute">No result: the attempt ended first.</p>;
	}
	const parsed = safe(() => JSON.parse(output));
	if (parsed.succeeded()) return <Json value={parsed.unwrap()} open={0} />;
	return (
		<pre className="max-h-60 overflow-auto whitespace-pre-wrap break-words border-hairline border-t pt-2 font-mono text-body-sm text-body">
			{output}
		</pre>
	);
}

// The assistant's answer, as a tree, or Claude Code's own error; nothing when it was cut short.
function Answer({ attempt }: { attempt: Attempt }) {
	if (attempt.end === null) return null;
	if (attempt.end.error !== null) {
		return (
			<Message from="Assistant" detail="error" failed>
				<p className="text-body-sm text-error">{attempt.end.error}</p>
			</Message>
		);
	}
	if (attempt.end.answer === null) return null;
	return (
		<Message from="Assistant" detail="answer">
			<Json value={attempt.end.answer} open={2} />
		</Message>
	);
}

// A section that folds on its title, the browser's own <details>.
function Section({
	title,
	detail,
	open = false,
	children,
}: {
	title: string;
	detail?: ReactNode;
	open?: boolean;
	children: ReactNode;
}) {
	return (
		<details open={open} className="group rounded-sm border border-hairline">
			<summary className="flex cursor-pointer list-none items-center gap-2 px-3 py-2 hover:bg-hairline-soft [&::-webkit-details-marker]:hidden">
				<ChevronRight
					aria-hidden="true"
					className="size-4 shrink-0 text-mute transition-transform group-open:rotate-90"
				/>
				<span className="text-label-sm text-ink">{title}</span>
				{detail}
			</summary>
			<div className="flex flex-col gap-3 border-hairline border-t p-3">{children}</div>
		</details>
	);
}

// "accepted · claude-opus-5-5 · 5 turns · 31 s · $0.04", the outcome coloured by how it went.
function AttemptLine({ attempt }: { attempt: Attempt }) {
	return (
		<span className="flex flex-wrap items-center gap-x-2 text-body-sm text-mute">
			<span className={OUTCOME_COLORS[attempt.outcome]}>{attempt.outcome}</span>
			{facts(attempt).map((fact) => (
				<span key={fact}>· {fact}</span>
			))}
		</span>
	);
}

const OUTCOME_COLORS: Record<Attempt["outcome"], string> = {
	accepted: "text-link",
	refused: "text-warning-deep",
	failed: "text-error",
};

// What is known of an attempt besides its outcome, each as a short fact; the unknown ones left
// out.
//
// | model, turns, duration, cost           | facts                                          |
// | -------------------------------------- | ---------------------------------------------- |
// | opus, 5, 31,000 ms, $0.0412            | `["opus", "5 turns", "31 s", "$0.04"]`         |
// | opus, 1, 900 ms, none                  | `["opus", "1 turn", "1 s"]`                    |
// | none (it never started)                | `[]`                                           |
export function facts(attempt: Attempt): string[] {
	const all = [attempt.model, turns(attempt.end), duration(attempt.end), cost(attempt.end)];
	return all.filter((fact) => fact !== null);
}

type End = Attempt["end"];

// "5 turns", "1 turn"; null when unknown.
function turns(end: End): string | null {
	if (end === null || end.turns === null) return null;
	if (end.turns === 1) return "1 turn";
	return `${end.turns} turns`;
}

// The duration in whole seconds, "31 s" for 31,000 ms; null when unknown.
function duration(end: End): string | null {
	if (end === null || end.durationMs === null) return null;
	return `${Math.round(end.durationMs / 1000)} s`;
}

// The cost in dollars to the cent, "$0.04" for 0.0412; null when unknown.
function cost(end: End): string | null {
	if (end === null || end.costUsd === null) return null;
	return `$${end.costUsd.toFixed(2)}`;
}

// Why it was refused or failed, in the error red; nothing when it was accepted.
function Reason({ attempt }: { attempt: Attempt }) {
	if (attempt.reason === null) return null;
	return <p className="text-body-sm text-error">{attempt.reason}</p>;
}

function BodySkeleton() {
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="h-10 w-full" label="Loading the transcript" />
			<Skeleton className="h-10 w-full" />
			<Skeleton className="h-10 w-full" />
		</div>
	);
}
