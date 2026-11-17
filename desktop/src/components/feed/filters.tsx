import { IMPORTANCES, type LeadId, LeadIdSchema } from "@xsocial/common";
import { type FilterGroup, FilterMenu, IMPORTANCE_NAMES, Select } from "@xsocial/ui";
import { Archive, ChartNoAxesColumnIncreasing, Shapes } from "lucide-react";
import { z } from "zod";

import {
	api,
	type Importance,
	type ImportanceCounts,
	KINDS,
	type Kind,
	type Lead,
	type Status,
} from "@/api";
import type { ActivityView } from "@/components/navigation";
import { leadLabel } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

const KIND_LABELS: Record<Kind, string> = {
	post: "Posts",
	comment: "Comments",
};

// Which part of the Activity screen shows: what waits for the user's review (the default), what
// Xsocial is writing its suggestion for, or the feed: everything, or one kind.
export type View = "review" | "writing" | "all" | Kind;

// To review's shelves after its levels: what the user snoozed until tomorrow, and what they
// archived until they unarchive or delete it.
const SHELVES = ["snoozed", "archived"] as const;
export type Shelf = (typeof SHELVES)[number];

// What the Activity screen is narrowed to: its view, the leads picked (every lead when none; the
// feed only), the importance sub-tab open (every level when null; not under Writing), and the
// shelf of To review open instead, Snoozed or Archived (To review only; null for none).
export type Narrowed = {
	view: View;
	leadIds: LeadId[];
	importance: Importance | null;
	shelf: Shelf | null;
};

// What the screen keeps of how it is narrowed, apart from its page (To review, Writing, Feed:
// the sidebar's, navigation.ts): the feed's kind (All, Posts, Comments), the leads, the level,
// and To review's shelf open. Remembered across launches (hooks/remembered.ts); one kept before
// shelves (with `snoozed`) no longer fits, and opens on FIRST_KEPT.
export type Kept = Omit<Narrowed, "view"> & { feed: FeedView };

// The feed's views: every kind, or one.
type FeedView = Exclude<View, "review" | "writing">;

export const KeptSchema: z.ZodType<Kept> = z.strictObject({
	feed: z.enum(["all", ...KINDS]),
	leadIds: z.array(LeadIdSchema),
	importance: z.enum(IMPORTANCES).nullable(),
	shelf: z.enum(SHELVES).nullable(),
});

// What the screen opens on the first time: the feed's every kind, every lead and level.
export const FIRST_KEPT: Kept = { feed: "all", leadIds: [], importance: null, shelf: null };

// What the screen shows of `page`, narrowed as kept: the feed in its kind.
//
// | page    | kept feed | view     |
// | ------- | --------- | -------- |
// | review  | post      | review   |
// | feed    | post      | post     |
export function narrowedOf(page: ActivityView, kept: Kept): Narrowed {
	const { feed, ...rest } = kept;
	if (page === "feed") return { ...rest, view: feed };
	return { ...rest, view: page };
}

// What to keep of `narrowed`: its feed's kind when it shows the feed, else the one kept before.
export function keptOf(narrowed: Narrowed, before: Kept): Kept {
	const { view, ...rest } = narrowed;
	if (isFeed(view)) return { ...rest, feed: view };
	return { ...rest, feed: before.feed };
}

// Whether a view is the feed, which a lead can narrow; To review and Writing list everything.
function isFeed(view: View): view is FeedView {
	return view !== "review" && view !== "writing";
}

// The kind of activity a view of the feed shows; null for All, every kind.
export function feedKind(view: Exclude<View, "review" | "writing">): Kind | null {
	if (view === "all") return null;
	return view;
}

// The toolbar's end on the view open (tabs.tsx): for the feed, a select narrowing it to some
// leads; then the filter button (@xsocial/ui's `FilterMenu`) with the view's filters
// (`useActivityFilters`). Nothing under Writing, which has none: its suggestions are not written
// yet, so nothing in it is ranked. What is applied shows in the filter bar under the toolbar
// (`FilterBar`, feed.tsx).
//
//   ( To review ) ( Writing ) (Feed)                          [Every lead ▾] (≡)
export function Filters({
	narrowed,
	onNarrow,
	leads,
	groups,
}: {
	narrowed: Narrowed;
	onNarrow: (narrowed: Narrowed) => void;
	leads: Loaded<Lead[]>;
	groups: FilterGroup[];
}) {
	const { view, leadIds } = narrowed;
	if (view === "writing") return null;
	return (
		<>
			<LeadSelect
				view={view}
				leadIds={leadIds}
				onLeads={(next) => onNarrow({ view, leadIds: next, importance: null, shelf: null })}
				leads={leads}
			/>
			<FilterMenu groups={groups} />
		</>
	);
}

// The filters of the view open, with their counts: To review's, its importance and the shelf it
// shows (Snoozed, put off until tomorrow; Archived, put aside); the feed's, its kind and its
// importance, counted for that kind and the leads picked, and counted again whenever the app
// says something changed (hooks/command.ts); none for Writing. A level picked shows To review
// itself, a shelf every level: the two never narrow together; another kind shows every level
// again.
//
//   review → Importance, Shelf; feed → Kind, Importance; writing → none
export function useActivityFilters({
	narrowed,
	onNarrow,
	status,
}: {
	narrowed: Narrowed;
	onNarrow: (narrowed: Narrowed) => void;
	status: Loaded<Status>;
}): FilterGroup[] {
	const { view, leadIds, importance } = narrowed;
	const kind = isFeed(view) ? feedKind(view) : null;
	const [counts] = useCommand(
		() => feedCounts({ view, kind, leadIds }),
		JSON.stringify({ view, kind, leadIds }),
		// Activities a run found, ranked as their proposals are written or by hand, archived.
		{ topics: ["runs", "proposals", "activities"] },
	);
	const onImportance = (next: Importance | null) =>
		onNarrow({ ...narrowed, importance: next, shelf: null });
	if (view === "writing") return [];
	if (view === "review") {
		return [
			importanceGroup(importance, reviewCounts(status), onImportance),
			shelfGroup(narrowed.shelf, status, (shelf) =>
				onNarrow({ ...narrowed, importance: null, shelf }),
			),
		];
	}
	const onView = (next: FeedView) =>
		onNarrow({ view: next, leadIds, importance: null, shelf: null });
	return [
		kindGroup(feedViewOf(view), onView),
		importanceGroup(importance, readyCounts(counts), onImportance),
	];
}

// The value standing for "not narrowed" in the levels and shelves: every level, or To review
// itself.
const EVERY = "every";

// The feed's kinds as a filter: every kind ("all", the feed's own name for it), Posts or
// Comments.
function kindGroup(view: FeedView, onView: (view: FeedView) => void): FilterGroup {
	return {
		label: "Kind",
		icon: <Shapes />,
		all: "all",
		value: view,
		options: [
			{ value: "all", label: "Every kind", count: null },
			...KINDS.map((each) => ({ value: each, label: KIND_LABELS[each], count: null })),
		],
		onChange: (value) => onView(feedViewOf(value)),
	};
}

// The importance levels as a filter, with their counts once loaded: every level (their sum),
// then High, Medium and Low.
//
//   counts { high: 1, medium: 2, low: 0 } → Every level 3, High 1, Medium 2, Low 0
function importanceGroup(
	importance: Importance | null,
	counts: ImportanceCounts | null,
	onImportance: (importance: Importance | null) => void,
): FilterGroup {
	return {
		label: "Importance",
		icon: <ChartNoAxesColumnIncreasing />,
		all: EVERY,
		value: importance ?? EVERY,
		options: [
			{ value: EVERY, label: "Every level", count: totalOf(counts) },
			...IMPORTANCES.map((level) => ({
				value: level,
				label: IMPORTANCE_NAMES[level],
				count: counts === null ? null : counts[level],
			})),
		],
		onChange: (value) => onImportance(importanceOf(value)),
	};
}

// To review's shelves as a filter: To review itself, Snoozed or Archived, with their counts.
function shelfGroup(
	shelf: Shelf | null,
	status: Loaded<Status>,
	onShelf: (shelf: Shelf | null) => void,
): FilterGroup {
	return {
		label: "Shelf",
		icon: <Archive />,
		all: EVERY,
		value: shelf ?? EVERY,
		options: [
			{ value: EVERY, label: "To review", count: null },
			{ value: "snoozed", label: "Snoozed", count: shelfCount(status, "snoozed") },
			{ value: "archived", label: "Archived", count: shelfCount(status, "archived") },
		],
		onChange: (value) => onShelf(shelfOf(value)),
	};
}

// The sum of the counts at every level; none while they load.
//
//   { high: 1, medium: 2, low: 0 } → 3
function totalOf(counts: ImportanceCounts | null): number | null {
	if (counts === null) return null;
	return counts.high + counts.medium + counts.low;
}

// A filter's value read back: the feed's view it names, every kind for anything else; the level
// or shelf it names, null for EVERY.
//
//   "post" → post; "every" → all (kinds); "high" → high; "every" → null (levels, shelves)
function feedViewOf(value: string): FeedView {
	const parsed = z.enum(["all", ...KINDS]).safeParse(value);
	if (!parsed.success) return "all";
	return parsed.data;
}

function importanceOf(value: string): Importance | null {
	const parsed = z.enum(IMPORTANCES).safeParse(value);
	if (!parsed.success) return null;
	return parsed.data;
}

function shelfOf(value: string): Shelf | null {
	const parsed = z.enum(SHELVES).safeParse(value);
	if (!parsed.success) return null;
	return parsed.data;
}

// To review's count at each level; none while the app's status loads.
function reviewCounts(status: Loaded<Status>): ImportanceCounts | null {
	if (status.state !== "ready") return null;
	return status.data.toReview.byImportance;
}

// How many activities are on a shelf, snoozed or archived; none while the app's status loads.
//
//   toReview { snoozed: 3, archived: 12 }, "archived" → 12
function shelfCount(status: Loaded<Status>, shelf: Shelf): number | null {
	if (status.state !== "ready") return null;
	return status.data.toReview[shelf];
}

// The feed's counts at each level, for its kind and the leads picked; none off the feed (To
// review counts from the app's status, Writing nothing), so they are asked for only there.
async function feedCounts({
	view,
	kind,
	leadIds,
}: {
	view: View;
	kind: Kind | null;
	leadIds: LeadId[];
}): Promise<ImportanceCounts | null> {
	if (!isFeed(view)) return null;
	return api.countFeed(kind, leadIds);
}

// The counts once loaded; null meanwhile, off the feed, and when they failed (their toast says
// why).
function readyCounts(counts: Loaded<ImportanceCounts | null>): ImportanceCounts | null {
	if (counts.state !== "ready") return null;
	return counts.data;
}

// Every lead, or some, picked from a list with a search box: nothing chosen means every lead.
// Only for the feed's views.
function LeadSelect({
	view,
	leadIds,
	onLeads,
	leads,
}: {
	view: View;
	leadIds: LeadId[];
	onLeads: (leadIds: LeadId[]) => void;
	leads: Loaded<Lead[]>;
}) {
	if (!isFeed(view)) return null;
	if (leads.state !== "ready" || leads.data.length === 0) return null;
	const all = leads.data;
	const options = all.map((lead) => ({ value: lead.id, label: leadLabel(lead) }));
	return (
		<Select
			aria-label="Leads"
			className="w-56"
			values={leadIds}
			options={options}
			onChange={(values) => onLeads(pickedLeads(all, values))}
			placeholder="Every lead"
			clearable
		/>
	);
}

/**
 * The ids of the leads a Select's picked `values` name, in the order picked: the Select gives
 * plain strings, so each is looked up in the leads it listed, and one naming none is left out.
 *
 *   leads [Jane (l-1), Omar (l-2)], values ["l-2", "l-9"] → [l-2]
 */
function pickedLeads(leads: Lead[], values: string[]): LeadId[] {
	return values.flatMap((value) => {
		const lead = leads.find((each) => each.id === value);
		if (lead === undefined) return [];
		return [lead.id];
	});
}
