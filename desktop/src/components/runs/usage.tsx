import { Chart, Chip, type Series, Skeleton } from "@xsocial/ui";
import { sumBy } from "remeda";
import { z } from "zod";

// The answer's type is renamed `Report`, apart from this screen's Usage component.
import { api, type LookupDay, type Usage as Report, type ResearchDay, type RunSpend } from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { totalSpent } from "@/cost";
import { calendarDay, count, date, dollars } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useRemembered } from "@/hooks/remembered";

/** How far back the chart looks, in days. */
const DAYS = 30;

/**
 * What the usage holds: each run's spend ("runs"), the run budget ("settings", the org's), the
 * research run on profiles ("leads", which a research is saved under) and the companies looked up
 * as each is followed ("companies").
 */
const USAGE_TOPICS: readonly Topic[] = ["runs", "settings", "leads", "companies"];

/**
 * What the pills show: the runs, which the run budget covers; or, outside it, the research the
 * agent ran on profiles, or the companies looked up on HarvestAPI as each was followed.
 */
const ShownSchema = z.enum(["runs", "research", "lookups"]);
type Shown = z.infer<typeof ShownSchema>;

/** The pills, in order. */
const SHOWN: { shown: Shown; label: string }[] = [
	{ shown: "runs", label: "Runs" },
	{ shown: "research", label: "Research" },
	{ shown: "lookups", label: "Lookups" },
];

/**
 * What was spent on Apify over the last 30 days. Runs: what each run's checks cost, against the
 * budget per run; a run at its budget stopped before every lead was checked, and the rest went
 * first in the next run. Research, which the agent runs on a profile when the user asks, and
 * company look-ups, one as each company is followed, are outside the budget: their pills chart
 * how many a day.
 */
export function Usage() {
	const [usage] = useCommand(() => api.usage(DAYS), "", { topics: USAGE_TOPICS });
	const [shown, setShown] = useRemembered("usage", ShownSchema, "runs");

	return (
		<section className="flex flex-col gap-4 py-6">
			<div className="flex items-center gap-3">
				<div className="flex-1">
					<h2 className="text-label-sm text-ink">Apify usage</h2>
					<p className="text-body-sm text-mute">What each run spent, last {DAYS} days</p>
				</div>
				<fieldset className="flex gap-1">
					<legend className="sr-only">What to show</legend>
					{SHOWN.map((item) => (
						<Chip
							key={item.shown}
							label={item.label}
							active={item.shown === shown}
							onClick={() => setShown(item.shown)}
						/>
					))}
				</fieldset>
			</div>
			<UsageBody usage={usage} shown={shown} />
		</section>
	);
}

/** The chosen view, once loaded. */
function UsageBody({ usage, shown }: { usage: Loaded<Report>; shown: Shown }) {
	if (usage.state === "loading") return <Skeleton className="h-60 w-full" label="Loading usage" />;
	if (usage.state === "failed") return <Unavailable what="the usage" />;
	if (shown === "research") return <Research days={usage.data.research} />;
	if (shown === "lookups") return <Lookups days={usage.data.lookups} />;
	return <Runs runs={usage.data.runs} budgetUsd={usage.data.budgetUsd} />;
}

/**
 * What checking leads cost over the period, then each run, by when it started, against the
 * budget per run. No runs yet: nothing to chart.
 *
 *   "$5.12 spent over 24 runs · $1.00 a run"
 */
function Runs({ runs, budgetUsd }: { runs: RunSpend[]; budgetUsd: number }) {
	if (runs.length === 0) return <NoRuns />;
	const series: Series[] = [
		{ name: "Spent", values: runs.map((run) => run.spentUsd), style: "area", tone: "link" },
		{ name: "Budget per run", values: runs.map(() => budgetUsd), style: "line", tone: "mute" },
	];
	return (
		<>
			<p className="text-body-md text-body">
				<span className="text-heading-md text-ink tabular-nums">{dollars(totalSpent(runs))}</span>{" "}
				spent over {count(runs.length)} {runsWord(runs.length)} · {dollars(budgetUsd)} a run
			</p>
			<Chart
				label="Dollars each run spent on Apify checking leads, against the budget per run"
				labels={runs.map((run) => date(run.startedAt))}
				series={series}
				format={dollars}
			/>
		</>
	);
}

/** "run" for one, "runs" for more. */
function runsWord(runs: number): string {
	if (runs === 1) return "run";
	return "runs";
}

/** No run in the period: say when one comes. */
function NoRuns() {
	return (
		<p className="py-12 text-center text-body-md text-mute">
			No runs in the last {DAYS} days. Runs come at 8am and 1pm, or start one with Run now.
		</p>
	);
}

/**
 * The research the agent ran over the period: how many, the items they returned and what they
 * cost, then how many a day.
 *
 *   "4 researches · 61 items · $0.21 charged, outside the run budget"
 */
function Research({ days }: { days: ResearchDay[] }) {
	const researches = sumBy(days, (day) => day.researches);
	if (researches === 0) return <NoResearch />;
	const series: Series[] = [
		{
			name: "Researches",
			values: days.map((day) => day.researches),
			style: "area",
			tone: "link",
		},
	];
	return (
		<>
			<p className="text-body-md text-body">
				<span className="text-heading-md text-ink tabular-nums">{count(researches)}</span>{" "}
				{plural(researches, "research", "researches")} · {count(sumBy(days, (day) => day.returned))}{" "}
				items · {dollars(sumBy(days, (day) => day.costUsd))} charged, outside the run budget
			</p>
			<Chart
				label="Profiles the agent researched a day"
				labels={days.map((day) => calendarDay(day.date))}
				series={series}
				format={count}
			/>
		</>
	);
}

/** No research in the period: say how to run one. */
function NoResearch() {
	return (
		<p className="py-12 text-center text-body-md text-mute">
			No research yet. Ask Xsocial to research a LinkedIn profile.
		</p>
	);
}

/**
 * The companies looked up on HarvestAPI over the period, as each was followed or looked up
 * again: how many and what they cost, then how many a day.
 *
 *   "12 lookups · $0.048 charged, outside the run budget"
 */
function Lookups({ days }: { days: LookupDay[] }) {
	const lookups = sumBy(days, (day) => day.lookups);
	if (lookups === 0) return <NoLookups />;
	const series: Series[] = [
		{ name: "Lookups", values: days.map((day) => day.lookups), style: "area", tone: "link" },
	];
	return (
		<>
			<p className="text-body-md text-body">
				<span className="text-heading-md text-ink tabular-nums">{count(lookups)}</span>{" "}
				{plural(lookups, "lookup", "lookups")} · {dollars(sumBy(days, (day) => day.costUsd))}{" "}
				charged, outside the run budget
			</p>
			<Chart
				label="Companies looked up on HarvestAPI a day"
				labels={days.map((day) => calendarDay(day.date))}
				series={series}
				format={count}
			/>
		</>
	);
}

/** No look-up in the period: say what brings one. */
function NoLookups() {
	return (
		<p className="py-12 text-center text-body-md text-mute">
			No lookups yet. Each company followed is looked up on LinkedIn once, about $0.004.
		</p>
	);
}

/** `one` for one, `many` for more: "1 lookup", "3 lookups". */
function plural(amount: number, one: string, many: string): string {
	if (amount === 1) return one;
	return many;
}
