import { IMPORTANCE_NAMES, type Importance } from "@/labels";
import { Pill } from "@/pill";

// How many activities of a list are at each importance, the unranked ones (being written) with
// medium. Mirrors `ImportanceCounts` in src-tauri/src/models/activities.rs.
export type ImportanceCounts = Record<Importance, number>;

// The tabs in their order: All (null), then each level from the most to the least.
const TABS: readonly (Importance | null)[] = [null, "high", "medium", "low"];

// Sub-tabs narrowing a list of activities to one importance, each with how many it holds, All
// counting every level together; the same tabs without counts while counting (`counts` null).
// The desktop window's Activity screen and the extension's To review alike.
//
//   counts { high: 120, medium: 900, low: 453 } → (All 1,473) (High 120) (Medium 900) (Low 453)
export function ImportanceTabs({
	importance,
	counts,
	onChange,
}: {
	importance: Importance | null;
	counts: ImportanceCounts | null;
	onChange: (importance: Importance | null) => void;
}) {
	return (
		<fieldset className="flex flex-wrap gap-2">
			<legend className="sr-only">Importance</legend>
			{TABS.map((tab) => (
				<Pill
					key={labelOf(tab)}
					label={labelOf(tab)}
					count={countOf(counts, tab)}
					active={tab === importance}
					onClick={() => onChange(tab)}
				/>
			))}
		</fieldset>
	);
}

function labelOf(tab: Importance | null): string {
	if (tab === null) return "All";
	return IMPORTANCE_NAMES[tab];
}

// How many a tab holds: its level's count, or every level's for All; none while counting, as
// Pill takes it.
//
//   { high: 2, medium: 5, low: 1 }, All → 8; High → 2
//   null, any tab → undefined
function countOf(counts: ImportanceCounts | null, tab: Importance | null): number | undefined {
	if (counts === null) return undefined;
	if (tab === null) return counts.high + counts.medium + counts.low;
	return counts[tab];
}
