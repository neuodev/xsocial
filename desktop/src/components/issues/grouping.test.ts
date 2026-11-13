import { IssueIdSchema, ProjectIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Issue, IssueStatus } from "@/api";
import {
	filterOf,
	grouped,
	projectOf,
	seedOf,
	stepsOf,
	toggled,
} from "@/components/issues/grouping";
import type { WorkPage } from "@/components/navigation";

/** Jane, the member signed in, who made every issue here. */
const JANE = UserIdSchema.parse("jane");

function issue(number: number, status: IssueStatus): Issue {
	return {
		id: IssueIdSchema.parse(`i${number}`),
		number,
		title: `Issue ${number}`,
		description: null,
		status,
		priority: "none",
		assigneeId: null,
		dueOn: null,
		labels: [],
		parent: null,
		project: null,
		ideas: [],
		subIssues: { done: 0, total: 0 },
		createdBy: JANE,
		startedAt: null,
		completedAt: null,
		createdAt: number,
		updatedAt: number,
	};
}

describe("filterOf", () => {
	it("keeps the member's open issues on My issues", () => {
		expect(filterOf("mine")).toMatchObject({
			assignee: "me",
			statuses: ["backlog", "todo", "in-progress", "in-review"],
		});
	});

	it("keeps the work in hand on Active, the backlog on Backlog, everything on All", () => {
		expect(filterOf("active").statuses).toEqual(["todo", "in-progress", "in-review"]);
		expect(filterOf("backlog").statuses).toEqual(["backlog"]);
		expect(filterOf("all")).toEqual({
			statuses: [],
			priorities: [],
			assignee: null,
			label: null,
			parent: null,
			project: null,
			search: null,
		});
	});
});

describe("seedOf", () => {
	const on = (page: WorkPage) => ({ page, status: null, parentId: null, projectId: null });

	it("starts on the page's status, the member's own on My issues", () => {
		expect(seedOf(on("mine"), JANE)).toEqual({
			status: "todo",
			priority: "none",
			assigneeId: "jane",
			parentId: null,
			projectId: null,
		});
		expect(seedOf(on("backlog"), JANE).status).toBe("backlog");
		expect(seedOf(on("all"), JANE).assigneeId).toBeNull();
	});

	it("starts in the group it is added in", () => {
		expect(seedOf({ ...on("all"), status: "in-review" }, JANE).status).toBe("in-review");
	});

	it("starts a sub-issue ready to do, under its parent", () => {
		const parentId = IssueIdSchema.parse("p");
		expect(seedOf({ ...on("backlog"), parentId }, JANE)).toMatchObject({
			status: "todo",
			parentId: "p",
		});
	});
});

describe("seedOf, in a project", () => {
	it("starts ready to do, in the project", () => {
		const projectId = ProjectIdSchema.parse("h");
		const origin = { page: "projects" as const, status: null, parentId: null, projectId };

		expect(seedOf(origin, JANE)).toMatchObject({ status: "todo", projectId: "h" });
	});
});

describe("projectOf", () => {
	it("keeps a project's issues, whatever their status", () => {
		expect(projectOf("h")).toMatchObject({ statuses: [], project: "h", parent: null });
	});
});

describe("stepsOf", () => {
	it("keeps an issue's sub-issues, whatever their status", () => {
		expect(stepsOf("p")).toMatchObject({ statuses: [], parent: "p" });
	});
});

describe("grouped", () => {
	it("runs the issues by status, in the lists' order, leaving out empty statuses", () => {
		const groups = grouped([issue(3, "todo"), issue(1, "backlog"), issue(2, "todo")]);

		expect(groups.map((group) => group.status)).toEqual(["backlog", "todo"]);
		expect(groups.at(1)?.issues.map((each) => each.number)).toEqual([3, 2]);
	});

	it("groups nothing out of no issues", () => {
		expect(grouped([])).toEqual([]);
	});
});

describe("toggled", () => {
	it("folds a run that shows, and unfolds one folded, keeping the others", () => {
		expect(toggled(["todo"], "backlog")).toEqual(["todo", "backlog"]);
		expect(toggled(["todo", "backlog"], "todo")).toEqual(["backlog"]);
		expect(toggled([], "done")).toEqual(["done"]);
	});
});
