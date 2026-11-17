import { Button, EmptyState, IconButton, More, Skeleton } from "@xsocial/ui";
import { ChevronDown, Plus } from "lucide-react";
import { z } from "zod";

import { api, ISSUE_STATUSES, type Issue, type IssueFilter, type IssueStatus } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { IssuesArt } from "@/components/issues/art";
import { type Group, grouped, toggled } from "@/components/issues/grouping";
import { STATUS_NAMES, StatusIcon } from "@/components/issues/icons";
import type { Team } from "@/components/issues/people";
import { IssueRow } from "@/components/issues/row";
import type { IssuePage } from "@/components/issues/sections";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";
import { useRemembered } from "@/hooks/remembered";

// The issues `filter` keeps as Linear's list (a page of Work, a project's issues), in runs of one
// status, each under its header, which stays at the top as its run scrolls under it; a page at a
// time, the next asked for as the end nears. Each header's + makes an issue in its status; the
// rest of it folds its run away and back, Linear's, which runs are folded remembered per list
// (`listKey`). With none, `empty` says what goes here. Linear's spacing: the list set in from the
// panel's edges, each header a rounded band with a little room under it, each row lit on hover
// with Linear's small 6px corners (`rounded-sm`).
//
//   ▾ ◌ Backlog  2                                       +
//     ▮▮▯  #42  ◌  Draft the hiring post      (j)   Oct 26
//     ---   #41  ◌  Pick a picture                   Oct 25
//   ▸ ○ Todo  1                                          +      ← folded
//   ▾ ◔ In Progress  1                                   +
//     ⚠    #40  ◔  Fix the form                (o)   Oct 24
//
// A header counts the run's issues loaded so far.
export function IssueList({
	filter,
	listKey,
	empty,
	team,
	today,
	onOpen,
	onNew,
}: {
	filter: IssueFilter;
	// Names the list, so a new one loads afresh: "mine", "project:<id>".
	listKey: string;
	empty: Empty;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	// Makes an issue: in this status, or the list's own when null.
	onNew: (status: IssueStatus | null) => void;
}) {
	const [folded, setFolded] = useRemembered(`issues-folded:${listKey}`, FoldedSchema, []);
	const [issues, more] = usePages((from) => api.issues(filter, from), listKey, {
		id: (issue) => issue.id,
		topics: ["issues", "issue-labels", "projects"],
	});
	return (
		<Shown
			issues={issues}
			empty={empty}
			team={team}
			today={today}
			folded={folded}
			onFold={(status) => setFolded(toggled(folded, status))}
			onOpen={onOpen}
			onNew={onNew}
			onMore={more}
		/>
	);
}

// The statuses whose runs a list has folded away.
const FoldedSchema = z.array(z.enum(ISSUE_STATUSES));

// The list's issues: loading, failed, empty, or in their runs.
function Shown({
	issues,
	empty,
	team,
	today,
	folded,
	onFold,
	onOpen,
	onNew,
	onMore,
}: {
	issues: Loaded<Pages<Issue>>;
	empty: Empty;
	team: Team;
	today: Date;
	folded: IssueStatus[];
	onFold: (status: IssueStatus) => void;
	onOpen: (id: string) => void;
	onNew: (status: IssueStatus | null) => void;
	onMore: (from: string) => void;
}) {
	if (issues.state === "loading") return <ListSkeleton />;
	if (issues.state === "failed") return <Unavailable what="the issues" />;
	if (issues.data.items.length === 0) return <NoIssues empty={empty} onNew={() => onNew(null)} />;
	const next = (
		<More next={issues.data.next} onMore={onMore}>
			<RowSkeleton />
		</More>
	);
	return (
		<div className="flex flex-col gap-1 px-2 pt-2 pb-6">
			{grouped(issues.data.items).map((group) => (
				<StatusGroup
					key={group.status}
					group={group}
					team={team}
					today={today}
					folded={folded.includes(group.status)}
					onFold={() => onFold(group.status)}
					onOpen={onOpen}
					onNew={onNew}
				/>
			))}
			{next}
		</div>
	);
}

// A run of one status: its header, Linear's (the caret, its circle, its name and how many,
// folding the run when pressed; "+" at its end), then its rows unless folded.
function StatusGroup({
	group,
	team,
	today,
	folded,
	onFold,
	onOpen,
	onNew,
}: {
	group: Group;
	team: Team;
	today: Date;
	folded: boolean;
	onFold: () => void;
	onOpen: (id: string) => void;
	onNew: (status: IssueStatus) => void;
}) {
	const name = STATUS_NAMES[group.status];
	return (
		<section aria-label={name} className="flex flex-col gap-1">
			<header className="sticky top-0 z-20 flex h-9 items-center gap-2 rounded-sm bg-hairline-soft ps-2 pe-2">
				<button
					type="button"
					aria-expanded={!folded}
					onClick={onFold}
					className="flex h-full min-w-0 flex-1 cursor-pointer items-center gap-2 text-start"
				>
					<ChevronDown
						aria-hidden="true"
						className={`size-3.5 shrink-0 text-mute transition-transform ${caretOf(folded)}`}
					/>
					<StatusIcon status={group.status} />
					<h2 className="text-label-sm text-ink">{name}</h2>
					<span className="text-body-sm text-mute tabular-nums">{group.issues.length}</span>
				</button>
				<IconButton
					label={`New issue in ${name}`}
					size="sm"
					icon={<Plus aria-hidden="true" className="size-4" />}
					onClick={() => onNew(group.status)}
				/>
			</header>
			<Rows issues={group.issues} folded={folded} team={team} today={today} onOpen={onOpen} />
		</section>
	);
}

// The caret's turn: down while the run shows, pointing right while it is folded.
function caretOf(folded: boolean): string {
	if (folded) return "-rotate-90";
	return "";
}

// A run's rows; nothing while it is folded.
function Rows({
	issues,
	folded,
	team,
	today,
	onOpen,
}: {
	issues: Issue[];
	folded: boolean;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
}) {
	if (folded) return null;
	return (
		<ul className="flex flex-col gap-px">
			{issues.map((issue) => (
				<IssueRow key={issue.id} issue={issue} team={team} today={today} onOpen={onOpen} />
			))}
		</ul>
	);
}

// What a list with no issue says.
export type Empty = { title: string; text: string };

// What each page of Work with no issue says.
export const EMPTY: Record<IssuePage, Empty> = {
	mine: {
		title: "No issues assigned to you",
		text: "Issues you're assigned show here while they're open. Make one, or ask the agent: \"make an issue for me to draft the hiring post, due Friday\".",
	},
	active: {
		title: "Nothing in progress",
		text: "Issues to do, in progress or in review show here. Move one from the backlog, or make one.",
	},
	backlog: {
		title: "The backlog is empty",
		text: "Work that isn't planned yet waits here. Write it down as an issue, and plan it when its time comes.",
	},
	all: {
		title: "No issues yet",
		text: "Issues are the org's pieces of work: who does what, by when. Make the first, or ask the agent to.",
	},
};

// What a list with no issue says, and its way to make one.
function NoIssues({ empty, onNew }: { empty: Empty; onNew: () => void }) {
	return (
		<EmptyState
			art={<IssuesArt />}
			title={empty.title}
			text={empty.text}
			action={
				<Button variant="ghost" icon={<Plus aria-hidden="true" />} onClick={onNew}>
					New issue
				</Button>
			}
		/>
	);
}

// A list's shape while it loads: a header and a few rows.
function ListSkeleton() {
	return (
		<div className="flex flex-col gap-1 px-2 pt-2">
			<span className="sr-only">Loading the issues</span>
			<div className="flex h-9 items-center gap-2 rounded-sm bg-hairline-soft px-3">
				<Skeleton className="h-3.5 w-24" />
			</div>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

// A row's shape: its marks, a title, and at the end who has it and when.
function RowSkeleton() {
	return (
		<div className="flex h-9 items-center gap-3 px-3">
			<Skeleton className="size-3.5" />
			<Skeleton className="h-3.5 w-8" />
			<Skeleton className="size-3.5" />
			<Skeleton className="h-3.5 w-1/2" />
			<Skeleton className="ms-auto size-4 rounded-full" />
			<Skeleton className="h-3.5 w-10" />
		</div>
	);
}
