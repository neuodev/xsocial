import { Button, Skeleton, useLatest } from "@xsocial/ui";
import { Plus } from "lucide-react";
import { useEffect, useState } from "react";

import { type AccountStanding, api, type IssueStatus, type Member } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { BarActions } from "@/components/frame";
import { Composer, type Seed } from "@/components/issues/composer";
import { filterOf, type Origin, seedOf } from "@/components/issues/grouping";
import { EMPTY, IssueList } from "@/components/issues/list";
import { IssuePeek } from "@/components/issues/peek";
import type { Team } from "@/components/issues/people";
import { Projects } from "@/components/issues/projects/list";
import type { TaskPage } from "@/components/navigation";
import { type Loaded, useCommand } from "@/hooks/command";

// The Tasks screen (docs/issues.md, §5.1): the org's issues, Linear-style, a page of them at a
// time (sections.ts) as a list grouped by status (list.tsx), each opening in its side peek
// (peek.tsx); and on Projects, the org's projects (projects/list.tsx), each opening on its page
// with its issues. "+ New issue" at the bar's right, an issue page's one primary action, opens the
// new issue's dialog (composer.tsx), as C does anywhere on the screen, Linear's key, and each
// group's + does in its status. Claude works the same issues and projects (list_issues,
// add_issue, add_project…), and the lists reload as anyone changes them.
//
//   Tasks › My issues                                          (+ New issue)
//   ○ Todo  2                                                              +
//   ▮▮▯  #42  ○  Draft the hiring post                      (j)    Oct 26
//
// What each row, peek and dialog picks from (the members, the labels, who is asking) loads once
// here, the list waiting on it.
export function Tasks({ page, account }: { page: TaskPage; account: AccountStanding }) {
	const signed = signedOf(account);
	const [team] = useTeam(signed);
	const [opened, setOpened] = useState<string | null>(null);
	const [seed, setSeed] = useState<Seed | null>(null);
	const me = signed === null ? null : signed.me;
	// A new issue on this page: in a group's status (null for the page's own), under an issue (in
	// its project), or in a project.
	const make = (origin: Omit<Origin, "page">) => setSeed(seedOf({ page, ...origin }, me));
	const newIssue = (status: IssueStatus | null) =>
		make({ status, parentId: null, projectId: null });
	const newStep = (parentId: string, projectId: string | null) =>
		make({ status: null, parentId, projectId });
	const newInProject = (projectId: string, status: IssueStatus | null) =>
		make({ status, parentId: null, projectId });
	useCreateKey(() => newIssue(null));
	const today = new Date();
	return (
		<>
			<NewIssue page={page} onNew={() => newIssue(null)} />
			<Lists
				page={page}
				team={team}
				today={today}
				opened={opened}
				onOpen={setOpened}
				onClose={() => setOpened(null)}
				onNew={newIssue}
				onNewStep={newStep}
				onNewInProject={newInProject}
			/>
			<Composing seed={seed} team={team} today={today} onClose={() => setSeed(null)} />
		</>
	);
}

// "+ New issue" at the bar's right on a page of issues; Projects puts its own actions there.
function NewIssue({ page, onNew }: { page: TaskPage; onNew: () => void }) {
	if (page === "projects") return null;
	return (
		<BarActions>
			<Button variant="primary" icon={<Plus aria-hidden="true" />} onClick={onNew}>
				New issue
			</Button>
		</BarActions>
	);
}

// The page's list (its issues, or the projects) and the open issue's peek, once the team is
// loaded.
function Lists({
	page,
	team,
	today,
	opened,
	onOpen,
	onClose,
	onNew,
	onNewStep,
	onNewInProject,
}: {
	page: TaskPage;
	team: Loaded<Team>;
	today: Date;
	opened: string | null;
	onOpen: (id: string) => void;
	onClose: () => void;
	onNew: (status: IssueStatus | null) => void;
	onNewStep: (parentId: string, projectId: string | null) => void;
	onNewInProject: (projectId: string, status: IssueStatus | null) => void;
}) {
	if (team.state === "loading") return <TeamSkeleton />;
	if (team.state === "failed") return <Unavailable what="the org's members and labels" />;
	return (
		<>
			<PageList
				page={page}
				team={team.data}
				today={today}
				onOpen={onOpen}
				onNew={onNew}
				onNewInProject={onNewInProject}
			/>
			<Peek
				id={opened}
				team={team.data}
				today={today}
				onOpen={onOpen}
				onNewStep={onNewStep}
				onClose={onClose}
			/>
		</>
	);
}

// What the page lists: the projects on Projects, else the page's issues.
function PageList({
	page,
	team,
	today,
	onOpen,
	onNew,
	onNewInProject,
}: {
	page: TaskPage;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	onNew: (status: IssueStatus | null) => void;
	onNewInProject: (projectId: string, status: IssueStatus | null) => void;
}) {
	if (page === "projects") {
		return <Projects team={team} today={today} onOpenIssue={onOpen} onNewIssue={onNewInProject} />;
	}
	return (
		<IssueList
			filter={filterOf(page)}
			listKey={page}
			empty={EMPTY[page]}
			team={team}
			today={today}
			onOpen={onOpen}
			onNew={onNew}
		/>
	);
}

function Peek({
	id,
	team,
	today,
	onOpen,
	onNewStep,
	onClose,
}: {
	id: string | null;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	onNewStep: (parentId: string, projectId: string | null) => void;
	onClose: () => void;
}) {
	if (id === null) return null;
	return (
		<IssuePeek
			key={id}
			id={id}
			team={team}
			today={today}
			onOpen={onOpen}
			onNewStep={onNewStep}
			onClose={onClose}
		/>
	);
}

function Composing({
	seed,
	team,
	today,
	onClose,
}: {
	seed: Seed | null;
	team: Loaded<Team>;
	today: Date;
	onClose: () => void;
}) {
	if (team.state !== "ready") return null;
	return <Composer seed={seed} team={team.data} today={today} onClose={onClose} />;
}

// Who is signed in, and the org they work in; null while signed out or out of reach.
function signedOf(account: AccountStanding): { me: string; org: string | null } | null {
	if (account.state !== "signed-in") return null;
	return { me: account.user.id, org: account.org };
}

// The members and labels, and who is asking, reloaded as they change.
function useTeam(signed: { me: string; org: string | null } | null): [Loaded<Team>] {
	const org = signed === null ? null : signed.org;
	const me = signed === null ? null : signed.me;
	const [members] = useCommand(() => membersOf(org), keyOf(org));
	const [labels] = useCommand(api.issueLabels);
	if (members.state !== "ready") return [members];
	if (labels.state !== "ready") return [labels];
	return [{ state: "ready", data: { members: members.data, labels: labels.data, me } }];
}

// The org's members; none while there is no org to have them.
async function membersOf(org: string | null): Promise<Member[]> {
	if (org === null) return [];
	return api.orgMembers(org);
}

// The members' load's key: the org, or "none".
function keyOf(org: string | null): string {
	if (org === null) return "none";
	return org;
}

// Linear's C: a new issue, from anywhere on the screen but a field being typed in, a menu or a
// dialog, and never with a modifier (⌘C copies).
function useCreateKey(create: () => void) {
	const latest = useLatest(create);
	useEffect(() => {
		function onKey(event: KeyboardEvent) {
			if (event.key !== "c" || event.metaKey || event.ctrlKey || event.altKey) return;
			if (typing(event.target)) return;
			event.preventDefault();
			latest.current();
		}
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [latest]);
}

// Whether a key pressed on `target` is typing or a choice: a field, an editor, or anything inside
// a menu or dialog.
function typing(target: EventTarget | null): boolean {
	if (!(target instanceof HTMLElement)) return false;
	if (target.isContentEditable) return true;
	if (target.closest("input, textarea, select, [role=dialog], [role=listbox], [role=menu]")) {
		return true;
	}
	return false;
}

// The screen's shape while the team loads: a group's header and a few rows.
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
