import type { FlowLink, FlowNode } from "@xsocial/ui";

import { LEVELS, type Level, MOVES, type Move, OUTCOMES, type Outcome, type Path } from "@/api";

// How a lead's profile turns the ways their activities went (src-tauri/src/profile.rs, `paths`)
// into its flow chart (`Flow`, @xsocial/ui): a stage a step, a block per kind of step that some
// went through, a band for each way from one step to the next. Kept apart from React so it is
// tested on its own (paths.test.ts).
//
//   IMPORTANCE        YOUR ENGAGEMENT      THEIR RESPONSE
//   High ═════════════ Comment ═══════════ Responded
//   Medium ═══════╗              ╚════════ No response yet
//   Not judged ═══╩══ No engagement

// Each step's name and colour. In every stage the strongest is the accent blue, then amber, grey
// and the faint grey, so the eye reads each column the same way.
const LEVEL_LOOKS: Record<Level, Omit<FlowNode, "stage">> = {
	high: { name: "High", tone: "link" },
	medium: { name: "Medium", tone: "warning" },
	low: { name: "Low", tone: "mute" },
	unjudged: { name: "Not judged yet", tone: "faint" },
};

const MOVE_LOOKS: Record<Move, Omit<FlowNode, "stage">> = {
	commented: { name: "Comment", tone: "link" },
	reacted: { name: "Like or repost", tone: "warning" },
	nothing: { name: "No engagement", tone: "faint" },
};

const OUTCOME_LOOKS: Record<Outcome, Omit<FlowNode, "stage">> = {
	answered: { name: "Responded", tone: "link" },
	unanswered: { name: "No response yet", tone: "faint" },
};

// The stages' titles: their activities by importance, your engagement with each, their response
// to it. The third shows only once the user commented: only a comment can get a response.
const STAGES = ["Importance", "Your engagement", "Their response"];

// The chart: its stages, the blocks of the steps some activities went through, in each stage's
// order (most to least), and the bands between them. No stages, blocks or bands without paths.
//
// For 3 high activities commented on (2 responded to) and 8 low ones with no engagement:
//   stages: Importance, Your engagement, Their response
//   nodes:  High, Low | Comment, No engagement | Responded, No response yet
//   links:  High → Comment 3, Low → No engagement 8,
//           Comment → Responded 2, Comment → No response yet 1
export function flowOf(paths: readonly Path[]): {
	stages: string[];
	nodes: FlowNode[];
	links: FlowLink[];
} {
	const levels = LEVELS.filter((level) => paths.some((path) => path.level === level));
	const moves = MOVES.filter((move) => paths.some((path) => path.you === move));
	const outcomes = OUTCOMES.filter((outcome) => paths.some((path) => path.they === outcome));
	// Each block's key, in the order of `nodes`, for the bands to find them by.
	const keys = [
		...levels.map((level) => `level:${level}`),
		...moves.map((move) => `you:${move}`),
		...outcomes.map((outcome) => `they:${outcome}`),
	];
	const nodes: FlowNode[] = [
		...levels.map((level) => ({ ...LEVEL_LOOKS[level], stage: 0 })),
		...moves.map((move) => ({ ...MOVE_LOOKS[move], stage: 1 })),
		...outcomes.map((outcome) => ({ ...OUTCOME_LOOKS[outcome], stage: 2 })),
	];
	const band = (from: string, to: string, within: (path: Path) => boolean): FlowLink => ({
		source: keys.indexOf(from),
		target: keys.indexOf(to),
		value: paths.filter(within).reduce((sum, path) => sum + path.activities, 0),
	});
	const links = [
		...levels.flatMap((level) =>
			moves.map((move) =>
				band(`level:${level}`, `you:${move}`, (path) => path.level === level && path.you === move),
			),
		),
		...moves.flatMap((move) =>
			outcomes.map((outcome) =>
				band(
					`you:${move}`,
					`they:${outcome}`,
					(path) => path.you === move && path.they === outcome,
				),
			),
		),
	].filter((link) => link.value > 0);
	const stages = STAGES.slice(0, outcomes.length > 0 ? 3 : 2);
	return { stages: links.length > 0 ? stages : [], nodes, links };
}
