import { describe, expect, it } from "vitest";

import type { Issue, IssueStatus } from "@/api";
import { filterOf, grouped, seedOf } from "@/components/issues/grouping";

function issue(number: number, status: IssueStatus): Issue {
	return {
		id: `i${number}`,
		number,
		title: `Issue ${number}`,
		description: null,
		status,
		priority: "none",
		assigneeId: null,
		dueOn: null,
		labels: [],
		createdBy: "jane",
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
			search: null,
		});
	});
});

describe("seedOf", () => {
	it("starts on the page's status, the member's own on My issues", () => {
		expect(seedOf("mine", "jane", null)).toEqual({
			status: "todo",
			priority: "none",
			assigneeId: "jane",
		});
		expect(seedOf("backlog", "jane", null).status).toBe("backlog");
		expect(seedOf("all", "jane", null).assigneeId).toBeNull();
	});

	it("starts in the group it is added in", () => {
		expect(seedOf("all", "jane", "in-review").status).toBe("in-review");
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
