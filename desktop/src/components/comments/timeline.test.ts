import { describe, expect, it } from "vitest";

import type { Issue, IssueComment, IssueStatus } from "@/api";
import { type Entry, eventsOf, timeline } from "@/components/comments/timeline";

// An issue made by jane at 1, started at `startedAt`, closed at `completedAt`.
function issue({
	status,
	startedAt,
	completedAt,
}: {
	status: IssueStatus;
	startedAt: number | null;
	completedAt: number | null;
}): Issue {
	return {
		id: "i1",
		number: 1,
		title: "Write part 1",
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
		startedAt,
		completedAt,
		createdAt: 1,
		updatedAt: 1,
	};
}

function comment(id: string, at: number): IssueComment {
	return {
		id,
		issueId: "i1",
		parentId: null,
		body: id,
		createdBy: "omar",
		createdAt: at,
		updatedAt: at,
		replies: [],
	};
}

// Each entry as what it is: an event's name, a comment's id.
function shown(entries: Entry[]): string[] {
	return entries.map((entry) => {
		if (entry.kind === "event") return entry.event.what;
		return entry.comment.id;
	});
}

describe("eventsOf", () => {
	it("knows who made it, and when it started and closed", () => {
		const done = issue({ status: "done", startedAt: 5, completedAt: 9 });

		expect(eventsOf(done)).toEqual([
			{ what: "created", at: 1, by: "jane" },
			{ what: "started", at: 5, by: null },
			{ what: "completed", at: 9, by: null },
		]);
	});

	it("says canceled for one closed that way, and nothing more for one still open", () => {
		const canceled = issue({ status: "canceled", startedAt: null, completedAt: 4 });
		const todo = issue({ status: "todo", startedAt: null, completedAt: null });

		expect(eventsOf(canceled).map((event) => event.what)).toEqual(["created", "canceled"]);
		expect(eventsOf(todo).map((event) => event.what)).toEqual(["created"]);
	});
});

describe("timeline", () => {
	const events = eventsOf(issue({ status: "done", startedAt: 5, completedAt: 9 }));

	it("puts the comments between the events, by time", () => {
		const entries = timeline({
			events,
			comments: [comment("c3", 3), comment("c6", 6)],
			more: false,
		});

		expect(shown(entries)).toEqual(["created", "c3", "started", "c6", "completed"]);
	});

	it("holds the events after the last comment loaded while more are to load", () => {
		const entries = timeline({
			events,
			comments: [comment("c3", 3), comment("c6", 6)],
			more: true,
		});

		expect(shown(entries)).toEqual(["created", "c3", "started", "c6"]);
	});

	it("puts an event before a comment of the same moment", () => {
		const entries = timeline({ events, comments: [comment("c5", 5)], more: false });

		expect(shown(entries)).toEqual(["created", "started", "c5", "completed"]);
	});
});
