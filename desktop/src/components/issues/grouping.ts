import type { IssueId, ProjectId, UserId } from "@xsocial/common";

import {
	ISSUE_STATUSES,
	type Issue,
	type IssueFilter,
	type IssuePriority,
	type IssueStatus,
} from "@/api";
import type { IssuePage } from "@/components/issues/sections";
import type { WorkPage } from "@/components/navigation";

// The statuses an open issue has: not done, not canceled.
export const OPEN_STATUSES: IssueStatus[] = ["backlog", "todo", "in-progress", "in-review"];

// A run of a list's issues of one status, under its header, Linear-style.
export type Group = { status: IssueStatus; issues: Issue[] };

// The runs a list has folded away, with `status`'s folded if it wasn't, unfolded if it was:
//
//   [todo], backlog → [todo, backlog]; [todo, backlog], todo → [backlog]
export function toggled(folded: IssueStatus[], status: IssueStatus): IssueStatus[] {
	if (folded.includes(status)) return folded.filter((each) => each !== status);
	return [...folded, status];
}

// Which issues each page of Work lists (sections.ts):
//
// | page    | keeps                                          |
// | ------- | ---------------------------------------------- |
// | mine    | the member's, open                             |
// | active  | todo, in progress, in review: anyone's         |
// | backlog | the backlog                                    |
// | all     | every issue, the closed included               |
export function filterOf(page: IssuePage): IssueFilter {
	const every = EVERY;
	if (page === "mine") return { ...every, statuses: OPEN_STATUSES, assignee: "me" };
	if (page === "active") return { ...every, statuses: ["todo", "in-progress", "in-review"] };
	if (page === "backlog") return { ...every, statuses: ["backlog"] };
	return every;
}

// Every issue: no filter given.
const EVERY: IssueFilter = {
	statuses: [],
	priorities: [],
	assignee: null,
	label: null,
	parent: null,
	project: null,
	search: null,
};

// The sub-issues right under the issue `id`, whatever their status, for its page.
export function stepsOf(id: string): IssueFilter {
	return { ...EVERY, parent: id };
}

// The issues of the project `id`, whatever their status, for its page.
export function projectOf(id: string): IssueFilter {
	return { ...EVERY, project: id };
}

// Where an issue made on a page starts, when nothing else says: in the backlog on Backlog and
// All issues, as Linear's triage does; ready to do on My issues, Active and a project's page,
// where work in hand is.
export function startOf(page: WorkPage): IssueStatus {
	if (page === "backlog" || page === "all") return "backlog";
	return "todo";
}

// Where a new issue is made from: a page, the group of one status it is added in (null for the
// page's own), the issue it is a step of and the project it belongs to (each null for none).
export type Origin = {
	page: WorkPage;
	status: IssueStatus | null;
	parentId: IssueId | null;
	projectId: ProjectId | null;
};

// What a new issue starts with: the page's status, no priority, no one (the member, on My
// issues), unless the group it is added in gives a status; under the issue, and in the project,
// it is added to. A sub-issue starts ready to do, as a step of work already planned.
//
// | page     | status    | parent | project | starts                              |
// | -------- | --------- | ------ | ------- | ----------------------------------- |
// | mine     | none      | none   | none    | todo, the member's                  |
// | backlog  | none      | none   | none    | backlog, no one's                   |
// | all      | in-review | none   | none    | in-review, no one's                 |
// | backlog  | none      | #12    | none    | todo, no one's, under #12           |
// | projects | none      | none   | Hiring  | todo, no one's, in Hiring           |
export function seedOf(
	{ page, status, parentId, projectId }: Origin,
	me: UserId | null,
): {
	status: IssueStatus;
	priority: IssuePriority;
	assigneeId: UserId | null;
	parentId: IssueId | null;
	projectId: ProjectId | null;
} {
	const assigneeId = page === "mine" ? me : null;
	const starts = statusOf(page, status, parentId);
	return { status: starts, priority: "none", assigneeId, parentId, projectId };
}

// A new issue's status: the group's, else todo for a sub-issue, else the page's.
function statusOf(page: WorkPage, status: IssueStatus | null, parentId: IssueId | null) {
	if (status !== null) return status;
	if (parentId !== null) return "todo";
	return startOf(page);
}

// A list's issues in runs of one status, in the lists' order (backlog first, canceled last); a
// status with none has no run, as Linear hides empty groups. The issues come in that order
// already (the app's), each run keeping theirs.
//
//   [#3 todo, #1 backlog, #2 todo] → backlog [#1], todo [#3, #2]
export function grouped(issues: Issue[]): Group[] {
	return ISSUE_STATUSES.map((status) => ({
		status,
		issues: issues.filter((issue) => issue.status === status),
	})).filter((group) => group.issues.length > 0);
}
