import {
	ISSUE_STATUSES,
	type Issue,
	type IssueFilter,
	type IssuePriority,
	type IssueStatus,
} from "@/api";
import type { TaskPage } from "@/components/navigation";

// The statuses an open issue has: not done, not canceled.
export const OPEN_STATUSES: IssueStatus[] = ["backlog", "todo", "in-progress", "in-review"];

// A run of a list's issues of one status, under its header, Linear-style.
export type Group = { status: IssueStatus; issues: Issue[] };

// Which issues each page of Tasks lists (sections.ts):
//
// | page    | keeps                                          |
// | ------- | ---------------------------------------------- |
// | mine    | the member's, open                             |
// | active  | todo, in progress, in review: anyone's         |
// | backlog | the backlog                                    |
// | all     | every issue, the closed included               |
export function filterOf(page: TaskPage): IssueFilter {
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

// The sub-issues right under the issue `id`, whatever their status, for its peek.
export function stepsOf(id: string): IssueFilter {
	return { ...EVERY, parent: id };
}

// Where an issue made on a page starts, when nothing else says: in the backlog on Backlog and
// All issues, as Linear's triage does; ready to do on My issues and Active, where work in hand is.
export function startOf(page: TaskPage): IssueStatus {
	if (page === "mine" || page === "active") return "todo";
	return "backlog";
}

// Where a new issue is made from: a list's page, the group of one status it is added in (null for
// the page's own), and the issue it is a step of (null for a top-level one).
export type Origin = { page: TaskPage; status: IssueStatus | null; parentId: string | null };

// What a new issue starts with: the page's status, no priority, no one (the member, on My
// issues), unless the group it is added in gives a status; under the issue it is added to. A
// sub-issue starts ready to do, as a step of work already planned.
//
// | page    | status    | parent | starts                              |
// | ------- | --------- | ------ | ----------------------------------- |
// | mine    | none      | none   | todo, the member's                  |
// | backlog | none      | none   | backlog, no one's                   |
// | all     | in-review | none   | in-review, no one's                 |
// | backlog | none      | #12    | todo, no one's, under #12           |
export function seedOf(
	{ page, status, parentId }: Origin,
	me: string | null,
): {
	status: IssueStatus;
	priority: IssuePriority;
	assigneeId: string | null;
	parentId: string | null;
} {
	const assigneeId = page === "mine" ? me : null;
	return { status: statusOf(page, status, parentId), priority: "none", assigneeId, parentId };
}

// A new issue's status: the group's, else todo for a sub-issue, else the page's.
function statusOf(page: TaskPage, status: IssueStatus | null, parentId: string | null) {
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
