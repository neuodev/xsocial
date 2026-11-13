import type { IssueId, ProjectId } from "@xsocial/common";
import { Button, Skeleton } from "@xsocial/ui";
import { Plus } from "lucide-react";
import { useState } from "react";

import type { AccountStanding, IssueStatus } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { BarActions } from "@/components/frame";
import { Composer, type Draft, draftOf } from "@/components/issues/composer";
import { filterOf, type Origin, seedOf } from "@/components/issues/grouping";
import { useKey } from "@/components/issues/keys";
import { EMPTY, IssueList } from "@/components/issues/list";
import { IssuePage } from "@/components/issues/page";
import type { Team } from "@/components/issues/people";
import { Projects } from "@/components/issues/projects/list";
import { ProjectSteps } from "@/components/issues/projects/page";
import { signedOf, useTeam } from "@/components/issues/team";
import type { WorkPage } from "@/components/navigation";
import type { Loaded } from "@/hooks/command";
import { useShowing } from "@/showing";

/**
 * The Work screen (docs/issues.md, §5.1): the org's issues, Linear-style, a page of them at a
 * time (sections.ts) as a list grouped by status (list.tsx), each opening on its own page in the
 * list's place (page.tsx), going back to it; and on Projects, the org's projects
 * (projects/list.tsx), each opening on its page with its issues. "+ New issue" at the bar's right,
 * an issue list's one primary action, opens the new issue's dialog (composer.tsx), as C does
 * anywhere on the screen, Linear's key, and each group's + does in its status. Claude works the
 * same issues and projects (list_issues, add_issue, add_project…), and the lists reload as anyone
 * changes them.
 *
 *   Work › My issues                                           (+ New issue)
 *   ○ Todo  2                                                              +
 *   ▮▮▯  #42  ○  Draft the hiring post                      (j)    Oct 26
 *
 * What each row, page and dialog picks from (the members, the labels, who is asking) loads once
 * here, the list waiting on it.
 */
export function Work({ page, account }: { page: WorkPage; account: AccountStanding }) {
	const signed = signedOf(account);
	const team = useTeam(account);

	/** The issue open on its page, with the page of Work it was opened from. */
	const [opened, setOpened] = useState<Opened | null>(null);

	/** The project open on Projects, kept here so going back from one of its issues returns to it. */
	const [project, setProject] = useState<ProjectId | null>(null);

	/** The new issue being written in its dialog, if one is open. */
	const [writing, setWriting] = useState<Draft | null>(null);

	/** Opens the issue `id` on its page, from this page of Work. */
	const open = (id: string) => setOpened({ id, page });

	/**
	 * An issue shown from elsewhere (an idea's issues, in Content) opens on its page, from All
	 * issues.
	 */
	useShowing("all", (id) => setOpened({ id, page: "all" }));

	/** Who is asking, whom a new issue on My issues is given to; no one while signed out. */
	const me = signed === null ? null : signed.me;

	/**
	 * A new issue on this page: in a group's status (null for the page's own), under an issue (in
	 * its project), or in a project.
	 */
	const make = (origin: Omit<Origin, "page">) =>
		setWriting(draftOf(seedOf({ page, ...origin }, me)));

	/** A new issue in the group `status` (null for the page's own), as its + and C make. */
	const newIssue = (status: IssueStatus | null) =>
		make({ status, parentId: null, projectId: null });

	/** A new sub-issue of `parentId`, in its project. */
	const newStep = (parentId: IssueId, projectId: ProjectId | null) =>
		make({ status: null, parentId, projectId });

	/** A new issue in the project `projectId`, in the group `status` (null for the page's own). */
	const newInProject = (projectId: ProjectId, status: IssueStatus | null) =>
		make({ status, parentId: null, projectId });

	useKey("c", () => newIssue(null));
	const today = new Date();
	const shown = shownOf(opened, page);
	return (
		<>
			<Lists
				page={page}
				team={team}
				today={today}
				opened={shown}
				project={project}
				onOpen={open}
				onOpenProject={setProject}
				onBack={() => setOpened(null)}
				onNew={newIssue}
				onNewStep={newStep}
				onNewInProject={newInProject}
			/>
			<NewIssue page={page} opened={shown} onNew={() => newIssue(null)} />
			<Composing
				writing={writing}
				team={team}
				today={today}
				onClose={() => setWriting(null)}
				onRefused={setWriting}
			/>
		</>
	);
}

/** The issue open on its page, and the page of Work it was opened from, which it shows on. */
type Opened = {
	/** The issue's id. */
	id: string;
	/** The page of Work it was opened from: "mine". */
	page: WorkPage;
};

/**
 * The issue to show on `page`: the one open, when it was opened from this page; none once the
 * sidebar moved to another, whose list then shows.
 *
 *   opened #42 from mine, page mine    → #42
 *   opened #42 from mine, page backlog → null
 */
function shownOf(opened: Opened | null, page: WorkPage): string | null {
	if (opened === null || opened.page !== page) return null;
	return opened.id;
}

/**
 * "+ New issue" at the bar's right on a list of issues; Projects puts its own actions there, and
 * an issue's page its own (C still makes one).
 */
function NewIssue({
	page,
	opened,
	onNew,
}: {
	page: WorkPage;
	/** The issue shown on its page, if one is. */
	opened: string | null;
	onNew: () => void;
}) {
	if (page === "projects" || opened !== null) return null;
	return (
		<BarActions>
			<Button variant="primary" icon={<Plus aria-hidden="true" />} onClick={onNew}>
				New issue
			</Button>
		</BarActions>
	);
}

/**
 * What the screen shows once the team is loaded: the open issue's page, else the page's list (its
 * issues, or the projects).
 */
function Lists({
	page,
	team,
	today,
	opened,
	project,
	onOpen,
	onOpenProject,
	onBack,
	onNew,
	onNewStep,
	onNewInProject,
}: {
	page: WorkPage;
	team: Loaded<Team>;
	today: Date;
	/** The issue shown on its page, if one is. */
	opened: string | null;
	/** The project open on Projects, if one is. */
	project: ProjectId | null;
	onOpen: (id: string) => void;
	/** Opens a project on Projects; null goes back to their list. */
	onOpenProject: (id: ProjectId | null) => void;
	/** Closes the issue's page, back to what it was opened from. */
	onBack: () => void;
	onNew: (status: IssueStatus | null) => void;
	onNewStep: (parentId: IssueId, projectId: ProjectId | null) => void;
	onNewInProject: (projectId: ProjectId, status: IssueStatus | null) => void;
}) {
	if (team.state === "loading") return <TeamSkeleton />;
	if (team.state === "failed") return <Unavailable what="the org's members and labels" />;
	if (opened !== null) {
		return (
			<>
				<OpenedFrom
					page={page}
					project={project}
					onList={() => {
						onOpenProject(null);
						onBack();
					}}
					onOverview={onBack}
				/>
				<IssuePage
					key={opened}
					id={opened}
					team={team.data}
					today={today}
					onOpen={onOpen}
					onNewStep={onNewStep}
					onBack={onBack}
				/>
			</>
		);
	}
	if (page === "projects") {
		return (
			<Projects
				team={team.data}
				today={today}
				opened={project}
				onOpen={onOpenProject}
				onOpenIssue={onOpen}
				onNewIssue={onNewInProject}
			/>
		);
	}
	return (
		<IssueList
			filter={filterOf(page)}
			listKey={page}
			empty={EMPTY[page]}
			team={team.data}
			today={today}
			onOpen={onOpen}
			onNew={onNew}
		/>
	);
}

/**
 * What an issue's page was opened from, as steps of the path before the issue's: a project, when
 * it was opened from one (Projects, a project open), named before it, by its own steps; nothing
 * from a list of issues, whose page the trail already names (Work › Active).
 */
function OpenedFrom({
	page,
	project,
	onList,
	onOverview,
}: {
	page: WorkPage;
	/** The project open on Projects, if one is. */
	project: ProjectId | null;
	/** Back to the list of projects. */
	onList: () => void;
	/** Back to the project's overview. */
	onOverview: () => void;
}) {
	if (page !== "projects" || project === null) return null;
	return <ProjectSteps id={project} onList={onList} onOverview={onOverview} />;
}

/** The new issue's dialog, once the team it picks from is loaded; nothing before. */
function Composing({
	writing,
	team,
	today,
	onClose,
	onRefused,
}: {
	/** The new issue being written; null while the dialog is closed. */
	writing: Draft | null;
	team: Loaded<Team>;
	today: Date;
	onClose: () => void;
	/** Opens the dialog again with `draft`, the app having refused to make it. */
	onRefused: (draft: Draft) => void;
}) {
	if (team.state !== "ready") return null;
	return (
		<Composer
			opening={writing}
			team={team.data}
			today={today}
			onClose={onClose}
			onRefused={onRefused}
		/>
	);
}

/** The screen's shape while the team loads: a group's header and a few rows. */
function TeamSkeleton() {
	return (
		<div className="flex flex-col">
			<span className="sr-only">Loading the issues</span>
			<div className="flex h-9 items-center bg-hairline-soft px-4">
				<Skeleton className="h-3.5 w-24" />
			</div>
			<div className="flex h-9 items-center gap-3 px-4">
				<Skeleton className="h-3.5 w-1/2" />
			</div>
			<div className="flex h-9 items-center gap-3 px-4">
				<Skeleton className="h-3.5 w-1/3" />
			</div>
		</div>
	);
}
