import { describe, expect, it } from "vitest";

import type { Issue, IssueLabel } from "@/api";
import { changedIssue } from "@/components/issues/changed";

/** The org's "Writing" label, the one `ISSUE` has. */
const writing: IssueLabel = { id: "writing", name: "Writing", createdAt: 0 };

/** The org's "Hiring" label, put on in place of Writing. */
const hiring: IssueLabel = { id: "hiring", name: "Hiring", createdAt: 0 };

/** The org's labels, which a change's label ids are read by. */
const LABELS = [writing, hiring];

/** An issue labelled Writing, carrying out ideas a and b, in no project. */
const ISSUE: Issue = {
	id: "i",
	number: 42,
	title: "Draft the hiring post",
	description: null,
	status: "todo",
	priority: "none",
	assigneeId: null,
	dueOn: null,
	labels: [writing],
	parent: null,
	project: null,
	ideas: [
		{ id: "a", title: "A" },
		{ id: "b", title: "B" },
	],
	subIssues: { done: 0, total: 0 },
	createdBy: "u",
	startedAt: null,
	completedAt: null,
	createdAt: 0,
	updatedAt: 0,
};

describe("changedIssue", () => {
	it("replaces each part given, keeping the rest", () => {
		const changed = changedIssue(ISSUE, { status: "done", assigneeId: "u" }, LABELS);
		expect(changed).toEqual({ ...ISSUE, status: "done", assigneeId: "u" });
	});

	it("shows the labels given by the org's", () => {
		expect(changedIssue(ISSUE, { labelIds: ["hiring"] }, LABELS).labels).toEqual([hiring]);
	});

	it("takes a project off at once, but keeps it until a new one is answered", () => {
		const inProject: Issue = {
			...ISSUE,
			project: { id: "p", name: "Hiring", status: "planned" },
		};
		expect(changedIssue(inProject, { projectId: null }, LABELS).project).toBeNull();
		expect(changedIssue(inProject, { projectId: "q4" }, LABELS).project).toEqual(inProject.project);
	});

	it("keeps the ideas still given", () => {
		expect(changedIssue(ISSUE, { ideaIds: ["a"] }, LABELS).ideas).toEqual([
			{ id: "a", title: "A" },
		]);
	});
});
