import { Button, EmptyState, IconButton, ModeButton, More, Skeleton } from "@xsocial/ui";
import { Plus, Rows3, SquareKanban } from "lucide-react";
import { z } from "zod";

import { api, type Issue, type IssueFilter, type IssueStatus } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { BarActions } from "@/components/frame";
import { IssuesArt } from "@/components/issues/art";
import { IssueBoard } from "@/components/issues/board";
import { type Group, grouped } from "@/components/issues/grouping";
import { STATUS_NAMES, StatusIcon } from "@/components/issues/icons";
import type { Team } from "@/components/issues/people";
import { IssueRow } from "@/components/issues/row";
import type { IssuePage } from "@/components/issues/sections";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";
import { useRemembered } from "@/hooks/remembered";

// The issues `filter` keeps as Linear's list (a page of Tasks, a project's issues), in runs of one
// status, each under its header, which stays at the top as its run scrolls under it; a page at a
// time, the next asked for as the end nears. Each header's + makes an issue in its status. With
// none, `empty` says what goes here.
//
//   ◌ Backlog  2                                         +
//   ▮▮▯  #42  ◌  Draft the hiring post        (j)   Oct 26
//   ---   #41  ◌  Pick a picture                     Oct 25
//   ○ Todo  1                                            +
//   ⚠    #40  ○  Fix the form                  (o)   Oct 24
//
// A header counts the run's issues loaded so far.
//
// Or, Linear's board (board.tsx): a column per status, cards dragged between them. Which one shows
// is switched at the bar's right (≡ ▦) and remembered per kind of list (`viewKey`: "mine",
// "project"), as Linear remembers each view's layout.
export function IssueList({
	filter,
	listKey,
	viewKey,
	empty,
	team,
	today,
	onOpen,
	onNew,
}: {
	filter: IssueFilter;
	// Names the list, so a new one loads afresh: "mine", "project:<id>".
	listKey: string;
	// Names the kind of list its view is remembered for: "mine", "project".
	viewKey: string;
	empty: Empty;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	// Makes an issue: in this status, or the list's own when null.
	onNew: (status: IssueStatus | null) => void;
}) {
	const [view, setView] = useRemembered(`issues-view:${viewKey}`, ViewSchema, "list");
	const [issues, more] = usePages(
		(from) => api.issues(filter, from),
		listKey,
		(issue) => issue.id,
	);
	return (
		<>
			<BarActions>
				<ModeButton
					label="List"
					active={view === "list"}
					icon={<Rows3 aria-hidden="true" />}
					onClick={() => setView("list")}
				/>
				<ModeButton
					label="Board"
					active={view === "board"}
					icon={<SquareKanban aria-hidden="true" />}
					onClick={() => setView("board")}
				/>
			</BarActions>
			<Shown
				view={view}
				issues={issues}
				statuses={filter.statuses}
				empty={empty}
				team={team}
				today={today}
				onOpen={onOpen}
				onNew={onNew}
				onMore={more}
			/>
		</>
	);
}

// The two views of a list.
const ViewSchema = z.enum(["list", "board"]);
type View = z.infer<typeof ViewSchema>;

// The list's issues as its view shows them: loading, failed, empty, or as a list or a board.
function Shown({
	view,
	issues,
	statuses,
	empty,
	team,
	today,
	onOpen,
	onNew,
	onMore,
}: {
	view: View;
	issues: Loaded<Pages<Issue>>;
	statuses: IssueStatus[];
	empty: Empty;
	team: Team;
	today: Date;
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
	if (view === "board") {
		return (
			<div className="flex flex-col pb-6">
				<IssueBoard
					issues={issues.data.items}
					statuses={statuses}
					team={team}
					today={today}
					onOpen={onOpen}
					onNew={onNew}
				/>
				{next}
			</div>
		);
	}
	return (
		<div className="flex flex-col pb-6">
			{grouped(issues.data.items).map((group) => (
				<StatusGroup
					key={group.status}
					group={group}
					team={team}
					today={today}
					onOpen={onOpen}
					onNew={onNew}
				/>
			))}
			{next}
		</div>
	);
}

function StatusGroup({
	group,
	team,
	today,
	onOpen,
	onNew,
}: {
	group: Group;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	onNew: (status: IssueStatus) => void;
}) {
	const name = STATUS_NAMES[group.status];
	return (
		<section aria-label={name}>
			<header className="sticky top-0 z-20 flex h-9 items-center gap-2 bg-hairline-soft ps-4 pe-2">
				<StatusIcon status={group.status} />
				<h2 className="text-label-sm text-ink">{name}</h2>
				<span className="text-body-sm text-mute tabular-nums">{group.issues.length}</span>
				<span className="ms-auto">
					<IconButton
						label={`New issue in ${name}`}
						size="sm"
						icon={<Plus aria-hidden="true" className="size-4" />}
						onClick={() => onNew(group.status)}
					/>
				</span>
			</header>
			<ul>
				{group.issues.map((issue: Issue) => (
					<IssueRow key={issue.id} issue={issue} team={team} today={today} onOpen={onOpen} />
				))}
			</ul>
		</section>
	);
}

// What a list with no issue says.
export type Empty = { title: string; text: string };

// What each page of Tasks with no issue says.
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
		<div className="flex flex-col">
			<span className="sr-only">Loading the issues</span>
			<div className="flex h-9 items-center gap-2 bg-hairline-soft px-4">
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
		<div className="flex h-9 items-center gap-3 px-4">
			<Skeleton className="size-3.5" />
			<Skeleton className="h-3.5 w-8" />
			<Skeleton className="size-3.5" />
			<Skeleton className="h-3.5 w-1/2" />
			<Skeleton className="ms-auto size-4 rounded-full" />
			<Skeleton className="h-3.5 w-10" />
		</div>
	);
}
