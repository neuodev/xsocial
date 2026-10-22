import { IMPORTANCE_NAMES, type Importance } from "@/labels";
import { Pill } from "@/pill";

// How many activities of a list are at each importance, the unranked ones (being written) with
// medium. Mirrors `ImportanceCounts` in src-tauri/src/models/activities.rs.
export type ImportanceCounts = Record<Importance, number>;

// To review's Snoozed sub-tab: how many activities the user snoozed until later (null while
// counting), whether it is the one open, and what opening it does.
export type SnoozedTab = { count: number | null; open: boolean; onOpen: () => void };

// The tabs in their order: All (null), then each level from the most to the least.
const TABS: readonly (Importance | null)[] = [null, "high", "medium", "low"];

// Sub-tabs narrowing a list of activities to one importance, each with how many it holds, All
// counting every level together; the same tabs without counts while counting (`counts` null).
// The desktop window's Activity screen and the extension's To review alike. To review's has a
// last one, Snoozed (`snoozed`), for what the user put off until tomorrow, in none of the others;
// while it is open, no level is.
//
//   counts { high: 21, medium: 530, low: 967 }, snoozed 3
//     → (All 1,518) (High 21) (Medium 530) (Low 967) (Snoozed 3)
export function ImportanceTabs({
	importance,
	counts,
	onChange,
	snoozed,
}: {
	importance: Importance | null;
	counts: ImportanceCounts | null;
	onChange: (importance: Importance | null) => void;
	snoozed?: SnoozedTab;
}) {
	const levelOpen = snoozed === undefined || !snoozed.open;
	return (
		<fieldset className="flex flex-wrap gap-2">
			<legend className="sr-only">Importance</legend>
			{TABS.map((tab) => (
				<Pill
					key={labelOf(tab)}
					label={labelOf(tab)}
					count={countOf(counts, tab)}
					active={levelOpen && tab === importance}
					onClick={() => onChange(tab)}
				/>
			))}
			<Snoozed snoozed={snoozed} />
		</fieldset>
	);
}

// The Snoozed tab, for a list that has one; nothing for others.
function Snoozed({ snoozed }: { snoozed: SnoozedTab | undefined }) {
	if (snoozed === undefined) return null;
	return (
		<Pill
			label="Snoozed"
			count={snoozedCount(snoozed.count)}
			active={snoozed.open}
			onClick={snoozed.onOpen}
		/>
	);
}

// The Snoozed tab's count as Pill takes it: none while counting.
function snoozedCount(count: number | null): number | undefined {
	if (count === null) return undefined;
	return count;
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
