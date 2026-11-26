import { STAGES, type Stage } from "@xsocial/common";
import { type FlowLink, type FlowNode, STAGE_NAMES } from "@xsocial/ui";
import { filter, sumBy } from "remeda";

import type { StageMoveCount } from "@/api";
import { count } from "@/format";

// Where the user's leads moved between stages over the analytics' days (docs/warm.md, §8), as
// a flow of two columns: the stage each lead was in when the days began, and the one it is in
// now. Two moments rather than every move, as a lead can go round (warm, cold, warm again) and
// a flow's bands never loop back.

/** The name of the first column's block for the leads with no stage when the days began. */
export const NO_STAGE_NAME = "No stage yet";

/**
 * Each stage's tone among the charts' few: amber while it warms, blue from the invitation to a
 * customer, grey once cold, the faintest for a new or abandoned lead.
 */
const TONE_BY_STAGE: Record<Stage, FlowNode["tone"]> = {
	new: "faint",
	warming: "warning",
	warm: "warning",
	invited: "link",
	connected: "link",
	messaged: "link",
	converted: "link",
	cold: "mute",
	abandoned: "faint",
};

/** The flow's blocks and bands, and how many leads moved and stayed. */
export type StageFlow = {
	nodes: FlowNode[];
	links: FlowLink[];
	/** The leads now in a stage other than the one they were in, or added since. */
	movedLeads: number;
	/** The leads in the stage they were in when the days began. */
	stayedLeads: number;
};

/**
 * Builds the flow from the counts: a block in the first column for each stage some lead moved
 * out of ("No stage yet" first), one in the second for each stage some lead moved into, in the
 * cycle's order, and a band for each move; the leads that stayed are counted, not drawn, so the
 * moves stay readable beside a list that mostly stands still.
 *
 * For `[none → new 3, new → warming 2, warming → warm 1, warm → warm 4]`:
 * blocks No stage yet, New, Warming | New, Warming, Warm; bands 0→3 (3), 1→4 (2), 2→5 (1);
 * 6 moved, 4 stayed.
 */
export function buildStageFlow(stageMoves: readonly StageMoveCount[]): StageFlow {
	const movedCounts = filter(stageMoves, (moveCount) => moveCount.fromStage !== moveCount.toStage);
	const stayedCounts = filter(stageMoves, (moveCount) => moveCount.fromStage === moveCount.toStage);
	const fromStages = listFromStages(movedCounts);
	const toStages = filter(STAGES, (stage) =>
		movedCounts.some((moveCount) => moveCount.toStage === stage),
	);
	return {
		nodes: [
			...fromStages.map((stage) => makeFromNode(stage)),
			...toStages.map((stage) => ({
				stage: 1,
				name: STAGE_NAMES[stage],
				tone: TONE_BY_STAGE[stage],
			})),
		],
		links: movedCounts.map((moveCount) => ({
			source: fromStages.indexOf(moveCount.fromStage),
			target: fromStages.length + toStages.indexOf(moveCount.toStage),
			value: moveCount.leads,
		})),
		movedLeads: sumBy(movedCounts, (moveCount) => moveCount.leads),
		stayedLeads: sumBy(stayedCounts, (moveCount) => moveCount.leads),
	};
}

/**
 * Lists the stages leads moved out of, in the cycle's order, null (no stage yet) first when some
 * lead had none.
 */
function listFromStages(movedCounts: readonly StageMoveCount[]): (Stage | null)[] {
	const hadNoStage = movedCounts.some((moveCount) => moveCount.fromStage === null);
	const leftStages = filter(STAGES, (stage) =>
		movedCounts.some((moveCount) => moveCount.fromStage === stage),
	);
	if (hadNoStage) return [null, ...leftStages];
	return leftStages;
}

/** Makes the first column's block for a stage, or for the leads with no stage then. */
function makeFromNode(stage: Stage | null): FlowNode {
	if (stage === null) return { stage: 0, name: NO_STAGE_NAME, tone: "faint" };
	return { stage: 0, name: STAGE_NAMES[stage], tone: TONE_BY_STAGE[stage] };
}

/**
 * Writes the sentence under the flow, with the numbers:
 *
 * | moved, stayed, days | sentence                                                             |
 * | ------------------- | -------------------------------------------------------------------- |
 * | 6, 4, 30            | "6 of your 10 leads changed stage in the last 30 days; 4 stayed."    |
 * | 1, 0, 30            | "1 of your 1 lead changed stage in the last 30 days; 0 stayed."      |
 * | 0, 4, 30            | "None of your 4 leads changed stage in the last 30 days."            |
 * | 0, 0, 30            | "None of your leads has a stage yet."                                |
 */
export function writeStageFlowHelp(stageFlow: StageFlow, days: number): string {
	const allLeads = stageFlow.movedLeads + stageFlow.stayedLeads;
	if (allLeads === 0) return "None of your leads has a stage yet.";
	const leadsWord = allLeads === 1 ? "lead" : "leads";
	if (stageFlow.movedLeads === 0) {
		return `None of your ${count(allLeads)} ${leadsWord} changed stage in the last ${days} days.`;
	}
	return `${count(stageFlow.movedLeads)} of your ${count(allLeads)} ${leadsWord} changed stage in the last ${days} days; ${count(stageFlow.stayedLeads)} stayed.`;
}
