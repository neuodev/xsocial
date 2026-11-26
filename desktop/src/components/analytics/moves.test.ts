import { describe, expect, it } from "vitest";

import type { StageMoveCount } from "@/api";
import { buildStageFlow, NO_STAGE_NAME, writeStageFlowHelp } from "@/components/analytics/moves";

/** Three added since, two warming, one warmed, and four warm all along. */
const STAGE_MOVES: StageMoveCount[] = [
	{ fromStage: null, toStage: "new", leads: 3 },
	{ fromStage: "new", toStage: "warming", leads: 2 },
	{ fromStage: "warming", toStage: "warm", leads: 1 },
	{ fromStage: "warm", toStage: "warm", leads: 4 },
];

describe("the stage flow", () => {
	it("draws the moves from each stage then to each stage now, in the cycle's order", () => {
		const stageFlow = buildStageFlow(STAGE_MOVES);

		expect(stageFlow.nodes.map((node) => `${node.stage}:${node.name}`)).toEqual([
			`0:${NO_STAGE_NAME}`,
			"0:New",
			"0:Warming",
			"1:New",
			"1:Warming",
			"1:Warm",
		]);
		expect(stageFlow.links).toEqual([
			{ source: 0, target: 3, value: 3 },
			{ source: 1, target: 4, value: 2 },
			{ source: 2, target: 5, value: 1 },
		]);
	});

	it("counts the leads that stayed without drawing them", () => {
		const stageFlow = buildStageFlow(STAGE_MOVES);

		expect(stageFlow.movedLeads).toBe(6);
		expect(stageFlow.stayedLeads).toBe(4);
		expect(stageFlow.nodes.some((node) => node.stage === 0 && node.name === "Warm")).toBe(false);
	});

	it("has nothing to draw when no lead moved", () => {
		const stageFlow = buildStageFlow([{ fromStage: "new", toStage: "new", leads: 9 }]);

		expect(stageFlow.nodes).toEqual([]);
		expect(stageFlow.links).toEqual([]);
	});
});

describe("the stage flow's sentence", () => {
	it("says how many moved and stayed over the days", () => {
		expect(writeStageFlowHelp(buildStageFlow(STAGE_MOVES), 30)).toBe(
			"6 of your 10 leads changed stage in the last 30 days; 4 stayed.",
		);
	});

	it("says when none moved, and when none has a stage", () => {
		const stayed = buildStageFlow([{ fromStage: "new", toStage: "new", leads: 4 }]);

		expect(writeStageFlowHelp(stayed, 30)).toBe(
			"None of your 4 leads changed stage in the last 30 days.",
		);
		expect(writeStageFlowHelp(buildStageFlow([]), 30)).toBe("None of your leads has a stage yet.");
	});
});
