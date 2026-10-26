import { describe, expect, it } from "vitest";

import type { Project, ProjectStatus } from "@/api";
import { grouped, percentOf } from "@/components/issues/projects/grouping";

function project(name: string, status: ProjectStatus): Project {
	return {
		id: name,
		name,
		summary: null,
		description: null,
		status,
		priority: "none",
		leadId: null,
		startOn: null,
		targetOn: null,
		issues: { done: 0, total: 0 },
		createdBy: "jane",
		createdAt: 1,
		updatedAt: 1,
	};
}

describe("grouped", () => {
	it("runs the projects by status, in the lists' order, leaving out empty statuses", () => {
		const groups = grouped([
			project("Launch", "planned"),
			project("Hiring", "backlog"),
			project("Pricing", "planned"),
		]);

		expect(groups.map((group) => group.status)).toEqual(["backlog", "planned"]);
		expect(groups.at(1)?.projects.map((each) => each.name)).toEqual(["Launch", "Pricing"]);
	});
});

describe("percentOf", () => {
	it("rounds down, so only every issue done is 100%", () => {
		expect(percentOf({ done: 3, total: 8 })).toBe(37);
		expect(percentOf({ done: 7, total: 8 })).toBe(87);
		expect(percentOf({ done: 8, total: 8 })).toBe(100);
	});

	it("is 0 with no issues", () => {
		expect(percentOf({ done: 0, total: 0 })).toBe(0);
	});
});
