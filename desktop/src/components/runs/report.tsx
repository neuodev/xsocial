import type { RunId } from "@xsocial/common";
import { Button, More, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, type Lead, type Report, type Scrape } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { TierBars } from "@/components/runs/tiers";
import { count, dollars, leadLabel } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { usePages } from "@/hooks/pages";

// An opened run, in its side peek (runs.tsx): what it did in a sentence, how far its budget took
// it in each tier, the leads it found something new for, and, a click away, every check it made.
//
//   Checked 252 of 1,272 leads; its budget ran out before the other 1,020.
//   4 new from 3 leads · 6 found · $0.31
//   HOW FAR THE BUDGET WENT
//   Fresh     12 of 12    ██████████ 100%
//   Quiet     80 of 200   ████░░░░░░  40%
//   NEW FROM  Jane Doe +2 · Omar Ali +1
//   [Show all 252 checks]
export function RunReport({ runId, leads }: { runId: RunId; leads: Loaded<Lead[]> }) {
	const [details] = useCommand(() => api.runDetails(runId), runId, { topics: ["runs"] });
	if (details.state === "loading") return <Skeleton className="h-24" label="Loading the run" />;
	if (details.state === "failed") return <Unavailable what="this run" />;
	if (details.data === null) return <Unavailable what="this run" />;
	const { report, checks } = details.data;
	return (
		<div className="flex flex-col gap-4">
			<div>
				<p className="text-body-md text-ink">{summary(report)}</p>
				<p className="text-body-sm text-mute">{findings(report)}</p>
			</div>
			<Coverage report={report} />
			<News report={report} leads={leads} />
			<Failed report={report} />
			<AllChecks runId={runId} checks={checks} leads={leads} />
		</div>
	);
}

// The run in a sentence: how many leads it checked, of how many, and whether the budget ran out.
//
// | planned | checked | not reached | sentence                                                    |
// | ------- | ------- | ----------- | ----------------------------------------------------------- |
// | 1272    | 252     | 1020        | "Checked 252 of 1,272 leads; its budget ran out before the  |
// |         |         |             | other 1,020."                                               |
// | 40      | 40      | 0           | "Checked all 40 leads."                                     |
// | 40      | 0       | 40          | "Checked none of the 40 leads: the budget per run is less   |
// |         |         |             | than the first one can cost."                               |
// | null    | 1017    | null        | "Checked 1,017 leads."                                      |
//
// None checked happens when the budget is smaller than the most the first lead's check can cost:
// $0.10 against a lead whose posts and comments together can cost $0.11.
export function summary(report: Report): string {
	const { planned, checked, notReached } = report;
	if (planned === null || notReached === null) return `Checked ${count(checked)} leads.`;
	if (notReached === 0) return `Checked all ${count(planned)} leads.`;
	if (checked === 0)
		return `Checked none of the ${count(planned)} leads: the budget per run is less than the first one can cost.`;
	return `Checked ${count(checked)} of ${count(planned)} leads; its budget ran out before the other ${count(notReached)}.`;
}

// What the checks found and cost: "4 new from 3 leads · 6 found · $0.31", "Nothing new · 0
// found · $0.25".
export function findings(report: Report): string {
	const cost = `${count(report.found)} found · ${dollars(report.costUsd)}`;
	if (report.added === 0) return `Nothing new · ${cost}`;
	return `${count(report.added)} new from ${count(report.news.length)} ${plural(report.news.length)} · ${cost}`;
}

function plural(leads: number): string {
	if (leads === 1) return "lead";
	return "leads";
}

// How far the budget went in each tier, in the order the run checks them; nothing for the runs
// before runs recorded tiers.
function Coverage({ report }: { report: Report }) {
	if (report.tiers.length === 0) return null;
	return (
		<section className="flex flex-col gap-2">
			<h3 className="font-mono text-eyebrow text-mute uppercase">How far the budget went</h3>
			<TierBars tiers={report.tiers} />
		</section>
	);
}

// The leads the run found something new for, the most first: "Jane Doe +2".
function News({ report, leads }: { report: Report; leads: Loaded<Lead[]> }) {
	if (report.news.length === 0) return null;
	return (
		<section className="flex flex-col gap-1.5">
			<h3 className="font-mono text-eyebrow text-mute uppercase">New from</h3>
			<ul className="flex flex-wrap gap-x-4 gap-y-1 text-body-sm">
				{report.news.map((news) => (
					<NewsItem key={news.leadId} news={news} leads={leads} />
				))}
			</ul>
		</section>
	);
}

function NewsItem({ news, leads }: { news: Report["news"][number]; leads: Loaded<Lead[]> }) {
	return (
		<li className="text-ink">
			<LeadName leadId={news.leadId} leads={leads} />{" "}
			<span className="text-link tabular-nums">+{count(news.added)}</span>
		</li>
	);
}

// How many leads' checks failed; the list of checks says why. Nothing when none did.
function Failed({ report }: { report: Report }) {
	if (report.failed === 0) return null;
	return (
		<p className="text-body-sm text-error">
			{count(report.failed)} {plural(report.failed)} could not be checked: see why in the checks
			below.
		</p>
	);
}

// Every check of the run, behind a button: a run over a thousand leads makes a long list.
function AllChecks({
	runId,
	checks,
	leads,
}: {
	runId: RunId;
	checks: number;
	leads: Loaded<Lead[]>;
}) {
	const [open, setOpen] = useState(false);
	if (checks === 0) return null;
	if (!open) {
		return (
			<div>
				<Button variant="ghost" onClick={() => setOpen(true)}>
					Show all {count(checks)} checks
				</Button>
			</div>
		);
	}
	return <Checks runId={runId} leads={leads} />;
}

// The run's checks, in the order they started, a page at a time as the list scrolls
// (hooks/pages.ts).
function Checks({ runId, leads }: { runId: RunId; leads: Loaded<Lead[]> }) {
	const [checks, more] = usePages(
		async (from) => {
			const page = await api.runChecks(runId, from);
			return { items: page.scrapes, next: page.next, total: null };
		},
		runId,
		{ id: (scrape) => scrape.id, topics: ["runs"] },
	);
	if (checks.state === "loading") return <ChecksSkeleton />;
	if (checks.state === "failed") return <Unavailable what="this run's checks" />;
	return (
		<div className="flex flex-col gap-2">
			<table className="w-full text-body-sm">
				<tbody>
					{checks.data.items.map((scrape) => (
						<CheckRow key={scrape.id} scrape={scrape} leads={leads} />
					))}
				</tbody>
			</table>
			<More next={checks.data.next} onMore={more}>
				<ChecksSkeleton />
			</More>
		</div>
	);
}

// Rows in the shape of checks.
function ChecksSkeleton() {
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="h-6 w-full" label="Loading the run's checks" />
			<Skeleton className="h-6 w-full" />
			<Skeleton className="h-6 w-full" />
		</div>
	);
}

function CheckRow({ scrape, leads }: { scrape: Scrape; leads: Loaded<Lead[]> }) {
	return (
		<tr className="border-hairline-soft border-t">
			<td className="py-2 pe-3 text-ink">
				<LeadName leadId={scrape.leadId} leads={leads} />
			</td>
			<td className="py-2 pe-3 font-mono text-mute">{scrape.source}</td>
			<td className="py-2 text-end">
				<Outcome scrape={scrape} />
			</td>
		</tr>
	);
}

// The lead's name, or "Removed lead" for one taken off the list since.
function LeadName({ leadId, leads }: { leadId: string; leads: Loaded<Lead[]> }) {
	if (leads.state !== "ready") return null;
	const lead = leads.data.find((item) => item.id === leadId);
	if (lead === undefined) return <span className="text-mute">Removed lead</span>;
	return <bdi>{leadLabel(lead)}</bdi>;
}

// "3 found, 1 new", the reason it failed, or that it is still going.
function Outcome({ scrape }: { scrape: Scrape }) {
	if (scrape.status === "running") return <span className="text-link">Running</span>;
	if (scrape.status === "failed") return <span className="text-error">{scrape.error}</span>;
	return (
		<span className="text-body">
			{scrape.found} found, {scrape.added} new
		</span>
	);
}
