import { Button, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, type Lead, type Report, type Scrape, type Tier } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { count, dollars, leadLabel } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// What each tier is, under its name.
const TIER_LABELS: Record<Tier, { name: string; detail: string }> = {
	fresh: { name: "Fresh", detail: "Never checked: asked for their latest post" },
	active: { name: "Active", detail: "Posted in the last 14 days" },
	quiet: { name: "Quiet", detail: "Last posted 15 to 60 days ago" },
	dormant: { name: "Dormant", detail: "Nothing for over 60 days, or never" },
};

// An opened run: what it did in a sentence, how far the day's budget took it in each tier, the
// leads it found something new for, and, a click away, every check it made.
//
//   Checked 252 of 1,272 leads; the day's budget ran out before the other 1,020.
//   4 new from 3 leads · 6 found · $0.31
//   HOW FAR THE BUDGET WENT
//   Fresh     12 of 12    ██████████ 100%
//   Quiet     80 of 200   ████░░░░░░  40%
//   NEW FROM  Jane Doe +2 · Omar Ali +1
//   [Show all 252 checks]
export function RunReport({ runId, leads }: { runId: string; leads: Loaded<Lead[]> }) {
	const [details] = useCommand(() => api.runDetails(runId), runId);
	if (details.state === "loading") return <Skeleton className="mx-5 mb-3 h-24" />;
	if (details.state === "failed") return <Unavailable what="this run" />;
	if (details.data === null) return <Unavailable what="this run" />;
	const { report, scrapes } = details.data;
	return (
		<div className="flex flex-col gap-4 px-5 pb-4">
			<div>
				<p className="text-body-md text-ink">{summary(report)}</p>
				<p className="text-body-sm text-mute">{findings(report)}</p>
			</div>
			<Coverage report={report} />
			<News report={report} leads={leads} />
			<Failed report={report} />
			<AllChecks scrapes={scrapes} leads={leads} />
		</div>
	);
}

// The run in a sentence: how many leads it checked, of how many, and whether the budget ran out.
//
// | planned | checked | not reached | sentence                                                   |
// | ------- | ------- | ----------- | ---------------------------------------------------------- |
// | 1272    | 252     | 1020        | "Checked 252 of 1,272 leads; the day's budget ran out      |
// |         |         |             | before the other 1,020."                                   |
// | 40      | 40      | 0           | "Checked all 40 leads."                                    |
// | 40      | 0       | 40          | "Checked none of the 40 leads: the day's budget was spent." |
// | null    | 1017    | null        | "Checked 1,017 leads."                                     |
export function summary(report: Report): string {
	const { planned, checked, notReached } = report;
	if (planned === null || notReached === null) return `Checked ${count(checked)} leads.`;
	if (notReached === 0) return `Checked all ${count(planned)} leads.`;
	if (checked === 0)
		return `Checked none of the ${count(planned)} leads: the day's budget was spent.`;
	return `Checked ${count(checked)} of ${count(planned)} leads; the day's budget ran out before the other ${count(notReached)}.`;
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
			<ul className="flex flex-col gap-2">
				{report.tiers.map((tier) => (
					<TierRow key={tier.tier} tier={tier} />
				))}
			</ul>
		</section>
	);
}

//   Quiet  Last posted 15 to 60 days ago       80 of 200   40%
//   ████████░░░░░░░░░░░░
function TierRow({ tier }: { tier: Report["tiers"][number] }) {
	const label = TIER_LABELS[tier.tier];
	const percent = share(tier.checked, tier.planned);
	return (
		<li className="flex flex-col gap-1">
			<div className="flex items-baseline gap-2 text-body-sm">
				<span className="w-16 text-label-sm text-ink">{label.name}</span>
				<span className="flex-1 text-mute">{label.detail}</span>
				<span className="text-ink tabular-nums">
					{count(tier.checked)} of {count(tier.planned)}
				</span>
				<span className="w-10 text-end text-mute tabular-nums">{shown(percent)}</span>
			</div>
			<div className="h-1.5 w-full rounded-full bg-hairline-soft" aria-hidden>
				<div className="h-1.5 rounded-full bg-link" style={{ width: width(percent) }} />
			</div>
		</li>
	);
}

// What part of a tier was checked, as a whole percent; null for a tier with no leads planned.
//
// | checked, planned | share |
// | ---------------- | ----- |
// | 80, 200          | 40    |
// | 12, 12           | 100   |
// | 1, 3             | 33    |
// | 0, 0             | null  |
export function share(checked: number, planned: number): number | null {
	if (planned === 0) return null;
	return Math.round((checked / planned) * 100);
}

function shown(percent: number | null): string {
	if (percent === null) return "–";
	return `${percent}%`;
}

// The bar's length: none for a tier with no leads planned, as there was nothing to check.
function width(percent: number | null): string {
	if (percent === null) return "0%";
	return `${percent}%`;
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
function AllChecks({ scrapes, leads }: { scrapes: Scrape[]; leads: Loaded<Lead[]> }) {
	const [open, setOpen] = useState(false);
	if (scrapes.length === 0) return null;
	if (!open) {
		return (
			<div>
				<Button variant="ghost" onClick={() => setOpen(true)}>
					Show all {count(scrapes.length)} checks
				</Button>
			</div>
		);
	}
	return (
		<table className="w-full text-body-sm">
			<tbody>
				{scrapes.map((scrape) => (
					<CheckRow key={scrape.id} scrape={scrape} leads={leads} />
				))}
			</tbody>
		</table>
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
