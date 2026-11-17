import type { Aim, Brief, Task } from "@xsocial/common";
import { Menu, SidePeek, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { ExamplesCard } from "@/components/content/strategy/examples";
import { Editing, Field, Section, Text, Words } from "@/components/content/strategy/fields";
import { GoalsCard } from "@/components/content/strategy/goals";
import { MessagingCard } from "@/components/content/strategy/messaging";
import { Pillars } from "@/components/content/strategy/pillars";
import { AudiencesCard, PositioningCard } from "@/components/content/strategy/positioning";
import { StyleCard } from "@/components/content/strategy/style";
import { VoiceCard } from "@/components/content/strategy/voice";
import { useCommand } from "@/hooks/command";
import { useFrame } from "@/hooks/frame";

// "See the brief" (docs/strategy.md, §6, §10): in a side peek, exactly what a writer reads for a
// task, the org's strategy and the user's own merged with the org's above, cut to the task, as
// it was last saved; read only, in the strategy's own sections. On the org's strategy, its posts;
// on the user's own, their posts, comments or replies, picked in the peek's bar.
//
//   ┌ (A comment on a lead's post ▾)                                    [×] ┐
//   │ Who you write as   The user, as "I" · Head of Payroll Compliance        │
//   │ Voice              warm, not cute · Serious ▾ …                         │
//   │ Words and form     A comment: at most 400 characters · No hashtags      │
//   └──────────────────────────────────────────────────────────────────────────┘
export function BriefPeek({
	open,
	onClose,
	tasks,
}: {
	open: boolean;
	onClose: () => void;
	// The tasks it can show, the first shown first: ["org-post"], or the user's three.
	tasks: readonly Task[];
}) {
	const { panel } = useFrame();
	const [task, setTask] = useState<Task | null>(null);
	if (!open) return null;
	const shown = shownTask(task, tasks);
	if (shown === null) return null;
	return (
		<SidePeek
			open
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
			title="The brief"
			container={panel}
			actions={<TaskPick tasks={tasks} task={shown} onTask={setTask} />}
		>
			<BriefBody task={shown} />
		</SidePeek>
	);
}

// The task shown: the one picked, if it is one of these, else the first.
function shownTask(picked: Task | null, tasks: readonly Task[]): Task | null {
	if (picked !== null && tasks.includes(picked)) return picked;
	const first = tasks.at(0);
	if (first === undefined) return null;
	return first;
}

const TASK_LABELS: Record<Task, string> = {
	"org-post": "A post on the org's channels",
	"member-post": "A post on your channels",
	comment: "A comment on a lead's post",
	reply: "A reply to a lead's comment",
};

// The task, named in the bar; a pick of them when there are several.
function TaskPick({
	tasks,
	task,
	onTask,
}: {
	tasks: readonly Task[];
	task: Task;
	onTask: (task: Task) => void;
}) {
	if (tasks.length === 1)
		return <span className="text-label-sm text-ink">{TASK_LABELS[task]}</span>;
	const options = tasks.map((each) => ({ value: each, label: TASK_LABELS[each] }));
	return (
		<Menu
			aria-label="What is written"
			value={task}
			options={options}
			onChange={(picked) => onTask(taskOf(tasks, picked, task))}
		/>
	);
}

// The task a picked value names: one of `tasks`; the one shown for anything else.
function taskOf(tasks: readonly Task[], picked: string, shown: Task): Task {
	const found = tasks.find((each) => each === picked);
	if (found === undefined) return shown;
	return found;
}

function BriefBody({ task }: { task: Task }) {
	const [brief] = useCommand(() => api.brief(task), task, { topics: ["strategy"] });
	if (brief.state === "loading") return <BriefLoading />;
	if (brief.state === "failed") return <Unavailable what="the brief" />;
	return <BriefShown brief={brief.data} />;
}

// What a brief's read-only sections are handed for a change: nothing changes in the peek.
function unchanged() {}

// The brief, in the strategy's sections, read only.
function BriefShown({ brief }: { brief: Brief }) {
	return (
		<Editing.Provider value={false}>
			<div className="flex flex-col gap-8 px-8 py-6">
				<AuthorSection brief={brief} />
				<PositioningCard positioning={brief.positioning} onChange={unchanged} />
				<AudiencesCard audiences={brief.audiences} onChange={unchanged} />
				<MessagingCard messaging={brief.messaging} onChange={unchanged} />
				<PillarsSection brief={brief} />
				<VoiceCard
					voice={brief.voice}
					onChange={unchanged}
					most={0}
					help="The user's, each part they left empty the org's; the org's on its own channels."
				/>
				<StyleCard
					style={brief.style}
					onChange={unchanged}
					help="The org's settings, then the user's where it left one open, then the task's defaults."
				/>
				<ExamplesCard
					examples={brief.examples}
					onChange={unchanged}
					pillars={brief.pillars}
					help="At most 3, the user's first, those of the pillars posted about or of the voice."
				/>
				<GoalsSection brief={brief} />
			</div>
		</Editing.Provider>
	);
}

// Whose name it goes out under, and, for the user, who they are and their instructions.
function AuthorSection({ brief }: { brief: Brief }) {
	const { author } = brief;
	if (author === null) {
		return (
			<Section title="Who you write as" help="The org itself, on its own channel, as “we”.">
				<p className="text-body-md text-mute">Nothing of a member's goes in a post of the org's.</p>
			</Section>
		);
	}
	return (
		<Section
			title="Who you write as"
			help="The user, as “I”: who they are, and what may be said of them."
		>
			<Field name="Role">
				<Text value={author.role} onChange={unchanged} label="Role" placeholder="" />
			</Field>
			<Field name="What they know">
				<Words values={author.expertise} onChange={unchanged} label="Expertise" placeholder="" />
			</Field>
			<Field name="Why they post">
				<Words
					values={author.goals.map(aimLabel)}
					onChange={unchanged}
					label="Why"
					placeholder=""
				/>
			</Field>
			<Field name="Facts">
				<Words
					values={author.facts.map((fact) => fact.text)}
					onChange={unchanged}
					label="Facts"
					placeholder=""
				/>
			</Field>
			<Field name="Instructions">
				<Text
					value={author.instructions}
					onChange={unchanged}
					label="Instructions"
					placeholder=""
					lines="many"
				/>
			</Field>
		</Section>
	);
}

function aimLabel(aim: Aim): string {
	const labels: Record<Aim, string> = {
		"thought-leadership": "To be known for what they know",
		hiring: "To hire",
		sales: "To sell",
		community: "Community",
	};
	return labels[aim];
}

// The pillars, for a post; a comment or a reply follows the lead's post instead.
function PillarsSection({ brief }: { brief: Brief }) {
	if (brief.task === "comment" || brief.task === "reply") return null;
	return (
		<Section title="Pillars" help="What a post may be about.">
			<Pillars pillars={brief.pillars} onChange={unchanged} audiences={brief.audiences} most={0} />
		</Section>
	);
}

// The goals and channels, for a post.
function GoalsSection({ brief }: { brief: Brief }) {
	if (brief.task === "comment" || brief.task === "reply") return null;
	return (
		<GoalsCard
			goals={brief.goals}
			channels={brief.channels}
			onGoals={unchanged}
			onChannels={unchanged}
		/>
	);
}

function BriefLoading() {
	return (
		<div className="flex flex-col gap-4 px-8 py-6">
			<span className="sr-only">Loading the brief</span>
			<Skeleton className="h-24 w-full" />
			<Skeleton className="h-24 w-full" />
		</div>
	);
}
