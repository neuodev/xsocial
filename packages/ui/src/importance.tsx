import { Chip } from "@/chip";
import { IMPORTANCE_NAMES, type Importance } from "@/labels";
import { Pill } from "@/pill";

// How many activities of a list are at each importance, the unranked ones (being written) with
// medium. Mirrors `ImportanceCounts` in src-tauri/src/models/activities.rs.
export type ImportanceCounts = Record<Importance, number>;

// One of To review's shelves after the levels, Snoozed or Archived: its name, how many it holds
// (null while counting), whether it is the one open, and what opening it does.
export type ShelfTab = { label: string; count: number | null; open: boolean; onOpen: () => void };

// The tabs in their order: All (null), then each level from the most to the least.
const TABS: readonly (Importance | null)[] = [null, "high", "medium", "low"];

// Sub-tabs narrowing a list of activities to one importance, each with how many it holds, All
// counting every level together; the same tabs without counts while counting (`counts` null).
// The desktop window's Activity screen and the extension's To review alike. To review's has its
// shelves after them (`shelves`): Snoozed, what the user put off until tomorrow, and Archived,
// what they put aside, each in none of the others; while one is open, no level is.
//
//   counts { high: 21, medium: 530, low: 967 }, shelves Snoozed 3, Archived 12
//     → (All 1,518) (High 21) (Medium 530) (Low 967) (Snoozed 3) (Archived 12)
//
// `look` is `pills` in the extension's narrow panel, and `chips` over the window's list views,
// Linear-style (chip.tsx).
export function ImportanceTabs({
	importance,
	counts,
	onChange,
	shelves = [],
	look = "pills",
}: {
	importance: Importance | null;
	counts: ImportanceCounts | null;
	onChange: (importance: Importance | null) => void;
	shelves?: ShelfTab[];
	look?: "pills" | "chips";
}) {
	const levelOpen = !shelves.some((shelf) => shelf.open);
	const Tab = TAB_LOOKS[look];
	return (
		<fieldset className={FIELDS[look]}>
			<legend className="sr-only">Importance</legend>
			{TABS.map((tab) => (
				<Tab
					key={labelOf(tab)}
					label={labelOf(tab)}
					count={countOf(counts, tab)}
					active={levelOpen && tab === importance}
					onClick={() => onChange(tab)}
				/>
			))}
			{shelves.map((shelf) => (
				<Tab
					key={shelf.label}
					label={shelf.label}
					count={shelfCount(shelf.count)}
					active={shelf.open}
					onClick={shelf.onOpen}
				/>
			))}
		</fieldset>
	);
}

// What draws a tab, by look.
const TAB_LOOKS = { pills: Pill, chips: Chip };

const FIELDS = { pills: "flex flex-wrap gap-2", chips: "flex flex-wrap items-center gap-1" };

// A shelf's count as Pill takes it: none while counting.
function shelfCount(count: number | null): number | undefined {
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
