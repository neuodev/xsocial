import { Chart, type Series, Skeleton } from "@xsocial/ui";

import { type Coverage as Answer, api, type Tier, type TierCost, type TierShare } from "@/api";
import { Section } from "@/components/analytics/section";
import { Unavailable } from "@/components/common/unavailable";
import { share, TIER_LABELS, TierBars } from "@/components/runs/tiers";
import { count, date, dollars } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// How far back the card looks: the runs, and what checks cost, over these days.
const DAYS = 30;

// Each tier's colour on the chart: active, the leads that matter most, in the accent.
const TONES: Record<Tier, Series["tone"]> = {
	fresh: "mute",
	active: "link",
	quiet: "warning",
	dormant: "error",
};

// How far the budget per run goes (src-tauri/src/coverage.rs): the latest run in a sentence and
// its tiers as bars; what a budget per run buys, tier by tier, against the one set now; and each
// tier's share checked across the recent runs.
//
//   Budget coverage (i)
//   The latest run, Oct 21, 2026, 1:00 PM, checked all 12 fresh, all 160 active, 80 of the 200
//   quiet (40%) and none of the 900 dormant leads.
//   [the tier bars]
//   WHAT A BUDGET PER RUN BUYS
//   Fresh                        12 leads   $0.02   fresh 100%
//   Every lead                1,272 leads   $1.52   dormant 44% (401 of 900)
//   [each tier's share across the runs]
export function BudgetCoverage() {
	const [coverage] = useCommand(() => api.coverage(DAYS), "", { topics: ["runs", "settings"] });
	return (
		<Section
			title="Budget coverage"
			look="open"
			help="How far each run's budget got through your leads, tier by tier, and the budget per run that would check each tier in full."
			notes={[
				"A run checks the tiers in this order: fresh (never checked), active (posted in the last 14 days), quiet (15 to 60 days ago), dormant (longer, or never). A budget covers a tier only once it covers every tier before it.",
				"A tier's leads are counted from the latest run. What a check costs comes from what checks in that tier cost over the last 30 days, posts and comments together.",
				"Shares are rounded down, so 44.6% shows as 44%: never more covered than the budget pays for.",
				"Every run, scheduled or started by hand, gets the whole budget per run. Two runs a day cost about twice one.",
				"Runs from before tiers were recorded do not show here.",
			]}
		>
			<Body coverage={coverage} />
		</Section>
	);
}

function Body({ coverage }: { coverage: Loaded<Answer> }) {
	if (coverage.state === "loading")
		return <Skeleton className="h-60 w-full" label="Loading the budget's coverage" />;
	if (coverage.state === "failed") return <Unavailable what="the budget's coverage" />;
	const { runs, costs, budgetUsd } = coverage.data;
	const latest = runs.at(-1);
	if (latest === undefined) return <NoRuns />;
	return (
		<>
			<p className="text-body-md text-ink">{latestSentence(latest.startedAt, latest.tiers)}</p>
			<TierBars tiers={latest.tiers} />
			<Buys costs={costs} budgetUsd={budgetUsd} />
			<Trend runs={runs} />
		</>
	);
}

// No run has recorded tiers yet: say when the card fills.
function NoRuns() {
	return (
		<p className="py-8 text-center text-body-md text-mute">
			The next run shows here how far its budget went, tier by tier.
		</p>
	);
}

// The latest run in a sentence: when it started, and how much of each tier it checked, leaving
// out the tiers it had no leads in.
//
// | tiers (checked of planned)                  | sentence ends                                          |
// | ------------------------------------------- | ------------------------------------------------------ |
// | fresh 12/12, active 160/160, quiet 80/200,  | "checked all 12 fresh, all 160 active, 80 of the 200   |
// | dormant 0/900                               | quiet (40%) and none of the 900 dormant leads."        |
// | active 3/3, the rest 0/0                    | "checked all 3 active leads."                          |
// | every tier 0/0                              | "had no leads to check."                               |
export function latestSentence(startedAt: number, tiers: readonly TierShare[]): string {
	const reached = tiers.map(reachedPhrase).filter((phrase) => phrase !== null);
	const when = `The latest run, ${date(startedAt)},`;
	if (reached.length === 0) return `${when} had no leads to check.`;
	return `${when} checked ${listed(reached)} leads.`;
}

// How much of one tier a run checked, as the sentence says it; null for a tier with no leads.
//
// | checked of planned | phrase                     |
// | ------------------ | -------------------------- |
// | 12 of 12, fresh    | "all 12 fresh"             |
// | 0 of 900, dormant  | "none of the 900 dormant"  |
// | 80 of 200, quiet   | "80 of the 200 quiet (40%)" |
// | 0 of 0             | null                       |
export function reachedPhrase(tier: TierShare): string | null {
	const percent = share(tier.checked, tier.planned);
	if (percent === null) return null;
	if (tier.checked === tier.planned) return `all ${count(tier.planned)} ${tier.tier}`;
	if (tier.checked === 0) return `none of the ${count(tier.planned)} ${tier.tier}`;
	return `${count(tier.checked)} of the ${count(tier.planned)} ${tier.tier} (${percent}%)`;
}

// Words joined as a sentence lists them: [] → "", [a] → "a", [a, b] → "a and b", [a, b, c] →
// "a, b and c".
export function listed(words: readonly string[]): string {
	const last = words.at(-1);
	if (last === undefined) return "";
	const rest = words.slice(0, -1);
	if (rest.length === 0) return last;
	return `${rest.join(", ")} and ${last}`;
}

// What a budget per run buys: for each tier, the leads and the budget that check it and every
// tier before it, and how much of the tier the budget set now covers.
function Buys({ costs, budgetUsd }: { costs: readonly TierCost[]; budgetUsd: number }) {
	if (costs.length === 0) return null;
	return (
		<section className="flex flex-col gap-2">
			<h3 className="font-mono text-eyebrow text-mute uppercase">
				What a budget per run buys · yours is {dollars(budgetUsd)}
			</h3>
			<ul className="flex flex-col gap-2">
				{costs.map((cost, index) => (
					<BuysRow key={cost.tier} cost={cost} costs={costs} index={index} />
				))}
			</ul>
		</section>
	);
}

//   Fresh and active      172 leads   $0.33   active 100%
//   ████████████████████
function BuysRow({
	cost,
	costs,
	index,
}: {
	cost: TierCost;
	costs: readonly TierCost[];
	index: number;
}) {
	return (
		<li className="flex flex-col gap-1">
			<div className="flex items-baseline gap-3 text-body-sm">
				<span className="flex-1 text-label-sm text-ink">{throughLabel(costs, index)}</span>
				<span className="text-mute tabular-nums">{count(leadsThrough(costs, index))} leads</span>
				<span className="w-16 text-end text-ink tabular-nums">{dollars(cost.cumulativeUsd)}</span>
				<span className="w-44 text-end text-mute tabular-nums">{coveredText(cost)}</span>
			</div>
			<div className="h-1.5 w-full rounded-full bg-hairline-soft" aria-hidden>
				<div className="h-1.5 rounded-full bg-link" style={{ width: barWidth(cost) }} />
			</div>
		</li>
	);
}

// The tiers a row's budget checks in full, the one at `index` and every one before it: "Fresh",
// "Fresh and active", "Fresh, active and quiet", and "Every lead" for all four.
export function throughLabel(costs: readonly TierCost[], index: number): string {
	if (index === costs.length - 1 && costs.length === 4) return "Every lead";
	const names = costs.slice(0, index + 1).map((cost) => TIER_LABELS[cost.tier].name.toLowerCase());
	const sentence = listed(names);
	return sentence.charAt(0).toUpperCase() + sentence.slice(1);
}

// The leads of the tier at `index` and every one before it: tiers of 12, 160 and 200 leads give
// 12, 172 and 372.
export function leadsThrough(costs: readonly TierCost[], index: number): number {
	return costs.slice(0, index + 1).reduce((sum, cost) => sum + cost.leads, 0);
}

// How much of its tier the budget covers, as the row says it.
//
// | covered of leads, dormant | text                         |
// | ------------------------- | ---------------------------- |
// | 900 of 900                | "dormant 100%"               |
// | 401 of 900                | "dormant 44% (401 of 900)"   |
// | 0 of 900                  | "dormant 0% (0 of 900)"      |
// | 0 of 0                    | "no dormant leads"           |
export function coveredText(cost: TierCost): string {
	if (cost.coveredPercent === null) return `no ${cost.tier} leads`;
	if (cost.coveredPercent === 100) return `${cost.tier} 100%`;
	return `${cost.tier} ${cost.coveredPercent}% (${count(cost.covered)} of ${count(cost.leads)})`;
}

// The bar's length: the tier's share covered, none for a tier with no leads.
function barWidth(cost: TierCost): string {
	if (cost.coveredPercent === null) return "0%";
	return `${cost.coveredPercent}%`;
}

// Each tier's share checked across the runs, one line a tier; nothing before two runs, which a
// line needs.
function Trend({ runs }: { runs: Answer["runs"] }) {
	if (runs.length < 2) return null;
	return (
		<section className="flex flex-col gap-2">
			<h3 className="font-mono text-eyebrow text-mute uppercase">Each tier checked, run by run</h3>
			<Chart
				label="Each tier's share of leads checked in each run"
				labels={runs.map((run) => date(run.startedAt))}
				series={trendSeries(runs)}
				format={(value) => `${value}%`}
			/>
		</section>
	);
}

// One line a tier: its share checked in each run. A tier with no leads in some run has no share
// there, and a line cannot skip a run, so only the tiers with leads in every run are drawn.
//
// For runs planning active 3 and 4 and checking 3 and 2, with quiet 0 in the first: active
// [100, 50]; quiet left out.
export function trendSeries(runs: Answer["runs"]): Series[] {
	const first = runs.at(0);
	if (first === undefined) return [];
	return first.tiers.flatMap(({ tier }) => {
		const shares = runs.map((run) => {
			const of = run.tiers.find((each) => each.tier === tier);
			if (of === undefined) return null;
			return share(of.checked, of.planned);
		});
		if (shares.some((value) => value === null)) return [];
		const line: Series = {
			name: TIER_LABELS[tier].name,
			values: shares.filter((value) => value !== null),
			style: "line",
			tone: TONES[tier],
		};
		return [line];
	});
}
