import { Flow } from "@xsocial/ui";

import type { StageMoveCount } from "@/api";
import { buildStageFlow, type StageFlow, writeStageFlowHelp } from "@/components/analytics/moves";
import { Section } from "@/components/analytics/section";
import { count } from "@/format";

/** The flow's two columns: the stage when the days began, and now. */
const FLOW_COLUMNS = ["Then", "Now"];

/**
 * Where the user's leads moved between stages over the analytics' days (docs/warm.md, §8): a
 * flow from the stage each lead was in when the days began to the one it is in now, with how
 * many moved and stayed in its sentence. Hovering a block or a band says how many leads it holds.
 *
 *   THEN                       NOW
 *   ┃ No stage yet  ═════════  ┃ New
 *   ┃ New           ═════════  ┃ Warming
 *   ┃ Warming       ═════════  ┃ Warm
 */
export function StageMoves({
	stageMoves,
	days,
}: {
	stageMoves: readonly StageMoveCount[];
	days: number;
}) {
	const stageFlow = buildStageFlow(stageMoves);
	return (
		<Section
			title="Where your leads moved"
			help={writeStageFlowHelp(stageFlow, days)}
			notes={[
				`Compares each lead's stage when the last ${days} days began with its stage now. A lead that went warm and back counts once, where it is now.`,
				"No stage yet is a lead you added since, or one whose stage was first decided since.",
				"Only your own leads on your list today count, archived ones too: they are abandoned.",
				"Leads in the stage they were in are counted in the sentence above, not drawn.",
			]}
		>
			<StageFlowChart stageFlow={stageFlow} />
		</Section>
	);
}

/** The flow; nothing when no lead moved, the sentence saying so. */
function StageFlowChart({ stageFlow }: { stageFlow: StageFlow }) {
	if (stageFlow.links.length === 0) return null;
	return (
		<Flow
			label="Your leads' stages when the days began and now"
			stages={FLOW_COLUMNS}
			nodes={stageFlow.nodes}
			links={stageFlow.links}
			format={writeLeadCount}
		/>
	);
}

/** Writes a number of leads in words: 1 → "1 lead", 1332 → "1,332 leads". */
function writeLeadCount(leads: number): string {
	if (leads === 1) return "1 lead";
	return `${count(leads)} leads`;
}
