import { Bars, type Column, Donut, type Slice } from "@xsocial/ui";

import type { LeadsAnalytics } from "@/api";
import { leadsCount, rate, Section, type TileData, Tiles } from "@/components/analytics/section";
import { Unengaged } from "@/components/analytics/unengaged";
import { calendarDay, count } from "@/format";

type Funnel = LeadsAnalytics["funnel"];
type Comments = LeadsAnalytics["comments"];
type Week = LeadsAnalytics["weeks"][number];

// How the list of leads is doing over the last `days` days (src-tauri/src/analytics/leads.rs):
// how much of it is active and how much answers the user's comments, side by side; the funnel
// from the list to the leads that responded; the active leads the user hasn't engaged with, the
// funnel's biggest drop, by name; and how the list grows week by week. Each section says in a
// sentence what it shows, with the numbers, and lists how it is counted.
export function Leads({ leads, days }: { leads: LeadsAnalytics; days: number }) {
	return (
		<>
			<div className="grid gap-4 lg:grid-cols-2">
				<Active funnel={leads.funnel} days={days} />
				<Responded comments={leads.comments} days={days} />
			</div>
			<Steps funnel={leads.funnel} days={days} />
			<Unengaged leads={leads.unengaged} funnel={leads.funnel} days={days} />
			<Growth weeks={leads.weeks} listed={leads.funnel.listed} />
		</>
	);
}

// How much of the list is active: the leads on it that posted or commented, against the quiet
// ones.
function Active({ funnel, days }: { funnel: Funnel; days: number }) {
	const slices: Slice[] = [
		{
			name: "Active",
			value: funnel.active,
			tone: "link",
			detail: `Posted or commented at least once in the last ${days} days`,
		},
		{
			name: "Quiet",
			value: funnel.listed - funnel.active,
			tone: "mute",
			detail: `Nothing of theirs collected in the last ${days} days`,
		},
	];
	return (
		<Section
			title="Active leads"
			help={`Of the ${leadsCount(funnel.listed)} on your list today, ${count(funnel.active)} posted or commented on LinkedIn in the last ${days} days.`}
			notes={[
				`Active means Xsocial collected at least one post or comment of theirs from the last ${days} days. Quiet means it collected none.`,
				"Each run, at 8am and 1pm, checks your leads one by one, each looking back to its last check however long ago, so nothing a lead posts between two checks is missed.",
				"A run stops when its budget per run (Settings) is spent; the leads it did not reach go first in the next run. Until then, a lead not checked lately can show as quiet when it wasn't: Runs shows how much of each tier the budget reaches.",
				"Comments count only while Collect comments is on in Settings. While it's off, only posts make a lead active.",
				"Likes they give to other people's posts aren't collected, so they don't make a lead active.",
				"Only the leads on your list today are counted. Leads you removed are left out.",
			]}
		>
			<Donut
				label={`Active leads: ${count(funnel.active)} of ${count(funnel.listed)}`}
				slices={slices}
				center={center(funnel.active, funnel.listed, "active")}
				format={leadsCount}
			/>
		</Section>
	);
}

// How much of what the user commented on got an answer: of the leads whose posts or comments the
// user commented on, the ones that liked or replied to the comment.
function Responded({ comments, days }: { comments: Comments; days: number }) {
	const slices: Slice[] = [
		{
			name: "Responded",
			value: comments.responded,
			tone: "link",
			detail: "Liked or replied to at least one of your comments",
		},
		{
			name: "No response",
			value: comments.commented - comments.responded,
			tone: "mute",
			detail: "No like or reply from them that Xsocial has seen",
		},
	];
	return (
		<Section
			title="Leads who responded"
			help={respondedHelp(comments, days)}
			notes={[
				`Counts the leads you commented on in the last ${days} days, out of the leads on your list today, not your whole list: a lead you never commented on had nothing to respond to.`,
				"Only your comments count, not your likes or reposts: LinkedIn only notifies you of likes and replies to your comments, so those are the only responses Xsocial can see.",
				"Xsocial sees a like or reply when you open LinkedIn's notifications in Chrome with the Xsocial extension. A response you never opened there isn't counted.",
				"Only the lead's own like or reply counts. One from anyone else on your comment doesn't.",
			]}
		>
			<Donut
				label={`Leads who responded: ${count(comments.responded)} of ${count(comments.commented)}`}
				slices={slices}
				center={center(comments.responded, comments.commented, "responded")}
				format={leadsCount}
			/>
		</Section>
	);
}

// The sentence under "Leads who responded", with the numbers.
//
// | commented, responded | sentence                                                         |
// | -------------------- | ---------------------------------------------------------------- |
// | 48, 13               | "You commented on 48 leads in the last 30 days. 13 of them liked |
// |                      | or replied to your comment."                                     |
// | 1, 0                 | "You commented on 1 lead in the last 30 days. 0 of them liked…"  |
// | 0, 0                 | "You haven't commented on any lead in the last 30 days, so no    |
// |                      | lead has had a comment to respond to yet."                       |
export function respondedHelp(comments: Comments, days: number): string {
	if (comments.commented === 0)
		return `You haven't commented on any lead in the last ${days} days, so no lead has had a comment to respond to yet.`;
	return `You commented on ${leadsCount(comments.commented)} in the last ${days} days. ${count(comments.responded)} of them liked or replied to your comment.`;
}

// The funnel: the list, narrowed one step at a time to the leads that responded.
function Steps({ funnel, days }: { funnel: Funnel; days: number }) {
	return (
		<Section
			title="From your list to a response"
			help="Follows your leads one step at a time. Each step keeps only the leads of the step above it, so the drop between two steps shows where leads fall away."
			notes={[
				`Every step counts only the last ${days} days, and only the leads on your list today.`,
				"Engaged means you liked, reposted or commented on one of their posts or comments. A like you took back doesn't count.",
				"Responded means the lead liked or replied to one of your comments. Likes and reposts can't be answered that way, so only leads you commented on can reach this step.",
				`A lead you commented on, but whose post is older than ${days} days, isn't active in this window, so the funnel drops it at the second step. That's why the last step can be lower than in Leads who responded.`,
			]}
		>
			<ol className="flex flex-col gap-4">
				{steps(funnel, days).map((step) => (
					<Step key={step.label} step={step} />
				))}
			</ol>
		</Section>
	);
}

// One step of the funnel, as its row shows it: `share` is its part of the step above, `width`
// its bar's length as a part of the whole list, from 0 to 100.
export type StepData = {
	label: string;
	detail: string;
	value: number;
	share: string | null;
	width: number;
};

// The funnel's four steps, each with its share of the step above (none for the first) and its
// bar's length against the whole list.
//
// For a list of 1,332, 167 active, 115 engaged and 13 responded:
// | step        | value | share                    | width |
// | ----------- | ----- | ------------------------ | ----- |
// | On your list| 1,332 | null                     | 100   |
// | Active      | 167   | "13% of the step above"  | 12.5  |
// | You engaged | 115   | "69% of the step above"  | 8.6   |
// | Responded   | 13    | "11% of the step above"  | 1.0   |
// An empty list gives every step a width of 0 and no shares.
export function steps(funnel: Funnel, days: number): StepData[] {
	const rows = [
		{ label: "On your list", detail: "Every lead on your list today.", value: funnel.listed },
		{
			label: "Active",
			detail: `Of those, the ones that posted or commented in the last ${days} days.`,
			value: funnel.active,
		},
		{
			label: "You engaged",
			detail: `Of those, the ones you liked, reposted or commented on in the last ${days} days.`,
			value: funnel.engaged,
		},
		{
			label: "Responded",
			detail: "Of those, the ones that liked or replied to your comment.",
			value: funnel.responded,
		},
	];
	return rows.map((row, index) => ({
		...row,
		share: ofAbove(row.value, above(rows, index)),
		width: widthOf(row.value, funnel.listed),
	}));
}

// The step above the one at `index`; none for the first. Not `rows.at(index - 1)` alone: at 0
// that is `rows.at(-1)`, the last step.
function above<T>(rows: readonly T[], index: number): T | undefined {
	if (index === 0) return undefined;
	return rows.at(index - 1);
}

// A step's share of the step above: "13% of the step above"; null for the first step, which has
// none above, and for a step above with no leads.
function ofAbove(value: number, above: { value: number } | undefined): string | null {
	if (above === undefined) return null;
	const share = rate(value, above.value);
	if (share === null) return null;
	return `${share} of the step above`;
}

// A bar's length as a percent of the whole list, unrounded: 167 of 1,332 → 12.537…; 0 for an
// empty list.
function widthOf(value: number, listed: number): number {
	if (listed === 0) return 0;
	return (value / listed) * 100;
}

//   Active                                   167   13% of the step above
//   ██████░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░
//   Of those, the ones that posted or commented in the last 30 days.
function Step({ step }: { step: StepData }) {
	return (
		<li className="flex flex-col gap-1.5">
			<div className="flex items-baseline gap-3">
				<span className="text-label-sm text-ink">{step.label}</span>
				<span className="ms-auto text-label-sm text-ink tabular-nums">{count(step.value)}</span>
				<StepShare share={step.share} />
			</div>
			<div className="h-2 w-full rounded-full bg-hairline-soft" aria-hidden>
				<div className="h-2 rounded-full bg-link" style={{ width: `${step.width}%` }} />
			</div>
			<p className="text-body-sm text-mute">{step.detail}</p>
		</li>
	);
}

// Under a fixed width, so the counts line up whether a step has a share or not.
function StepShare({ share }: { share: string | null }) {
	if (share === null) return <span className="w-40" />;
	return <span className="w-40 text-end text-body-sm text-mute tabular-nums">{share}</span>;
}

// How the list grows: leads added each week, those removed under the line, with this week's
// numbers and the average week as tiles.
function Growth({ weeks, listed }: { weeks: readonly Week[]; listed: number }) {
	const thisWeek = weeks.at(-1);
	const typical = average(weeks);
	const tiles: TileData[] = [
		{ label: "On your list", value: listed, share: "today" },
		{ label: "Added this week", value: thisWeek?.added ?? null, share: "since Sunday" },
		{ label: "Removed this week", value: thisWeek?.removed ?? null, share: "since Sunday" },
		{ label: "Added a week, on average", value: typical.added, share: typical.over },
	];
	const columns: Column[] = [
		{ name: "Added", values: weeks.map((week) => week.added), tone: "link" },
		{ name: "Removed", values: weeks.map((week) => week.removed), tone: "error", below: true },
	];
	return (
		<Section
			title="List growth"
			help="How many leads you added to your list each week, Sunday to Saturday. The leads you removed show below the line."
			notes={[
				"Each bar is one week, Sunday to Saturday, named by its Sunday. The last bar is this week so far, and keeps growing until Saturday.",
				"The average is over the full weeks shown. This week is left out because it isn't over yet.",
				"A lead you removed and then added back counts as added in the week you first added it, and not as removed.",
				"Shows up to the last 26 weeks, from the week you added your first lead.",
			]}
		>
			<Tiles tiles={tiles} />
			<Bars
				label="Leads added and removed each week"
				labels={weeks.map((week) => `Week of ${calendarDay(week.start)}`)}
				columns={columns}
				format={count}
			/>
		</Section>
	);
}

// Leads added a week on average, over the full weeks (every week but this one, the last, which
// isn't over), rounded to a whole lead, and over how many weeks, as its tile says it; no average
// before a full week.
//
// | weeks' added (this week last) | added | over                 |
// | ----------------------------- | ----- | -------------------- |
// | 280, 743, 326                 | 512   | "over 2 full weeks"  |
// | 280, 100                      | 280   | "over 1 full week"   |
// | 326                           | null  | "after a full week"  |
export function average(weeks: readonly Week[]): { added: number | null; over: string } {
	const full = weeks.slice(0, -1);
	if (full.length === 0) return { added: null, over: "after a full week" };
	const added = full.reduce((sum, week) => sum + week.added, 0);
	return {
		added: Math.round(added / full.length),
		over: `over ${plural(full.length, "full week", "full weeks")}`,
	};
}

// The headline in a donut's hole: the part's share of the whole and what it is; "–" with no
// whole to share.
//
// For 167 of 1,332 active: `{ value: "13%", caption: "active" }`; for 0 of 0: `{ value: "–" }`.
function center(part: number, whole: number, caption: string) {
	const share = rate(part, whole);
	if (share === null) return { value: "–", caption };
	return { value: share, caption };
}

function plural(value: number, one: string, many: string): string {
	if (value === 1) return `${count(value)} ${one}`;
	return `${count(value)} ${many}`;
}
