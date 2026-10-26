import type { ReactNode } from "react";

import { Chip } from "@/chip";
import { IMPORTANCE_NAMES, type Importance } from "@/labels";
import { Pill } from "@/pill";

// How many activities of a list are at each importance, the unranked ones (being written) with
// medium. Mirrors `ImportanceCounts` in src-tauri/src/models/activities.rs.
export type ImportanceCounts = Record<Importance, number>;

// One of To review's shelves after the levels, Snoozed or Archived: its name, how many it holds
// (null while counting), whether it is the one open, and what opening it does; with `icon`, its
// chip shows the icon in its name's place (the chips look only, for a narrow row).
export type ShelfTab = {
	label: string;
	count: number | null;
	open: boolean;
	onOpen: () => void;
	icon?: ReactNode;
};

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
//     → [All 1,518]  High 21  Medium 530  Low 967 │ ⏰ 3  🗄 12      ← chips, shelves with icons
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
			<Divider shown={look === "chips" && shelves.length > 0} />
			{shelves.map((shelf) => (
				<Shelf key={shelf.label} shelf={shelf} look={look} />
			))}
		</fieldset>
	);
}

// The hairline between the levels and the shelves, over the window's and the panel's chips; the
// pills keep only their gap.
function Divider({ shown }: { shown: boolean }) {
	if (!shown) return null;
	return <span aria-hidden="true" className="mx-1 h-4 w-px bg-hairline" />;
}

// A shelf's tab: a chip, its icon in its name's place when it has one; or a pill.
function Shelf({ shelf, look }: { shelf: ShelfTab; look: "pills" | "chips" }) {
	if (look === "chips") {
		return (
			<Chip
				label={shelf.label}
				count={shelf.count}
				active={shelf.open}
				onClick={shelf.onOpen}
				icon={shelf.icon}
			/>
		);
	}
	return (
		<Pill
			label={shelf.label}
			count={shelfCount(shelf.count)}
			active={shelf.open}
			onClick={shelf.onOpen}
		/>
	);
}

// What draws a level's tab, by look.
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
