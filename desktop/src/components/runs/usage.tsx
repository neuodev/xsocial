import { Chart, Chip, type Series, Skeleton } from "@xsocial/ui";
import { z } from "zod";

// The answer's type, renamed apart from this screen's Usage component.
import { api, type Usage as Report, type ResearchDay, type RunSpend } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { totalSpent } from "@/cost";
import { calendarDay, count, date, dollars } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useRemembered } from "@/hooks/remembered";

// How far back the chart looks.
const DAYS = 30;

// What the pills show: the runs, which the run budget covers, or the research the agent ran on
// profiles, which it does not.
const ShownSchema = z.enum(["runs", "research"]);
type Shown = z.infer<typeof ShownSchema>;

const SHOWN: { shown: Shown; label: string }[] = [
	{ shown: "runs", label: "Runs" },
	{ shown: "research", label: "Research" },
];

// What was spent on Apify over the last 30 days. Runs: what each run's checks cost, against the
// budget per run; a run at its budget stopped before every lead was checked, and the rest went
// first in the next run. Research, which the agent runs on a profile when the user asks, is
// outside the budget: its pill charts how many a day.
export function Usage() {
	const [usage] = useCommand(() => api.usage(DAYS));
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

// The chosen view, once loaded.
function UsageBody({ usage, shown }: { usage: Loaded<Report>; shown: Shown }) {
	if (usage.state === "loading") return <Skeleton className="h-60 w-full" label="Loading usage" />;
	if (usage.state === "failed") return <Unavailable what="the usage" />;
	if (shown === "research") return <Research days={usage.data.research} />;
	return <Runs runs={usage.data.runs} budgetUsd={usage.data.budgetUsd} />;
}

// What checking leads cost over the period, then each run, by when it started, against the
// budget per run. No runs yet: nothing to chart.
//
// For example: "$5.12 spent over 24 runs · $1.00 a run".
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

// "run" for one, "runs" for more.
function runsWord(runs: number): string {
	if (runs === 1) return "run";
	return "runs";
}

// No run in the period: say when one comes.
function NoRuns() {
	return (
		<p className="py-12 text-center text-body-md text-mute">
			No runs in the last {DAYS} days. Runs come at 8am and 1pm, or start one with Run now.
		</p>
	);
}

// The research the agent ran over the period: how many, the items they returned and what they
// cost, then how many a day. For example: "4 researches · 61 items · $0.21 charged".
function Research({ days }: { days: ResearchDay[] }) {
	const researches = days.reduce((sum, day) => sum + day.researches, 0);
	const returned = days.reduce((sum, day) => sum + day.returned, 0);
	const costUsd = days.reduce((sum, day) => sum + day.costUsd, 0);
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
				{plural(researches)} · {count(returned)} items · {dollars(costUsd)} charged, outside the
				daily budget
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

// "research" for one, "researches" for more.
function plural(researches: number): string {
	if (researches === 1) return "research";
	return "researches";
}

// No research in the period: say how to run one.
function NoResearch() {
	return (
		<p className="py-12 text-center text-body-md text-mute">
			No research yet. Ask Xsocial to research a LinkedIn profile.
		</p>
	);
}
