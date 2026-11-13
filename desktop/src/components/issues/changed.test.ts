import {
	IdeaIdSchema,
	IssueIdSchema,
	IssueLabelIdSchema,
	ProjectIdSchema,
	UserIdSchema,
} from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Issue, IssueLabel } from "@/api";
import { changedIssue } from "@/components/issues/changed";

/** A label's id from a fixture's text: "writing" → the IssueLabelId "writing". */
const labelId = (text: string) => IssueLabelIdSchema.parse(text);

/** An idea's id from a fixture's text: "a" → the IdeaId "a". */
const ideaId = (text: string) => IdeaIdSchema.parse(text);

/** The member u, who made `ISSUE` and is assigned it in a change. */
const U = UserIdSchema.parse("u");

/** The org's "Writing" label, the one `ISSUE` has. */
const writing: IssueLabel = { id: labelId("writing"), name: "Writing", createdAt: 0 };

/** The org's "Hiring" label, put on in place of Writing. */
const hiring: IssueLabel = { id: labelId("hiring"), name: "Hiring", createdAt: 0 };

/** The org's labels, which a change's label ids are read by. */
const LABELS = [writing, hiring];

/** An issue labelled Writing, carrying out ideas a and b, in no project. */
const ISSUE: Issue = {
	id: IssueIdSchema.parse("i"),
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
		{ id: ideaId("a"), title: "A" },
		{ id: ideaId("b"), title: "B" },
	],
	subIssues: { done: 0, total: 0 },
	createdBy: U,
	startedAt: null,
	completedAt: null,
	createdAt: 0,
	updatedAt: 0,
};

describe("changedIssue", () => {
	it("replaces each part given, keeping the rest", () => {
		const changed = changedIssue(ISSUE, { status: "done", assigneeId: U }, LABELS);
		expect(changed).toEqual({ ...ISSUE, status: "done", assigneeId: "u" });
	});

	it("shows the labels given by the org's", () => {
		expect(changedIssue(ISSUE, { labelIds: [labelId("hiring")] }, LABELS).labels).toEqual([hiring]);
	});

	it("takes a project off at once, but keeps it until a new one is answered", () => {
		const inProject: Issue = {
			...ISSUE,
			project: { id: ProjectIdSchema.parse("p"), name: "Hiring", status: "planned" },
		};
		const q4 = ProjectIdSchema.parse("q4");
		expect(changedIssue(inProject, { projectId: null }, LABELS).project).toBeNull();
		expect(changedIssue(inProject, { projectId: q4 }, LABELS).project).toEqual(inProject.project);
	});

	it("keeps the ideas still given", () => {
		expect(changedIssue(ISSUE, { ideaIds: [ideaId("a")] }, LABELS).ideas).toEqual([
			{ id: "a", title: "A" },
		]);
	});
});
