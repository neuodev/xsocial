import { describe, expect, it } from "vitest";

import type { Issue, IssueStatus } from "@/api";
import { columnsOf } from "@/components/issues/columns";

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
		parent: null,
		project: null,
		ideas: [],
		subIssues: { done: 0, total: 0 },
		createdBy: "jane",
		startedAt: null,
		completedAt: null,
		createdAt: number,
		updatedAt: number,
	};
}

// Each column's status and its issues' numbers.
function shown(columns: ReturnType<typeof columnsOf>) {
	return columns.map((column) => [column.status, column.issues.map((each) => each.number)]);
}

describe("columnsOf", () => {
	it("makes a column per status the list keeps, each with its issues", () => {
		const columns = columnsOf([issue(1, "todo"), issue(2, "in-review")], ["todo", "in-review"], {});

		expect(shown(columns)).toEqual([
			["todo", [1]],
			["in-review", [2]],
		]);
	});

	it("makes a column for every status, empty or not, for a list keeping any", () => {
		const columns = columnsOf([issue(1, "todo")], [], {});

		expect(columns.map((column) => column.status)).toEqual([
			"backlog",
			"todo",
			"in-progress",
			"in-review",
			"done",
			"canceled",
		]);
		expect(columns.at(0)?.issues).toEqual([]);
	});

	it("shows an issue just dragged in its new column", () => {
		const columns = columnsOf([issue(1, "todo")], ["todo", "in-review"], { i1: "in-review" });

		expect(shown(columns)).toEqual([
			["todo", []],
			["in-review", [1]],
		]);
	});
});
