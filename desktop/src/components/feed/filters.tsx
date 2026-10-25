import { IMPORTANCES } from "@xsocial/common";
import { Chip, ImportanceTabs, Select } from "@xsocial/ui";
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
import type { ActivityPage } from "@/components/navigation";
import { leadLabel } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

const KIND_LABELS: Record<Kind, string> = {
	post: "Posts",
	comment: "Comments",
};

// Which part of the Activity screen shows: what waits for the user's review (the default), what
// Xsocial is writing its suggestion for, or the feed: everything, or one kind.
export type View = "review" | "writing" | "all" | Kind;

// What the Activity screen is narrowed to: its view, the leads picked (every lead when none; the
// feed only), the importance sub-tab open (every level when null; not under Writing), and whether
// To review's Snoozed sub-tab is open instead (To review only).
export type Narrowed = {
	view: View;
	leadIds: string[];
	importance: Importance | null;
	snoozed: boolean;
};

// What the screen keeps of how it is narrowed, apart from its page (To review, Writing, Feed:
// the sidebar's, navigation.ts): the feed's kind (All, Posts, Comments), the leads, the level,
// and whether To review's Snoozed is open. Remembered across launches (hooks/remembered.ts).
export type Kept = Omit<Narrowed, "view"> & { feed: FeedView };

// The feed's views: every kind, or one.
type FeedView = Exclude<View, "review" | "writing">;

export const KeptSchema: z.ZodType<Kept> = z.strictObject({
	feed: z.enum(["all", ...KINDS]),
	leadIds: z.array(z.string()),
	importance: z.enum(IMPORTANCES).nullable(),
	snoozed: z.boolean(),
});

// What the screen opens on the first time: the feed's every kind, every lead and level.
export const FIRST_KEPT: Kept = { feed: "all", leadIds: [], importance: null, snoozed: false };

// What the screen shows of `page`, narrowed as kept: the feed in its kind.
//
// | page    | kept feed | view     |
// | ------- | --------- | -------- |
// | review  | post      | review   |
// | feed    | post      | post     |
export function narrowedOf(page: ActivityPage, kept: Kept): Narrowed {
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

// The page's filters (To review, Writing and Feed are the sidebar's pages), as one row of
// Linear's chips: for the feed, its kinds (All, Posts, Comments) and a hairline; the importance
// sub-tabs of the page open (Levels); and at the right, for the feed, a select narrowing it to
// some leads. Picking another kind or other leads opens All again. Writing has none, so the
// filters are hidden, row and all.
//
//   All  Posts  Comments │ All 2,167  High 64  Medium 917  Low 1,186         [Every lead ▾]
export function Filters({
	narrowed,
	onNarrow,
	leads,
	status,
}: {
	narrowed: Narrowed;
	onNarrow: (narrowed: Narrowed) => void;
	leads: Loaded<Lead[]>;
	status: Loaded<Status>;
}) {
	const { view, leadIds } = narrowed;
	const onView = (next: View) =>
		onNarrow({ view: next, leadIds, importance: null, snoozed: false });
	return (
		<div className="flex flex-wrap items-center gap-1 empty:hidden">
			<Kinds view={view} onView={onView} />
			<Levels
				narrowed={narrowed}
				onImportance={(importance) => onNarrow({ ...narrowed, importance, snoozed: false })}
				onSnoozed={() => onNarrow({ ...narrowed, importance: null, snoozed: true })}
				status={status}
			/>
			<LeadSelect
				view={view}
				leadIds={leadIds}
				onLeads={(next) => onNarrow({ view, leadIds: next, importance: null, snoozed: false })}
				leads={leads}
			/>
		</div>
	);
}

// The feed's kinds, one chosen, then a hairline before the levels: All  Posts  Comments │;
// nothing on To review or Writing.
function Kinds({ view, onView }: { view: View; onView: (view: View) => void }) {
	if (!isFeed(view)) return null;
	return (
		<>
			<Chip label="All" active={view === "all"} onClick={() => onView("all")} />
			{KINDS.map((item) => (
				<Chip
					key={item}
					label={KIND_LABELS[item]}
					active={view === item}
					onClick={() => onView(item)}
				/>
			))}
			<span aria-hidden="true" className="mx-1.5 h-4 w-px bg-hairline" />
		</>
	);
}

// The importance sub-tabs of the view open, with their counts: To review's from the app's
// status, with Snoozed after them, what the user put off until tomorrow; the feed's counted for
// its kind and leads. None under Writing, whose suggestions are not written yet, so nothing in
// it is ranked.
function Levels({
	narrowed,
	onImportance,
	onSnoozed,
	status,
}: {
	narrowed: Narrowed;
	onImportance: (importance: Importance | null) => void;
	onSnoozed: () => void;
	status: Loaded<Status>;
}) {
	const { view, leadIds, importance, snoozed } = narrowed;
	if (view === "writing") return null;
	if (view === "review") {
		return (
			<ImportanceTabs
				importance={importance}
				counts={reviewCounts(status)}
				onChange={onImportance}
				snoozed={{ count: snoozedCount(status), open: snoozed, onOpen: onSnoozed }}
				look="chips"
			/>
		);
	}
	return (
		<FeedLevels
			kind={feedKind(view)}
			leadIds={leadIds}
			importance={importance}
			onImportance={onImportance}
		/>
	);
}

// To review's count at each level; none while the app's status loads.
function reviewCounts(status: Loaded<Status>): ImportanceCounts | null {
	if (status.state !== "ready") return null;
	return status.data.toReview.byImportance;
}

// How many activities are snoozed until later; none while the app's status loads.
function snoozedCount(status: Loaded<Status>): number | null {
	if (status.state !== "ready") return null;
	return status.data.toReview.snoozed;
}

// The feed's sub-tabs, counted for its kind and leads, and counted again whenever the app says
// something changed (hooks/command.ts).
function FeedLevels({
	kind,
	leadIds,
	importance,
	onImportance,
}: {
	kind: Kind | null;
	leadIds: string[];
	importance: Importance | null;
	onImportance: (importance: Importance | null) => void;
}) {
	const [counts] = useCommand(
		() => api.countFeed(kind, leadIds),
		JSON.stringify({ kind, leadIds }),
	);
	return (
		<ImportanceTabs
			importance={importance}
			counts={readyCounts(counts)}
			onChange={onImportance}
			look="chips"
		/>
	);
}

// The counts once loaded; null meanwhile, and when they failed (their toast says why).
function readyCounts(counts: Loaded<ImportanceCounts>): ImportanceCounts | null {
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
	leadIds: string[];
	onLeads: (leadIds: string[]) => void;
	leads: Loaded<Lead[]>;
}) {
	if (!isFeed(view)) return null;
	if (leads.state !== "ready" || leads.data.length === 0) return null;
	const options = leads.data.map((lead) => ({ value: lead.id, label: leadLabel(lead) }));
	return (
		<Select
			aria-label="Leads"
			className="ms-auto w-56"
			values={leadIds}
			options={options}
			onChange={onLeads}
			placeholder="Every lead"
			clearable
		/>
	);
}
