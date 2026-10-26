import { Button, EmptyState, More, Skeleton } from "@xsocial/ui";
import { CalendarDays, Plus } from "lucide-react";
import { useState } from "react";

import { api, type IssueStatus, type Project } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { BarActions } from "@/components/frame";
import { IssuesArt } from "@/components/issues/art";
import { dueName } from "@/components/issues/days";
import {
	PROJECT_STATUS_NAMES,
	PriorityIcon,
	ProgressIcon,
	ProjectStatusIcon,
} from "@/components/issues/icons";
import { memberOf, type Team } from "@/components/issues/people";
import { Initial } from "@/components/issues/pickers";
import { ProjectComposer } from "@/components/issues/projects/composer";
import { grouped, type ProjectGroup, percentOf } from "@/components/issues/projects/grouping";
import { ProjectPage } from "@/components/issues/projects/page";
import { usePages } from "@/hooks/pages";

// Tasks' Projects page: the org's projects, Linear's list, grouped by status, each row opening the
// project's page in the list's place (page.tsx), "Projects" in the path going back. "+ New
// project" at the bar's right, the page's one primary action, opens its dialog (composer.tsx).
//
//   Tasks › Projects                                         (+ New project)
//   ◔ In Progress  2
//   ◔ Hiring series   Five posts on how we hire   ▮▮▯  (j)  🗓 Dec 18   ◔ 37%
//   ◔ Launch                                      ---       🗓 Nov 30   ◔ 0%
export function Projects({
	team,
	today,
	onOpenIssue,
	onNewIssue,
}: {
	team: Team;
	today: Date;
	onOpenIssue: (id: string) => void;
	// Makes an issue in the project `projectId`, in this status (the page's own when null).
	onNewIssue: (projectId: string, status: IssueStatus | null) => void;
}) {
	const [opened, setOpened] = useState<string | null>(null);
	const [creating, setCreating] = useState(false);
	if (opened !== null) {
		return (
			<ProjectPage
				key={opened}
				id={opened}
				team={team}
				today={today}
				onBack={() => setOpened(null)}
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
			<ProjectList team={team} today={today} onOpen={setOpened} onNew={() => setCreating(true)} />
			<ProjectComposer
				open={creating}
				team={team}
				today={today}
				onClose={() => setCreating(false)}
				onCreated={(id) => {
					setCreating(false);
					setOpened(id);
				}}
			/>
		</>
	);
}

function ProjectList({
	team,
	today,
	onOpen,
	onNew,
}: {
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	onNew: () => void;
}) {
	const [projects, more] = usePages(
		(from) => api.projects([], from),
		"projects",
		(project) => project.id,
	);
	if (projects.state === "loading") return <ListSkeleton />;
	if (projects.state === "failed") return <Unavailable what="the projects" />;
	if (projects.data.items.length === 0) return <NoProjects onNew={onNew} />;
	return (
		<div className="flex flex-col pb-6">
			{grouped(projects.data.items).map((group) => (
				<StatusGroup key={group.status} group={group} team={team} today={today} onOpen={onOpen} />
			))}
			<More next={projects.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</div>
	);
}

function StatusGroup({
	group,
	team,
	today,
	onOpen,
}: {
	group: ProjectGroup;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
}) {
	const name = PROJECT_STATUS_NAMES[group.status];
	return (
		<section aria-label={name}>
			<header className="sticky top-0 z-20 flex h-9 items-center gap-2 bg-hairline-soft px-4">
				<ProjectStatusIcon status={group.status} />
				<h2 className="text-label-sm text-ink">{name}</h2>
				<span className="text-body-sm text-mute tabular-nums">{group.projects.length}</span>
			</header>
			<ul>
				{group.projects.map((project) => (
					<ProjectRow
						key={project.id}
						project={project}
						team={team}
						today={today}
						onOpen={onOpen}
					/>
				))}
			</ul>
		</section>
	);
}

// One project's row: its status and name, its summary in grey, then its priority, lead, target day
// and how far its issues are. The whole row opens it.
function ProjectRow({
	project,
	team,
	today,
	onOpen,
}: {
	project: Project;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
}) {
	return (
		<li>
			<button
				type="button"
				onClick={() => onOpen(project.id)}
				className="flex h-10 w-full cursor-pointer items-center gap-3 px-4 text-start hover:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link"
			>
				<ProjectStatusIcon status={project.status} />
				<span dir="auto" className="shrink-0 truncate text-label-sm text-ink">
					{project.name}
				</span>
				<Summary summary={project.summary} />
				<span className="ms-auto flex shrink-0 items-center gap-3">
					<PriorityIcon priority={project.priority} />
					<Lead team={team} leadId={project.leadId} />
					<Target day={project.targetOn} today={today} />
					<span className="flex w-14 items-center justify-end gap-1.5 text-body-sm text-mute tabular-nums">
						<ProgressIcon done={project.issues.done} total={project.issues.total} />
						{percentOf(project.issues)}%
					</span>
				</span>
			</button>
		</li>
	);
}

function Summary({ summary }: { summary: string | null }) {
	if (summary === null) return null;
	return (
		<span dir="auto" className="min-w-0 truncate text-body-sm text-mute">
			{summary}
		</span>
	);
}

// Its lead's initial; a blank space of its size for none, so the columns line up.
function Lead({ team, leadId }: { team: Team; leadId: string | null }) {
	const lead = memberOf(team.members, leadId);
	if (lead === null) return <span aria-hidden="true" className="size-4" />;
	return <Initial email={lead.email} />;
}

// Its target day, "🗓 Dec 18"; nothing without one.
function Target({ day, today }: { day: string | null; today: Date }) {
	if (day === null) return <span aria-hidden="true" className="w-16" />;
	return (
		<span className="flex w-16 items-center gap-1 text-body-sm text-body">
			<CalendarDays className="size-3.5" aria-hidden="true" />
			{dueName(day, today)}
		</span>
	);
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

// The list's shape while it loads: a header and a few rows.
function ListSkeleton() {
	return (
		<div className="flex flex-col">
			<span className="sr-only">Loading the projects</span>
			<div className="flex h-9 items-center bg-hairline-soft px-4">
				<Skeleton className="h-3.5 w-24" />
			</div>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

function RowSkeleton() {
	return (
		<div className="flex h-10 items-center gap-3 px-4">
			<Skeleton className="size-3.5" />
			<Skeleton className="h-3.5 w-40" />
			<Skeleton className="ms-auto h-3.5 w-24" />
		</div>
	);
}
