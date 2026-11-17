import type { ProjectId } from "@xsocial/common";
import { Button, Chip, IconButton, MarkdownEditor, quoteSource, Skeleton } from "@xsocial/ui";
import { ArrowRight, Box, Plus, Trash2 } from "lucide-react";
import { startTransition, useOptimistic } from "react";
import { z } from "zod";

import {
	api,
	type IssueStatus,
	type Project,
	type ProjectChange,
	ProjectSchema,
	toastFailure,
} from "@/api";
import type { Topic } from "@/changes";
import { LiveLine } from "@/components/common/line";
import { Unavailable } from "@/components/common/unavailable";
import { Viewers } from "@/components/common/viewers";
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
import { useFresh } from "@/live/fresh";
import { useLive } from "@/live/item";
import { fillText, type LiveText, PAGE, SUMMARY, TITLE, useLiveText } from "@/live/text";

/**
 * What a project holds: itself ("projects") and how far its issues are, done of all ("issues": an
 * issue made, moved or completed changes its progress).
 */
const PROJECT_TOPICS: readonly Topic[] = ["projects", "issues"];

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
	id: ProjectId;
	team: Team;
	today: Date;
	// Back to the list of projects.
	onBack: () => void;
	onOpenIssue: (id: string) => void;
	// Makes an issue in the project, in this status, or the page's own when null.
	onNewIssue: (status: IssueStatus | null) => void;
}) {
	const [project] = useCommand(() => api.project(id), id, { topics: PROJECT_TOPICS });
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
				<Viewers item={{ kind: "project", id }} size="sm" />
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
	id: ProjectId;
	onList: () => void;
	onOverview: () => void;
}) {
	const [project] = useCommand(() => api.project(id), id, { topics: PROJECT_TOPICS });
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

/**
 * Deletes the project, its issues staying with none, optimistically: back to the list at once,
 * which loads again without it; a refusal toasts, and the list's reload shows it still there.
 */
function Remove({ id, onRemoved }: { id: ProjectId; onRemoved: () => void }) {
	/** Goes back to the list at once, then deletes the project. */
	function remove() {
		onRemoved();
		toastFailure(api.removeProject(id));
	}
	return (
		<IconButton
			label="Delete this project"
			hint="Its issues stay, belonging to no project. To give up on it, cancel it instead."
			icon={<Trash2 aria-hidden="true" className="size-4" />}
			onClick={remove}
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
		<Opened
			loaded={project.data}
			tab={tab}
			team={team}
			today={today}
			onOpenIssue={onOpenIssue}
			onNewIssue={onNewIssue}
		/>
	);
}

// The loaded project's two columns, written live (`useLiveProject`).
function Opened({
	loaded,
	...shown
}: {
	loaded: Project;
	tab: Tab;
	team: Team;
	today: Date;
	onOpenIssue: (id: string) => void;
	onNewIssue: (status: IssueStatus | null) => void;
}) {
	const written = useLiveProject(loaded);
	return (
		<div className="flex min-h-0 flex-1">
			<div className="min-w-0 flex-1 overflow-y-auto">
				<Shown written={written} {...shown} />
			</div>
			<ProjectSidebar written={written} team={shown.team} today={shown.today} />
		</div>
	);
}

/** The open tab: the overview, or the project's issues. */
function Shown({
	written,
	tab,
	team,
	today,
	onOpenIssue,
	onNewIssue,
}: {
	written: LiveProject;
	tab: Tab;
	team: Team;
	today: Date;
	onOpenIssue: (id: string) => void;
	onNewIssue: (status: IssueStatus | null) => void;
}) {
	if (tab === "overview") return <Overview written={written} />;
	return (
		<IssueList
			filter={projectOf(written.project.id)}
			listKey={`project:${written.project.id}`}
			empty={EMPTY}
			team={team}
			today={today}
			onOpen={onOpenIssue}
			onNew={onNewIssue}
		/>
	);
}

// A project written live by everyone with it open (live/): its name, summary and description
// shared as they are typed, and each save's answer shared, so a property set in one window shows
// in all as it is saved (live/fresh.ts). `project` is the freshest, to show; `send` saves a
// change, its answer shared (failing as the route does); `save` the same, a failure a toast.
type LiveProject = {
	project: Project;
	send: (change: ProjectChange) => Promise<void>;
	save: (change: ProjectChange) => void;
	name: LiveText;
	summary: LiveText;
	description: LiveText;
};

/** The project `loaded` written live: one room for all of it, which its page's parts share. */
function useLiveProject(loaded: Project): LiveProject {
	/** The project's room, its name, summary and description filled from `loaded` when empty. */
	const live = useLive({ kind: "project", id: loaded.id }, (doc) => {
		fillText(doc, TITLE, "line", loaded.name);
		fillText(doc, SUMMARY, "line", summaryOf(loaded.summary));
		fillText(doc, PAGE, "page", descriptionOf(loaded.description));
	});

	/** The freshest project, `loaded` or a save's answer shared in the room, and how to share one. */
	const [fresh, answered] = useFresh(live, loaded, ProjectSchema);

	/**
	 * What is changed shows at once, held until the app's answer, shared, replaces it; a refusal
	 * toasts and shows the project as it was.
	 */
	const [project, show] = useOptimistic(fresh, changedProject);

	const name = useLiveText(live, { part: TITLE, format: "line", saved: project.name });
	const summary = useLiveText(live, {
		part: SUMMARY,
		format: "line",
		saved: summaryOf(project.summary),
	});
	const description = useLiveText(live, {
		part: PAGE,
		format: "page",
		saved: descriptionOf(project.description),
	});

	/** Saves `change`, sharing the app's answer in the room; a refusal throws, as the route does. */
	const send = async (change: ProjectChange) =>
		answered(await api.updateProject({ id: project.id, change }));

	/** Shows `change` at once, then saves it, held until the answer; a refusal a toast. */
	const save = (change: ProjectChange) => {
		startTransition(async () => {
			show(change);
			await toastFailure(send(change));
		});
	};
	return { project, send, save, name, summary, description };
}

/**
 * A project as `change` leaves it: each part given replaces what it had, every part being the
 * project's own.
 *
 *   status planned, lead none + { status: "started" } → status started, lead none
 */
function changedProject(project: Project, change: ProjectChange): Project {
	return { ...project, ...change };
}

// The overview, a reading column: the project's mark, its name and summary, then its
// description. A summary emptied is taken off; a name can't be.
function Overview({ written }: { written: LiveProject }) {
	const { project, send } = written;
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
					<LiveLine
						id={project.id}
						text={written.name}
						value={project.name}
						label="The project's name"
						required
						save={(name) => send({ name })}
						className="text-heading-md text-ink"
					/>
					<LiveLine
						id={project.id}
						text={written.summary}
						value={summaryOf(project.summary)}
						label="The project's summary"
						placeholder="Add a short summary…"
						required={false}
						save={(summary) => send({ summary: summary.trim() === "" ? null : summary })}
						className="text-body-md text-mute"
					/>
				</div>
			</header>
			<section aria-label="Description" className="flex flex-col gap-2">
				<h2 className="text-label-sm text-mute">Description</h2>
				<Description written={written} />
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
// live by everyone with the project open (live/text.ts).
function Description({ written }: { written: LiveProject }) {
	const { project, send, description: text } = written;
	const save = useAutosave(async (description: string) => {
		text.saving(description);
		await send({ description: description.trim() === "" ? null : description });
	}, project.id);
	return (
		<MarkdownEditor
			value={descriptionOf(project.description)}
			shared={text.shared}
			onChange={(description) => {
				text.wrote(description);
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
function ProjectSidebar({
	written,
	team,
	today,
}: {
	written: LiveProject;
	team: Team;
	today: Date;
}) {
	const { project, save } = written;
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

// Who made it and when, the only thing a project's activity keeps: "(JD) Jane Doe created the
// project · Oct 12"; "someone" for one who left the org.
function Made({ project, team, today }: { project: Project; team: Team; today: Date }) {
	const maker = memberOf(team.members, project.createdBy);
	return (
		<p className="flex items-center gap-2 px-2 py-1 text-body-sm text-mute">
			<MemberAvatar member={maker} size="xs" />
			<span>
				<span className="font-medium text-ink">{nameOf(maker)}</span> created the project ·{" "}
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
