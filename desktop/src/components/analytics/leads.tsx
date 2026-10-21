import {
	Bars,
	type Column,
	Donut,
	Flow,
	type FlowLink,
	type FlowNode,
	type Slice,
} from "@xsocial/ui";

import { type Analytics, type LeadsAnalytics, TIERS, type Tier } from "@/api";
import { rate, Section, type TileData, Tiles } from "@/components/analytics/section";
import { TIER_LABELS } from "@/components/runs/tiers";
import { calendarDay, count } from "@/format";

type Funnel = LeadsAnalytics["funnel"];
type Comments = LeadsAnalytics["comments"];
type Week = LeadsAnalytics["weeks"][number];
type Tiers = Analytics["tiers"];

// How the list of leads is doing (src-tauri/src/analytics/leads.rs): its leads by tier, as runs
// order them now, and how much of it answers the user's comments over the last `days` days,
// side by side; the funnel from the list to the leads that responded; and how the list grows
// week by week. Each section says in a sentence what it shows, with the numbers, and lists how
// it is counted.
export function Leads({
	leads,
	tiers,
	days,
}: {
	leads: LeadsAnalytics;
	tiers: Tiers;
	days: number;
}) {
	return (
		<>
			<div className="grid gap-4 lg:grid-cols-2">
				<ByTier tiers={tiers} />
				<Responded comments={leads.comments} days={days} />
			</div>
			<Steps funnel={leads.funnel} days={days} />
			<Growth weeks={leads.weeks} listed={leads.funnel.listed} />
		</>
	);
}

// Each tier's colour: active, what the list is for, in the accent blue; fresh, not checked yet,
// to notice; quiet and dormant fading out.
const TIER_TONES: Record<Tier, Slice["tone"]> = {
	fresh: "warning",
	active: "link",
	quiet: "mute",
	dormant: "faint",
};

// The list by tier, as runs order it now and as Runs and the Leads screen's tabs name each tier:
// fresh, active, quiet and dormant, with active's share in the ring's hole.
function ByTier({ tiers }: { tiers: Tiers }) {
	const slices: Slice[] = TIERS.map((tier) => ({
		name: TIER_LABELS[tier].name,
		value: tiers[tier],
		tone: TIER_TONES[tier],
		detail: TIER_LABELS[tier].detail,
	}));
	const listed = tiersTotal(tiers);
	return (
		<Section
			title="Leads by tier"
			help={tiersHelp(tiers)}
			notes={[
				"A lead's tier comes from their latest post Xsocial collected. These are the tiers Runs and the Leads screen's tabs show, and the order a run checks your leads in: fresh first, dormant last.",
				"Fresh means never checked: its first check asks for their latest post of the last 60 days, which tells which tier it belongs to. With none, it's dormant.",
				"Only posts count. Their comments, and likes they give to other people's posts, don't move a lead between tiers.",
				"A run stops when its budget per run (Settings) is spent; the leads it did not reach go first in the next run. Until then, a lead not checked lately can show in a quieter tier than it is: Runs shows how much of each tier the budget reaches.",
				"Only the leads on your list today are counted. Leads you removed are left out.",
			]}
		>
			<Donut
				label={`Leads by tier: ${count(tiers.active)} of ${count(listed)} active`}
				slices={slices}
				center={center(tiers.active, listed, "active")}
				format={leadsCount}
			/>
		</Section>
	);
}

// How many leads in all tiers: { fresh: 2, active: 167, quiet: 30, dormant: 1395 } → 1,594.
function tiersTotal(tiers: Tiers): number {
	return TIERS.reduce((total, tier) => total + tiers[tier], 0);
}

// The sentence under "Leads by tier", with the numbers; the leads never checked only when there
// are some.
//
// | fresh, active, quiet, dormant | sentence                                                    |
// | ----------------------------- | ----------------------------------------------------------- |
// | 0, 167, 30, 1,397             | "Of the 1,594 leads on your list, 167 posted in the last 14 |
// |                               | days."                                                      |
// | 12, 167, 30, 1,385            | "Of the 1,594 leads on your list, 167 posted in the last 14 |
// |                               | days. 12 haven't been checked yet."                         |
// | 0, 0, 0, 0                    | "You have no leads on your list yet."                       |
export function tiersHelp(tiers: Tiers): string {
	const listed = tiersTotal(tiers);
	if (listed === 0) return "You have no leads on your list yet.";
	const posted = `Of the ${leadsCount(listed)} on your list, ${count(tiers.active)} posted in the last 14 days.`;
	if (tiers.fresh === 0) return posted;
	if (tiers.fresh === 1) return `${posted} 1 hasn't been checked yet.`;
	return `${posted} ${count(tiers.fresh)} haven't been checked yet.`;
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

// The funnel, as a flow: the list, split at each step into the leads that go on and those that
// stop there, from the list to the leads that responded. Hovering a block or a band says how
// many leads it holds.
function Steps({ funnel, days }: { funnel: Funnel; days: number }) {
	const { stages, nodes, links } = funnelFlow(funnel);
	return (
		<Section
			title="From your list to a response"
			help="Follows your leads one step at a time: at each step, the band that goes on is the leads that made it, the one that stops is the leads that fell away."
			notes={[
				`Every step counts only the last ${days} days, and only the leads on your list today.`,
				`Had an activity means Xsocial collected a post or comment of theirs from the last ${days} days. It isn't the active tier of Leads by tier, which counts only posts of the last 14 days.`,
				"Engaged means you had an engagement with one of their activities: a like, a repost or a comment. A like you took back doesn't count.",
				"Responded means the lead responded to one of your comments with a like or a reply. Likes and reposts can't get a response, so only leads you commented on can reach this step.",
				`A lead you commented on, whose activity is older than ${days} days, had no activity in this window, so the flow stops it at the second step. That's why the last step can be lower than in Leads who responded.`,
			]}
		>
			<Funnel stages={stages} nodes={nodes} links={links} />
		</Section>
	);
}

// The flow; a line saying so for an empty list.
function Funnel({
	stages,
	nodes,
	links,
}: {
	stages: string[];
	nodes: FlowNode[];
	links: FlowLink[];
}) {
	if (links.length === 0) {
		return <p className="py-6 text-center text-body-md text-mute">No leads on your list yet.</p>;
	}
	return (
		<Flow
			label="Your leads from your list to a response"
			stages={stages}
			nodes={nodes}
			links={links}
			format={leadsCount}
		/>
	);
}

// Each block of the funnel: its stage, its name and colour, and how many leads are in it. Those
// that go on are in the accent blue, those that stop there in the faint grey.
const STEPS = [
	{ key: "listed", stage: 0, name: "On your list", tone: "link" },
	{ key: "active", stage: 1, name: "Had an activity", tone: "link" },
	{ key: "quiet", stage: 1, name: "No activity", tone: "faint" },
	{ key: "engaged", stage: 2, name: "Engaged", tone: "link" },
	{ key: "unengaged", stage: 2, name: "Not engaged", tone: "faint" },
	{ key: "responded", stage: 3, name: "Responded", tone: "link" },
	{ key: "silent", stage: 3, name: "No response", tone: "faint" },
] as const satisfies readonly (FlowNode & { key: string })[];

type StepKey = (typeof STEPS)[number]["key"];

// The funnel as a flow: its stages, and the blocks and bands that hold leads; a block or band
// with none is left out, as there is nothing to draw.
//
// For a list of 1,332, 167 with an activity, 115 engaged and 14 responded:
//   On your list → Had an activity 167, On your list → No activity 1,165,
//   Had an activity → Engaged 115, Had an activity → Not engaged 52,
//   Engaged → Responded 14, Engaged → No response 101.
// An empty list has no bands.
export function funnelFlow(funnel: Funnel): {
	stages: string[];
	nodes: FlowNode[];
	links: FlowLink[];
} {
	const every: { from: StepKey; to: StepKey; value: number }[] = [
		{ from: "listed", to: "active", value: funnel.active },
		{ from: "listed", to: "quiet", value: funnel.listed - funnel.active },
		{ from: "active", to: "engaged", value: funnel.engaged },
		{ from: "active", to: "unengaged", value: funnel.active - funnel.engaged },
		{ from: "engaged", to: "responded", value: funnel.responded },
		{ from: "engaged", to: "silent", value: funnel.engaged - funnel.responded },
	];
	const ways = every.filter((way) => way.value > 0);
	// Only the blocks some band reaches, in STEPS' order.
	const used = STEPS.filter((step) =>
		ways.some((way) => way.from === step.key || way.to === step.key),
	);
	const at = (key: StepKey) => used.findIndex((step) => step.key === key);
	// As many stages as columns drawn: none past the last step anyone reached.
	const columns = Math.max(-1, ...used.map((step) => step.stage)) + 1;
	return {
		stages: ["Your list", "Their activity", "Your engagement", "Their response"].slice(0, columns),
		nodes: used.map(({ stage, name, tone }) => ({ stage, name, tone })),
		links: ways.map((way) => ({ source: at(way.from), target: at(way.to), value: way.value })),
	};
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

// A number of leads in words: 1 → "1 lead", 1332 → "1,332 leads".
function leadsCount(leads: number): string {
	return plural(leads, "lead", "leads");
}

function plural(value: number, one: string, many: string): string {
	if (value === 1) return `${count(value)} ${one}`;
	return `${count(value)} ${many}`;
}
