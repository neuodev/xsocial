import type { Issue, IssueChange, IssueLabel } from "@/api";

/**
 * An issue as `change` leaves it, shown at once while the app saves it (page.tsx): each part
 * given replaces what it had. What the change names only by id shows as far as the window
 * knows it: labels by the org's (`labels`); a parent, a project or an idea taken off goes at
 * once, but one put on shows with the app's answer, which spells it out.
 *
 * | issue                     | change                     | changed                      |
 * | ------------------------- | -------------------------- | ---------------------------- |
 * | status todo               | status done                | status done                  |
 * | labels [Writing]          | labelIds [hiring]          | labels [Hiring]              |
 * | project Hiring            | projectId null             | project none                 |
 * | project Hiring            | projectId "q4"             | project Hiring (until saved) |
 * | ideas [a, b]              | ideaIds [a]                | ideas [a]                    |
 */
export function changedIssue(issue: Issue, change: IssueChange, labels: IssueLabel[]): Issue {
	return {
		...issue,
		title: replaced(change.title, issue.title),
		description: replaced(change.description, issue.description),
		status: replaced(change.status, issue.status),
		priority: replaced(change.priority, issue.priority),
		assigneeId: replaced(change.assigneeId, issue.assigneeId),
		dueOn: replaced(change.dueOn, issue.dueOn),
		labels: labelsOf(change.labelIds, issue.labels, labels),
		parent: linkOf(change.parentId, issue.parent),
		project: linkOf(change.projectId, issue.project),
		ideas: ideasOf(change.ideaIds, issue.ideas),
	};
}

/**
 * The part given, else what it had; a null given is a part given (a description emptied), so
 * this is not `??`.
 *
 *   given "done", had "todo"   → "done"
 *   given null, had "Draft…"   → null
 *   given undefined, had "todo" → "todo"
 */
function replaced<T>(given: T | undefined, had: T): T {
	if (given === undefined) return had;
	return given;
}

/**
 * The labels it has once given `ids`: the org's labels by those ids; as it had with none given.
 *
 *   ids [hiring], org's [Writing, Hiring] → [Hiring]
 *   ids undefined, had [Writing]          → [Writing]
 */
function labelsOf(
	ids: string[] | undefined,
	had: IssueLabel[],
	labels: IssueLabel[],
): IssueLabel[] {
	if (ids === undefined) return had;
	return labels.filter((label) => ids.includes(label.id));
}

/**
 * A parent or project once given `id`: none once taken off (null); as it had otherwise, until
 * the app's answer names the new one.
 *
 *   id null, had Hiring  → null
 *   id "q4", had Hiring  → Hiring
 */
function linkOf<T>(id: string | null | undefined, had: T | null): T | null {
	if (id === null) return null;
	return had;
}

/**
 * The ideas it carries out once given `ids`: those it had among them, a new one coming with the
 * app's answer; as it had with none given.
 *
 *   ids [a], had [a, b]    → [a]
 *   ids [a, c], had [a, b] → [a] (c with the answer)
 */
function ideasOf<T extends { id: string }>(ids: string[] | undefined, had: T[]): T[] {
	if (ids === undefined) return had;
	return had.filter((idea) => ids.includes(idea.id));
}
