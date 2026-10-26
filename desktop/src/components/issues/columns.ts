import { ISSUE_STATUSES, type Issue, type IssueStatus } from "@/api";

// A board's column: the issues of one status, top to bottom in the lists' order.
export type Column = { status: IssueStatus; issues: Issue[] };

// A list's issues as a board's columns, Linear's: one per status the list keeps (`statuses`;
// every status when it keeps any), left to right in the lists' order, each holding its issues,
// even none (so a card can be dropped on it). An issue just dragged into another column
// (`moved`, by its id) shows there while its save comes back.
//
// | statuses         | issues (status)        | moved      | columns                         |
// | ---------------- | ---------------------- | ---------- | ------------------------------- |
// | todo, in-review  | #1 todo, #2 in-review  | none       | todo [#1], in-review [#2]       |
// | none (any)       | #1 todo                | none       | backlog [], todo [#1], … 6 in all |
// | todo, in-review  | #1 todo                | #1 → in-review | todo [], in-review [#1]     |
export function columnsOf(
	issues: Issue[],
	statuses: IssueStatus[],
	moved: Record<string, IssueStatus>,
): Column[] {
	const shown = statuses.length === 0 ? [...ISSUE_STATUSES] : statuses;
	const placed = issues.map((issue) => ({ issue, status: moved[issue.id] ?? issue.status }));
	return shown.map((status) => ({
		status,
		issues: placed.filter((each) => each.status === status).map((each) => each.issue),
	}));
}
