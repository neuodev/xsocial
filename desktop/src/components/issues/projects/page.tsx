import {
	Button,
	Chip,
	Editable,
	IconButton,
	MarkdownEditor,
	quoteSource,
	Skeleton,
} from "@xsocial/ui";
import { ArrowRight, Box, Plus, Trash2 } from "lucide-react";
import { z } from "zod";

import { api, attempt, type IssueStatus, type Project, type ProjectChange } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { library } from "@/components/content/library";
import { BarActions } from "@/components/frame";
import { madeName } from "@/components/issues/days";
import { projectOf } from "@/components/issues/grouping";
import { ProgressIcon } from "@/components/issues/icons";
import { IssueList } from "@/components/issues/list";
import { memberOf, nameOf, type Team } from "@/components/issues/people";
import {
	AssigneePicker,
	DAYS,
	DayPicker,
	PriorityPicker,
	ProjectStatusPicker,
} from "@/components/issues/pickers";
import { percentOf } from "@/components/issues/projects/progress";
import { Card, Field, Sidebar, SidebarSkeleton } from "@/components/issues/sidebar";
import { MemberAvatar } from "@/components/org/avatar";
import { useAutosave } from "@/hooks/autosave";
import { type Loaded, useCommand } from "@/hooks/command";
import { useDetail } from "@/hooks/frame";
import { useRemembered } from "@/hooks/remembered";
import { useLivePage } from "@/live/page";

// A project's page, Linear's: two tabs under the bar, Overview and Issues (the last one opened
// remembered), beside its sidebar's cards (sidebar.tsx): its properties, each named beside its
// value, which opens its menu, how far its issues are, and who made it. Overview is a reading
// column: its mark, its name and summary, edited where they show, and its description, a rich
// editor saved a moment after each pause. Issues lists them, grouped by status, as a page of Work
// does. Its name ends the panel's path, "Projects" going back to the list; at
// the bar's right, delete and "+ New issue" in it, the page's one primary action.
//
//   Work › Projects › Hiring series                                   🗑  (+ New issue)
//   [Overview]  Issues
//   ┌──────────────────────────────────────────┬───────────────────────────────┐
//   │   ▢                                      │ ┌ Properties ─────────────────┐ │
//   │   Hiring series                          │ │ Status    ◔ In Progress     │ │
//   │   Five posts on how we hire              │ │ Priority  ▮▮▯ High          │ │
//   │                                          │ │ Lead      (j) jane          │ │
//   │   Description                            │ │ Dates     🗓 Oct 12 → Nov 20 │ │
//   │   ## Why …                               │ │ Progress  ◔ 3/8 · 37%       │ │
//   │                                          │ └─────────────────────────────┘ │
//   └──────────────────────────────────────────┴───────────────────────────────┘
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
	const [tab, setTab] = useRemembered("project-tab", TabSchema, "overview");
	// The path: Work › Projects › Hiring, and › Issues on that tab, its project going back to
	// Overview.
	useDetail(titleOf(project), onBack);
	useDetail(tabStepOf(tab), () => setTab("overview"));
	return (
		<div className="flex h-full flex-col">
			<Tabs tab={tab} onTab={setTab} />
			<Body
				project={project}
				tab={tab}
				team={team}
				today={today}
				onOpenIssue={onOpenIssue}
				onNewIssue={onNewIssue}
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
		</div>
	);
}

// The page's tabs.
const TabSchema = z.enum(["overview", "issues"]);
type Tab = z.infer<typeof TabSchema>;

// The tab's step in the path: "Issues"; none for Overview, which is the project's page itself.
function tabStepOf(tab: Tab): string | null {
	if (tab === "issues") return "Issues";
	return null;
}

// The project's steps in the path while one of its issues shows on a page of its own, in the
// project's place (issues.tsx): the project, going back to the list of projects (`onList`), and
// its Issues tab when the issue was opened there, going back to the project's Overview
// (`onOverview`). The issue's own step, after them, goes back to the project.
//
//   Work › Projects › Hiring › Issues › #15 Evaluate…
export function ProjectSteps({
	id,
	onList,
	onOverview,
}: {
	id: string;
	onList: () => void;
	onOverview: () => void;
}) {
	const [project] = useCommand(() => api.project(id), id);
	const [tab, setTab] = useRemembered("project-tab", TabSchema, "overview");
	useDetail(titleOf(project), onList);
	useDetail(tabStepOf(tab), () => {
		setTab("overview");
		onOverview();
	});
	return null;
}

// Overview and Issues, Linear's chips, under the bar.
function Tabs({ tab, onTab }: { tab: Tab; onTab: (tab: Tab) => void }) {
	return (
		<nav aria-label="The project's tabs" className="flex h-11 shrink-0 items-center gap-1 px-4">
			<Chip label="Overview" active={tab === "overview"} onClick={() => onTab("overview")} />
			<Chip label="Issues" active={tab === "issues"} onClick={() => onTab("issues")} />
		</nav>
	);
}

// What a project with no issue says.
const EMPTY = {
	title: "No issues in this project",
	text: "Break the project into issues, each a piece of work someone owns. Make one here, or ask the agent to break the description into issues.",
};

// The path's last step: the project's name, once loaded.
function titleOf(project: Loaded<Project>): string | null {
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

// The open tab beside the sidebar, each scrolling on its own, once the project is loaded.
function Body({
	project,
	tab,
	team,
	today,
	onOpenIssue,
	onNewIssue,
}: {
	project: Loaded<Project>;
	tab: Tab;
	team: Team;
	today: Date;
	onOpenIssue: (id: string) => void;
	onNewIssue: (status: IssueStatus | null) => void;
}) {
	if (project.state === "loading") return <Loading />;
	if (project.state === "failed") return <Unavailable what="this project" />;
	return (
		<div className="flex min-h-0 flex-1">
			<div className="min-w-0 flex-1 overflow-y-auto">
				<Shown
					project={project.data}
					tab={tab}
					team={team}
					today={today}
					onOpenIssue={onOpenIssue}
					onNewIssue={onNewIssue}
				/>
			</div>
			<ProjectSidebar project={project.data} team={team} today={today} />
		</div>
	);
}

// The open tab: the overview, or the project's issues.
function Shown({
	project,
	tab,
	team,
	today,
	onOpenIssue,
	onNewIssue,
}: {
	project: Project;
	tab: Tab;
	team: Team;
	today: Date;
	onOpenIssue: (id: string) => void;
	onNewIssue: (status: IssueStatus | null) => void;
}) {
	if (tab === "overview") return <Overview project={project} />;
	return (
		<IssueList
			filter={projectOf(project.id)}
			listKey={`project:${project.id}`}
			empty={EMPTY}
			team={team}
			today={today}
			onOpen={onOpenIssue}
			onNew={onNewIssue}
		/>
	);
}

// The overview, a reading column: the project's mark, its name and summary, then its description.
function Overview({ project }: { project: Project }) {
	const save = (change: ProjectChange) =>
		attempt(() => api.updateProject({ id: project.id, change }));
	return (
		<article
			className="mx-auto flex max-w-3xl flex-col gap-6 px-10 pt-8 pb-16"
			{...quoteSource({ title: project.name, kind: "project", id: project.id })}
		>
			<header className="flex flex-col gap-3">
				<span className="flex size-8 items-center justify-center rounded-md bg-hairline-soft">
					<Box aria-hidden="true" className="size-4 text-body" />
				</span>
				<div className="flex flex-col gap-1">
					<Editable
						value={project.name}
						label="The project's name"
						format="line"
						save={(name) => save({ name })}
						className="text-heading-md text-ink"
					/>
					<Editable
						value={summaryOf(project.summary)}
						label="The project's summary"
						placeholder="Add a short summary…"
						format="line"
						save={(summary) => save({ summary })}
						className="text-body-md text-mute"
					/>
				</div>
			</header>
			<section aria-label="Description" className="flex flex-col gap-2">
				<h2 className="text-label-sm text-mute">Description</h2>
				<Description project={project} />
			</section>
		</article>
	);
}

// The summary as its field shows it: empty for none.
function summaryOf(summary: string | null): string {
	if (summary === null) return "";
	return summary;
}

// Its description, saved a moment after each pause; emptied, it is taken off. It is written
// live by everyone with the project open (live/page.ts).
function Description({ project }: { project: Project }) {
	const page = useLivePage({ kind: "project", id: project.id }, descriptionOf(project.description));
	const save = useAutosave(async (description: string) => {
		const written = description.trim() === "" ? null : description;
		page.saving(description);
		await api.updateProject({ id: project.id, change: { description: written } });
	}, project.id);
	return (
		<MarkdownEditor
			value={descriptionOf(project.description)}
			shared={page.shared}
			onChange={(description) => {
				page.wrote(description);
				save(description);
			}}
			label="The project's description"
			placeholder="Add a description: why, what, by when. Type / for headings, lists, images…"
			library={library}
		/>
	);
}

// What the editor opens on: the description, or an empty page for a project with none.
function descriptionOf(description: string | null): string {
	if (description === null) return "";
	return description;
}

// The sidebar's cards: the project's properties, then who made it and when.
function ProjectSidebar({ project, team, today }: { project: Project; team: Team; today: Date }) {
	const save = (change: ProjectChange) =>
		attempt(() => api.updateProject({ id: project.id, change }));
	return (
		<Sidebar label="The project's properties">
			<Card title="Properties">
				<Field name="Status">
					<ProjectStatusPicker
						look="row"
						status={project.status}
						onChange={(status) => save({ status })}
					/>
				</Field>
				<Field name="Priority">
					<PriorityPicker
						look="row"
						priority={project.priority}
						onChange={(priority) => save({ priority })}
					/>
				</Field>
				<Field name="Lead">
					<AssigneePicker
						look="row"
						kind="lead"
						assigneeId={project.leadId}
						members={team.members}
						me={team.me}
						onChange={(leadId) => save({ leadId })}
					/>
				</Field>
				<Field name="Dates">
					<DayPicker
						look="row"
						day={project.startOn}
						today={today}
						what={DAYS.start}
						onChange={(startOn) => save({ startOn })}
					/>
					<ArrowRight aria-hidden="true" className="size-3.5 shrink-0 text-faint" />
					<DayPicker
						look="row"
						day={project.targetOn}
						today={today}
						what={DAYS.target}
						onChange={(targetOn) => save({ targetOn })}
					/>
				</Field>
				<Field name="Progress">
					<Progress done={project.issues.done} total={project.issues.total} />
				</Field>
			</Card>
			<Card title="Activity">
				<Made project={project} team={team} today={today} />
			</Card>
		</Sidebar>
	);
}

// How far its issues are: "◔ 3/8 · 37%".
function Progress({ done, total }: { done: number; total: number }) {
	return (
		<span className="flex h-8 items-center gap-1.5 px-2 text-body-sm text-body tabular-nums">
			<ProgressIcon done={done} total={total} />
			{done}/{total} · {percentOf({ done, total })}%
		</span>
	);
}

// Who made it and when, the only thing a project's activity keeps: "(j) jane created the project
// · Oct 12"; "someone" for one who left the org.
function Made({ project, team, today }: { project: Project; team: Team; today: Date }) {
	const maker = memberOf(team.members, project.createdBy);
	const email = maker === null ? "someone" : maker.email;
	return (
		<p className="flex items-center gap-2 px-2 py-1 text-body-sm text-mute">
			<MemberAvatar member={maker} size="xs" />
			<span>
				<span className="font-medium text-ink">{nameOf(email)}</span> created the project ·{" "}
				{madeName(project.createdAt, today)}
			</span>
		</p>
	);
}

// A project's page while it loads: its mark, a name and a summary, beside the sidebar.
function Loading() {
	return (
		<div className="flex min-h-0 flex-1">
			<span className="sr-only">Loading the project</span>
			<div className="mx-auto flex w-full max-w-3xl flex-1 flex-col gap-3 px-10 pt-8">
				<Skeleton className="size-8 rounded-md" />
				<Skeleton className="h-6 w-1/2" />
				<Skeleton className="h-4 w-2/3" />
			</div>
			<SidebarSkeleton />
		</div>
	);
}
