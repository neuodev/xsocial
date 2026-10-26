import { Button, Editable, IconButton, MarkdownEditor, Skeleton } from "@xsocial/ui";
import { Box, Plus, Trash2 } from "lucide-react";

import { api, attempt, type IssueStatus, type Project, type ProjectChange } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { library } from "@/components/content/library";
import { BarActions } from "@/components/frame";
import { projectOf } from "@/components/issues/grouping";
import { ProgressIcon } from "@/components/issues/icons";
import { IssueList } from "@/components/issues/list";
import type { Team } from "@/components/issues/people";
import {
	AssigneePicker,
	DAYS,
	DayPicker,
	PriorityPicker,
	ProjectStatusPicker,
} from "@/components/issues/pickers";
import { percentOf } from "@/components/issues/projects/grouping";
import { useAutosave } from "@/hooks/autosave";
import { type Loaded, useCommand } from "@/hooks/command";
import { useDetail } from "@/hooks/frame";

// A project's page, Linear's: its name and summary, edited where they show; its properties as
// chips and how far its issues are; its brief, a rich editor saved a moment after each pause; and
// its issues, grouped by status as a list of Tasks is. Its name ends the panel's path, "Projects"
// going back to the list. At the bar's right, "+ New issue" in it, the page's one primary action,
// and delete.
//
//   Tasks › Projects › Hiring series                      🗑  (+ New issue)
//   ▢ Hiring series
//     Five posts on how we hire
//     (◔ In Progress) (▮▮▯ High) (j jane) (🗓 Nov 2) (🗓 Dec 18)   ◔ 3/8 · 37%
//     ## Why …
//   ○ Todo  2                                                       +
//   ▮▮▯  #42  ○  Draft the post                        (j)   Oct 26
export function ProjectPage({
	id,
	team,
	today,
	onBack,
	onOpenIssue,
	onNewIssue,
}: {
	id: string;
	team: Team;
	today: Date;
	// Back to the list of projects.
	onBack: () => void;
	onOpenIssue: (id: string) => void;
	// Makes an issue in the project, in this status, or the page's own when null.
	onNewIssue: (status: IssueStatus | null) => void;
}) {
	const [project] = useCommand(() => api.project(id), id);
	useDetail(nameOf(project), onBack);
	return (
		<>
			<Sheet project={project} team={team} today={today} />
			<IssueList
				filter={projectOf(id)}
				listKey={`project:${id}`}
				viewKey="project"
				empty={EMPTY}
				team={team}
				today={today}
				onOpen={onOpenIssue}
				onNew={onNewIssue}
			/>
			<BarActions>
				<Remove id={id} onRemoved={onBack} />
				<Button
					variant="primary"
					icon={<Plus aria-hidden="true" />}
					onClick={() => onNewIssue(null)}
				>
					New issue
				</Button>
			</BarActions>
		</>
	);
}

// What a project with no issue says.
const EMPTY = {
	title: "No issues in this project",
	text: "Break the project into issues, each a piece of work someone owns. Make one here, or ask the agent to break the brief into issues.",
};

// The path's last step: the project's name, once loaded.
function nameOf(project: Loaded<Project>): string | null {
	if (project.state !== "ready") return null;
	return project.data.name;
}

// Deletes the project, its issues staying with none, and goes back to the list.
function Remove({ id, onRemoved }: { id: string; onRemoved: () => void }) {
	return (
		<IconButton
			label="Delete this project"
			hint="Its issues stay, belonging to no project. To give up on it, cancel it instead."
			icon={<Trash2 aria-hidden="true" className="size-4" />}
			onClick={async () => {
				if (await attempt(() => api.removeProject(id))) onRemoved();
			}}
		/>
	);
}

function Sheet({ project, team, today }: { project: Loaded<Project>; team: Team; today: Date }) {
	if (project.state === "loading") return <Loading />;
	if (project.state === "failed") return <Unavailable what="this project" />;
	return <Head project={project.data} team={team} today={today} />;
}

// The project above its issues: name, summary, properties, progress and brief.
function Head({ project, team, today }: { project: Project; team: Team; today: Date }) {
	const save = (change: ProjectChange) =>
		attempt(() => api.updateProject({ id: project.id, change }));
	return (
		<header className="flex flex-col gap-3 border-hairline border-b px-6 pt-6 pb-5">
			<span className="flex size-8 items-center justify-center rounded-md bg-hairline-soft">
				<Box aria-hidden="true" className="size-4 text-body" />
			</span>
			<Editable
				value={project.name}
				label="The project's name"
				singleLine
				save={(name) => save({ name })}
				className="text-heading-lg text-ink"
			/>
			<Editable
				value={summaryOf(project.summary)}
				label="The project's summary"
				placeholder="Add a short summary…"
				singleLine
				save={(summary) => save({ summary })}
				className="text-body-lg text-body"
			/>
			<div className="flex flex-wrap items-center gap-1.5">
				<ProjectStatusPicker status={project.status} onChange={(status) => save({ status })} />
				<PriorityPicker
					look="chip"
					priority={project.priority}
					onChange={(priority) => save({ priority })}
				/>
				<AssigneePicker
					look="chip"
					kind="lead"
					assigneeId={project.leadId}
					members={team.members}
					me={team.me}
					onChange={(leadId) => save({ leadId })}
				/>
				<DayPicker
					day={project.startOn}
					today={today}
					what={DAYS.start}
					onChange={(startOn) => save({ startOn })}
				/>
				<DayPicker
					day={project.targetOn}
					today={today}
					what={DAYS.target}
					onChange={(targetOn) => save({ targetOn })}
				/>
				<Progress done={project.issues.done} total={project.issues.total} />
			</div>
			<Brief project={project} />
		</header>
	);
}

// The summary as its field shows it: empty for none.
function summaryOf(summary: string | null): string {
	if (summary === null) return "";
	return summary;
}

// How far its issues are, after its chips: "◔ 3/8 · 37%".
function Progress({ done, total }: { done: number; total: number }) {
	return (
		<span className="ms-1 flex items-center gap-1.5 text-body-sm text-mute tabular-nums">
			<ProgressIcon done={done} total={total} />
			{done}/{total} · {percentOf({ done, total })}%
		</span>
	);
}

// Its brief, saved a moment after each pause; emptied, it is taken off.
function Brief({ project }: { project: Project }) {
	const save = useAutosave(async (description: string) => {
		const written = description.trim() === "" ? null : description;
		await api.updateProject({ id: project.id, change: { description: written } });
	}, project.id);
	return (
		<div className="min-h-16 pt-1">
			<MarkdownEditor
				value={briefOf(project.description)}
				onChange={save}
				label="The project's brief"
				placeholder="Write the brief: why, what, by when. Type / for headings, lists, images…"
				library={library}
			/>
		</div>
	);
}

// What the editor opens on: the brief, or an empty page for a project with none.
function briefOf(description: string | null): string {
	if (description === null) return "";
	return description;
}

// A project's shape while it loads: its mark, a name, a summary and its chips.
function Loading() {
	return (
		<div className="flex flex-col gap-3 border-hairline border-b px-6 pt-6 pb-5">
			<span className="sr-only">Loading the project</span>
			<Skeleton className="size-8 rounded-md" />
			<Skeleton className="h-8 w-1/2" />
			<Skeleton className="h-5 w-2/3" />
			<div className="flex gap-1.5">
				<Skeleton className="h-7 w-24 rounded-full" />
				<Skeleton className="h-7 w-20 rounded-full" />
			</div>
		</div>
	);
}
