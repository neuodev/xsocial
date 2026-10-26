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
	const every = { statuses: [], priorities: [], assignee: null, label: null, search: null };
	if (page === "mine") return { ...every, statuses: OPEN_STATUSES, assignee: "me" };
	if (page === "active") return { ...every, statuses: ["todo", "in-progress", "in-review"] };
	if (page === "backlog") return { ...every, statuses: ["backlog"] };
	return every;
}

// Where an issue made on a page starts, when nothing else says: in the backlog on Backlog and
// All issues, as Linear's triage does; ready to do on My issues and Active, where work in hand is.
export function startOf(page: TaskPage): IssueStatus {
	if (page === "mine" || page === "active") return "todo";
	return "backlog";
}

// What a new issue starts with: the page's status, no priority, no one (the member, on My
// issues), unless the group it is added in gives a status.
export function seedOf(
	page: TaskPage,
	me: string | null,
	status: IssueStatus | null,
): { status: IssueStatus; priority: IssuePriority; assigneeId: string | null } {
	const assigneeId = page === "mine" ? me : null;
	return { status: status ?? startOf(page), priority: "none", assigneeId };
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
