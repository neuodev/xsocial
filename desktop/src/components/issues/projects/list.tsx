import type { ProjectId } from "@xsocial/common";
import { Button, EmptyState, More, Skeleton } from "@xsocial/ui";
import { Plus } from "lucide-react";
import { useState } from "react";

import { api, type IssueStatus, type Project } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Viewers } from "@/components/common/viewers";
import { BarActions } from "@/components/frame";
import { IssuesArt } from "@/components/issues/art";
import { dueName } from "@/components/issues/days";
import {
	PRIORITY_NAMES,
	PriorityIcon,
	ProgressIcon,
	ProjectStatusIcon,
} from "@/components/issues/icons";
import { memberOf, nameOf, type Team } from "@/components/issues/people";
import { ProjectComposer } from "@/components/issues/projects/composer";
import { ProjectPage } from "@/components/issues/projects/page";
import { percentOf } from "@/components/issues/projects/progress";
import { MemberAvatar } from "@/components/org/avatar";
import { usePages } from "@/hooks/pages";

// Work's Projects page: the org's projects, Linear's table, its column names over it, in the app's
// order (by status, then name), each row opening the project's page in the table's place
// (page.tsx), "Projects" in the path going back. "+ New project" at the bar's right, the page's
// one primary action, opens its dialog (composer.tsx).
//
//   Work › Projects                                                       (+ New project)
//   Name                                Priority   Lead        Target date   Issues  Progress
//   ◔ Hiring series  Five posts on how  ▮▮▯ High   (j) jane    Dec 18             8  ◔ 37%
//   ○ Launch                            --- None                Nov 30             0  ○ 0%
export function Projects({
	team,
	today,
	opened,
	onOpen,
	onOpenIssue,
	onNewIssue,
}: {
	team: Team;
	today: Date;
	// The project open on its page; null for the table. Kept by the screen, so going back from one
	// of its issues' pages returns to it.
	opened: ProjectId | null;
	onOpen: (id: ProjectId | null) => void;
	onOpenIssue: (id: string) => void;
	// Makes an issue in the project `projectId`, in this status (the page's own when null).
	onNewIssue: (projectId: ProjectId, status: IssueStatus | null) => void;
}) {
	const [creating, setCreating] = useState(false);
	if (opened !== null) {
		return (
			<ProjectPage
				key={opened}
				id={opened}
				team={team}
				today={today}
				onBack={() => onOpen(null)}
				onOpenIssue={onOpenIssue}
				onNewIssue={(status) => onNewIssue(opened, status)}
			/>
		);
	}
	return (
		<>
			<BarActions>
				<Button
					variant="primary"
					icon={<Plus aria-hidden="true" />}
					onClick={() => setCreating(true)}
				>
					New project
				</Button>
			</BarActions>
			<ProjectTable team={team} today={today} onOpen={onOpen} onNew={() => setCreating(true)} />
			<ProjectComposer
				open={creating}
				team={team}
				today={today}
				onClose={() => setCreating(false)}
				onCreated={(id) => {
					setCreating(false);
					onOpen(id);
				}}
			/>
		</>
	);
}

// The table's columns, the same for its names and every row, so they line up: the name taking
// what is left, then priority, lead, target date, issues and progress at fixed widths.
const COLUMNS =
	"grid grid-cols-[minmax(0,1fr)_6rem_9rem_6.5rem_3.5rem_5rem] items-center gap-3 px-3";

function ProjectTable({
	team,
	today,
	onOpen,
	onNew,
}: {
	team: Team;
	today: Date;
	onOpen: (id: ProjectId) => void;
	onNew: () => void;
}) {
	const [projects, more] = usePages((from) => api.projects([], from), "projects", {
		id: (project) => project.id,
		topics: ["projects", "issues"],
	});
	if (projects.state === "loading") return <TableSkeleton />;
	if (projects.state === "failed") return <Unavailable what="the projects" />;
	if (projects.data.items.length === 0) return <NoProjects onNew={onNew} />;
	return (
		<div className="flex flex-col px-2 pb-6">
			<Names />
			<ul className="flex flex-col gap-px">
				{projects.data.items.map((project) => (
					<ProjectRow
						key={project.id}
						project={project}
						team={team}
						today={today}
						onOpen={onOpen}
					/>
				))}
			</ul>
			<More next={projects.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</div>
	);
}

// The columns' names, in grey, staying at the top as the rows scroll under them.
function Names() {
	return (
		<div
			aria-hidden="true"
			className={`sticky top-0 z-20 h-9 bg-canvas-elevated text-body-sm text-mute ${COLUMNS}`}
		>
			<span>Name</span>
			<span>Priority</span>
			<span>Lead</span>
			<span>Target date</span>
			<span className="text-end">Issues</span>
			<span>Progress</span>
		</div>
	);
}

// One project's row: its status and name, its summary in grey, then its priority, lead, target
// day, how many issues it has and how far they are. The whole row opens it.
function ProjectRow({
	project,
	team,
	today,
	onOpen,
}: {
	project: Project;
	team: Team;
	today: Date;
	onOpen: (id: ProjectId) => void;
}) {
	return (
		<li>
			<button
				type="button"
				onClick={() => onOpen(project.id)}
				className={`h-10 w-full cursor-pointer rounded-sm text-start text-body-sm text-body hover:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link ${COLUMNS}`}
			>
				<span className="flex min-w-0 items-center gap-2.5">
					<ProjectStatusIcon status={project.status} />
					<span dir="auto" className="shrink-0 truncate text-label-sm text-ink">
						{project.name}
					</span>
					<Summary summary={project.summary} />
					<Viewers item={{ kind: "project", id: project.id }} size="xs" />
				</span>
				<span className="flex items-center gap-1.5">
					<PriorityIcon priority={project.priority} />
					{PRIORITY_NAMES[project.priority]}
				</span>
				<Lead team={team} leadId={project.leadId} />
				<Target day={project.targetOn} today={today} />
				<span className="text-end tabular-nums">{project.issues.total}</span>
				<span className="flex items-center gap-1.5 tabular-nums">
					<ProgressIcon done={project.issues.done} total={project.issues.total} />
					{percentOf(project.issues)}%
				</span>
			</button>
		</li>
	);
}

function Summary({ summary }: { summary: string | null }) {
	if (summary === null) return null;
	return (
		<span dir="auto" className="min-w-0 truncate text-mute">
			{summary}
		</span>
	);
}

// Its lead's initial and name; nothing for none.
function Lead({ team, leadId }: { team: Team; leadId: string | null }) {
	const lead = memberOf(team.members, leadId);
	if (lead === null) return <span />;
	return (
		<span className="flex min-w-0 items-center gap-1.5">
			<MemberAvatar member={lead} size="xs" />
			<span className="truncate">{nameOf(lead)}</span>
		</span>
	);
}

// Its target day, "Dec 18"; nothing without one.
function Target({ day, today }: { day: string | null; today: Date }) {
	if (day === null) return <span />;
	return <span>{dueName(day, today)}</span>;
}

function NoProjects({ onNew }: { onNew: () => void }) {
	return (
		<EmptyState
			art={<IssuesArt />}
			title="No projects yet"
			text="A project is a larger outcome, with a lead and a target date: a launch, a hiring series, a new site. Its issues are the work towards it."
			action={
				<Button variant="ghost" icon={<Plus aria-hidden="true" />} onClick={onNew}>
					New project
				</Button>
			}
		/>
	);
}

// The table's shape while it loads: its columns' names and a few rows.
function TableSkeleton() {
	return (
		<div className="flex flex-col px-2">
			<span className="sr-only">Loading the projects</span>
			<div className="flex h-9 items-center px-3">
				<Skeleton className="h-3 w-12" />
			</div>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

function RowSkeleton() {
	return (
		<div className="flex h-10 items-center gap-3 px-3">
			<Skeleton className="size-3.5" />
			<Skeleton className="h-3.5 w-40" />
			<Skeleton className="ms-auto h-3.5 w-24" />
		</div>
	);
}
