import { Chart, Notice, Pill, type Series, Skeleton } from "@xsocial/ui";
import { useState } from "react";

// The answer's type, renamed apart from this screen's Usage component.
import { api, type Usage as Report, type Source, type SourceUsage } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { total } from "@/cost";
import { calendarDay, count, dollars } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// How far back the chart looks.
const DAYS = 30;

const SOURCES: { source: Source; label: string }[] = [
	{ source: "posts", label: "Posts" },
	{ source: "comments", label: "Comments" },
];

// What runs spent on Apify over the last 30 days, one source at a time: the items used each day
// against the day's budget, and what the runs would have collected without one. Demand above the
// budget means activity was missed, and the budget in Settings is worth raising.
export function Usage() {
	const [usage] = useCommand(() => api.usage(DAYS));
	const [source, setSource] = useState<Source>("posts");

	return (
		<section className="flex flex-col gap-4 rounded-md border border-hairline bg-canvas-elevated p-5">
			<div className="flex items-center gap-3">
				<div className="flex-1">
					<h2 className="text-label-sm text-ink">Apify usage</h2>
					<p className="text-body-sm text-mute">Items collected a day, last {DAYS} days</p>
				</div>
				<fieldset className="flex gap-2">
					<legend className="sr-only">Source</legend>
					{SOURCES.map((item) => (
						<Pill
							key={item.source}
							label={item.label}
							active={item.source === source}
							onClick={() => setSource(item.source)}
						/>
					))}
				</fieldset>
			</div>
			<UsageBody usage={usage} source={source} />
		</section>
	);
}

// The chosen source's numbers, chart and warning, once loaded.
function UsageBody({ usage, source }: { usage: Loaded<Report>; source: Source }) {
	if (usage.state === "loading") return <Skeleton className="h-60 w-full" label="Loading usage" />;
	if (usage.state === "failed") return <Unavailable what="the usage" />;
	const shown = usage.data[source];
	if (!shown.enabled && total(shown.days).used === 0) return <Off />;
	return (
		<>
			<Summary usage={shown} />
			<UsageChart usage={shown} />
			<Missed usage={shown} source={source} />
		</>
	);
}

// Comments are off and nothing was collected while they were on: nothing to chart.
function Off() {
	return (
		<p className="py-12 text-center text-body-md text-mute">
			Comments are off. Turn them on in Settings to collect them.
		</p>
	);
}

// The period in three numbers: items used out of the budget, and what Apify charged.
//
// For example: "1,240 of 6,000 items · $2.48 charged".
function Summary({ usage }: { usage: SourceUsage }) {
	const sums = total(usage.days);
	return (
		<p className="text-body-md text-body">
			<span className="text-heading-md text-ink tabular-nums">{count(sums.used)}</span> of{" "}
			{count(sums.budget)} items · {dollars(sums.costUsd)} charged
		</p>
	);
}

// The chart's three lines: used (the subject, filled), the budget (a flat reference) and the
// estimated demand (in the warning colour, an estimate whenever a run was cut short).
function UsageChart({ usage }: { usage: SourceUsage }) {
	const series: Series[] = [
		{ name: "Used", values: usage.days.map((day) => day.used), style: "area", tone: "link" },
		{ name: "Budget", values: usage.days.map((day) => day.budget), style: "line", tone: "mute" },
		{
			name: "Estimated demand",
			values: usage.days.map((day) => day.demand),
			style: "line",
			tone: "warning",
		},
	];
	return (
		<Chart
			label="Apify items used a day, against the budget and the estimated demand"
			labels={usage.days.map((day) => calendarDay(day.date))}
			series={series}
			format={count}
		/>
	);
}

// When runs ran out of budget: how much they missed, and where to raise it. Nothing otherwise.
function Missed({ usage, source }: { usage: SourceUsage; source: Source }) {
	const { missed } = total(usage.days);
	if (missed === 0) return null;
	return (
		<Notice tone="warning" title={`About ${count(missed)} ${source} missed`}>
			Some runs used up their budget before reaching every lead. Raise the {source} budget in
			Settings to collect them; the Settings screen shows what it can cost a month.
		</Notice>
	);
}
