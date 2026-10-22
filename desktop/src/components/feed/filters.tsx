import { ImportanceTabs, Pill, Select } from "@xsocial/ui";

import {
	api,
	type Importance,
	type ImportanceCounts,
	KINDS,
	type Kind,
	type Lead,
	type Status,
} from "@/api";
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

// Whether a view is the feed, which a lead can narrow; To review and Writing list everything.
function isFeed(view: View): boolean {
	return view !== "review" && view !== "writing";
}

// The kind of activity a view of the feed shows; null for All, every kind.
export function feedKind(view: Exclude<View, "review" | "writing">): Kind | null {
	if (view === "all") return null;
	return view;
}

// Two rows: the view's pills (To review, Writing, All, Posts, Comments), To review and Writing
// with how many they hold; then the importance sub-tabs of the view open (Levels), and on their
// right, for the feed, a select narrowing it to some leads. Picking another view or other leads
// opens All again. Under Writing the second row has neither, so it is hidden, gap and all.
//
//   (To review 1,473) (Writing 103) (All) (Posts) (Comments)
//   (All 2,167) (High 64) (Medium 917) (Low 1,186)                       [Every lead ▾]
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
	const counts = countsOf(status);
	const { view, leadIds } = narrowed;
	const onView = (next: View) =>
		onNarrow({ view: next, leadIds, importance: null, snoozed: false });
	return (
		<div className="flex flex-col gap-2">
			<div className="flex flex-wrap items-center gap-2">
				<Pill
					label="To review"
					active={view === "review"}
					count={counts?.review}
					onClick={() => onView("review")}
				/>
				<Pill
					label="Writing"
					active={view === "writing"}
					count={counts?.writing}
					onClick={() => onView("writing")}
				/>
				<Pill label="All" active={view === "all"} onClick={() => onView("all")} />
				{KINDS.map((item) => (
					<Pill
						key={item}
						label={KIND_LABELS[item]}
						active={view === item}
						onClick={() => onView(item)}
					/>
				))}
			</div>
			<div className="flex flex-wrap items-center gap-2 empty:hidden">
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
		</div>
	);
}

// How many activities wait for review, and how many suggestions are being written or failed to
// be; none while the app's status loads.
//
//   { toReview: { total: 4, … }, writing: 1, failedWriting: 2 } → { review: 4, writing: 3 }
function countsOf(status: Loaded<Status>): { review: number; writing: number } | null {
	if (status.state !== "ready") return null;
	const { toReview, writing, failedWriting } = status.data;
	return { review: toReview.total, writing: writing + failedWriting };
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
		<ImportanceTabs importance={importance} counts={readyCounts(counts)} onChange={onImportance} />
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
