import { safe } from "@xsocial/common";
import { Dialog, IconButton, Json, Skeleton } from "@xsocial/ui";
import { Braces, ChevronRight } from "lucide-react";
import { type ReactNode, useState } from "react";

import { type Attempt, api, type Step, type Transcript as TranscriptData } from "@/api";
import { Markdown } from "@/components/agent/markdown";
import { Unavailable } from "@/components/common/unavailable";
import { useAdvanced } from "@/hooks/advanced";
import { useCommand } from "@/hooks/command";

// A proposal's transcript behind a small button: what the AI engine was given and did while
// writing it, in a dialog. Only with the advanced setting on (Settings, then Advanced); nothing
// otherwise. Where the button sits is up to the caller (the feed puts it beside its fold's
// chevron, the Proposals screen above the review).
export function Transcript({ proposalId }: { proposalId: string }) {
	const advanced = useAdvanced();
	const [open, setOpen] = useState(false);
	if (!advanced) return null;
	return (
		<>
			<IconButton
				label="Transcript"
				hint="What the AI engine was given and did while writing this."
				icon={<Braces aria-hidden="true" />}
				onClick={() => setOpen(true)}
			/>
			<Dialog
				open={open}
				onOpenChange={setOpen}
				title="Transcript"
				description="What the AI engine was given and did while writing this proposal."
			>
				<Body proposalId={proposalId} />
			</Dialog>
		</>
	);
}

// The transcript, read when the dialog opens.
function Body({ proposalId }: { proposalId: string }) {
	const [transcript] = useCommand(() => api.proposalTranscript(proposalId), proposalId);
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

// The transcript in sections, each folding on its title:
//
//   ▾ Attempt 1 · accepted · claude-opus-5-5 · 5 turns · 31 s · $0.04
//       ✎ Looking at your notes.               (what it wrote, as Markdown)
//       ⚙ Grep  ▸ input  ▸ output              (each tool call)
//       ▾ Answer {7}                           (its answer, as a tree)
//       ▸ Every message [24]
//   ▸ System prompt                            (Markdown)
//   ▸ Question                                 (Markdown)
//   ▸ Tools and folders
//   ▸ Schema {3}                               (a tree)
//
// The last attempt opens unfolded: it is the one that decided the proposal.
function Viewer({ transcript }: { transcript: TranscriptData }) {
	const last = transcript.attempts.length - 1;
	return (
		<div className="flex flex-col gap-3">
			{transcript.attempts.map((attempt, index) => (
				<AttemptSection
					// Attempts are only ever appended, so their position is their identity.
					// biome-ignore lint/suspicious/noArrayIndexKey: see above.
					key={index}
					number={index + 1}
					attempt={attempt}
					open={index === last}
				/>
			))}
			<Section title="System prompt">
				<Markdown text={transcript.system} />
			</Section>
			<Section title="Question">
				<Markdown text={transcript.prompt} />
			</Section>
			<Section title="Tools and folders">
				<Reading tools={transcript.tools} folders={transcript.folders} />
			</Section>
			<Section title="Schema">
				<Json value={transcript.schema} open={2} />
			</Section>
		</div>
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

// One attempt: how it ended, then its steps, its answer, and every raw message.
function AttemptSection({
	number,
	attempt,
	open,
}: {
	number: number;
	attempt: Attempt;
	open: boolean;
}) {
	return (
		<Section title={`Attempt ${number}`} detail={<AttemptLine attempt={attempt} />} open={open}>
			<Reason attempt={attempt} />
			{attempt.steps.map((step, index) => (
				// biome-ignore lint/suspicious/noArrayIndexKey: steps never move or change.
				<StepView key={index} step={step} />
			))}
			<Answer attempt={attempt} />
			<Section title="Every message" detail={<Count count={attempt.messages.length} />}>
				<Json value={attempt.messages} open={1} />
			</Section>
		</Section>
	);
}

// "· accepted · claude-opus-5-5 · 5 turns · 31 s · $0.04", the outcome coloured by how it went.
function AttemptLine({ attempt }: { attempt: Attempt }) {
	return (
		<span className="flex flex-wrap items-center gap-x-2 text-body-sm text-mute">
			<span className={OUTCOME_COLORS[attempt.outcome]}>· {attempt.outcome}</span>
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

// One step: what it wrote, as Markdown; what it thought, quieter; or a tool call.
function StepView({ step }: { step: Step }) {
	if (step.kind === "text") return <Markdown text={step.text} />;
	if (step.kind === "thinking") {
		return (
			<div className="border-hairline border-s-2 ps-3 text-body-sm text-mute italic">
				<Markdown text={step.text} />
			</div>
		);
	}
	return <ToolCall step={step} />;
}

// A tool call as a small card: its name (in the error red when it failed), what it was given as
// a tree, and what it returned, a tree when it is JSON, otherwise its text.
function ToolCall({ step }: { step: Extract<Step, { kind: "tool" }> }) {
	const color = step.failed ? "text-error" : "text-ink";
	return (
		<div className="flex flex-col gap-2 rounded-sm bg-hairline-soft p-3">
			<p className={`font-mono text-label-sm ${color}`}>{step.name}</p>
			<Json value={step.input} open={1} />
			<Output output={step.output} />
		</div>
	);
}

function Output({ output }: { output: string | null }) {
	if (output === null) {
		return <p className="text-body-sm text-mute">No answer: the attempt ended first.</p>;
	}
	const parsed = safe(() => JSON.parse(output));
	if (parsed.succeeded()) return <Json value={parsed.unwrap()} open={0} />;
	return (
		<pre className="max-h-60 overflow-auto whitespace-pre-wrap break-words border-hairline border-t pt-2 font-mono text-body-sm text-body">
			{output}
		</pre>
	);
}

// What the attempt answered, as a tree, or Claude Code's own error; nothing when it was cut
// short.
function Answer({ attempt }: { attempt: Attempt }) {
	if (attempt.end === null) return null;
	if (attempt.end.error !== null) {
		return <p className="text-body-sm text-error">{attempt.end.error}</p>;
	}
	if (attempt.end.answer === null) return null;
	return (
		<Section title="Answer" open>
			<Json value={attempt.end.answer} open={2} />
		</Section>
	);
}

// The tools it could use and the user's folders it could read them in.
function Reading({ tools, folders }: { tools: string[]; folders: string[] }) {
	return (
		<dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-body-sm">
			<dt className="text-mute">Tools</dt>
			<dd className="font-mono text-ink">{listed(tools)}</dd>
			<dt className="text-mute">Folders</dt>
			<dd className="font-mono text-ink">{listed(folders)}</dd>
		</dl>
	);
}

// A list in a line, or "none": ["Read", "Grep"] → "Read, Grep".
function listed(items: string[]): string {
	if (items.length === 0) return "none";
	return items.join(", ");
}

function Count({ count }: { count: number }) {
	return <span className="font-mono text-body-sm text-faint">[{count}]</span>;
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
