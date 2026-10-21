import { describe, expect, it } from "vitest";

import type { Path } from "@/api";
import { flowOf } from "@/components/profile/paths";

// 3 high activities commented on (2 responded to), 8 low ones with no engagement.
const PATHS: Path[] = [
	{ level: "high", you: "commented", they: "answered", activities: 2 },
	{ level: "high", you: "commented", they: "unanswered", activities: 1 },
	{ level: "low", you: "nothing", they: null, activities: 8 },
];

describe("flowOf", () => {
	it("draws a block for each step some went through, in each stage's order", () => {
		const { stages, nodes } = flowOf(PATHS);

		expect(stages).toEqual(["Importance", "Your engagement", "Their response"]);
		expect(nodes.map((node) => [node.name, node.stage])).toEqual([
			["High", 0],
			["Low", 0],
			["Comment", 1],
			["No engagement", 1],
			["Responded", 2],
			["No response yet", 2],
		]);
	});

	it("draws a band for each way, as wide as how many went it", () => {
		const { nodes, links } = flowOf(PATHS);
		const named = links.map((link) => [
			nodes.at(link.source)?.name,
			nodes.at(link.target)?.name,
			link.value,
		]);

		expect(named).toEqual([
			["High", "Comment", 3],
			["Low", "No engagement", 8],
			["Comment", "Responded", 2],
			["Comment", "No response yet", 1],
		]);
	});

	it("leaves the responses' stage out until the user commented", () => {
		const { stages, nodes } = flowOf([
			{ level: "medium", you: "reacted", they: null, activities: 4 },
		]);

		expect(stages).toEqual(["Importance", "Your engagement"]);
		expect(nodes.map((node) => node.name)).toEqual(["Medium", "Like or repost"]);
	});

	it("draws nothing without paths", () => {
		expect(flowOf([])).toEqual({ stages: [], nodes: [], links: [] });
	});
});
