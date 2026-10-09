import { useState } from "react";

import { api, type Lead, type Run, type Scrape, type Status } from "@/api";
import { Notice } from "@/components/common/notice";
import { Page } from "@/components/common/page";
import { Skeleton } from "@/components/common/skeleton";
import { date, leadLabel } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

const STATUS_STYLES: Record<Run["status"], string> = {
	running: "text-link",
	succeeded: "text-link",
	partial: "text-warning-deep",
	failed: "text-error",
};

const STATUS_LABELS: Record<Run["status"], string> = {
	running: "Running",
	succeeded: "Succeeded",
	partial: "Partly failed",
	failed: "Failed",
};

// The Runs screen: the latest monitor runs; open one to see each lead's scrapes and why any
// failed.
export function Runs({ status }: { status: Loaded<Status> }) {
	const [leads] = useCommand(api.leads);

	return (
		<Page eyebrow="8am and 1pm, plus Run now" title="Runs">
			<RunList status={status} leads={leads} />
		</Page>
	);
}

function RunList({ status, leads }: { status: Loaded<Status>; leads: Loaded<Lead[]> }) {
	if (status.state === "loading")
		return <Skeleton className="h-40 w-full rounded-md" label="Loading runs" />;
	if (status.state === "failed") {
		return (
			<Notice tone="warning" title="Could not load the runs">
				{status.error}
			</Notice>
		);
	}
	if (status.data.recent.length === 0) {
		return <p className="py-8 text-center text-body-md text-mute">No runs yet.</p>;
	}
	return (
		<ul className="divide-y divide-hairline rounded-md border border-hairline bg-canvas-elevated">
			{status.data.recent.map((run) => (
				<RunRow key={run.id} run={run} leads={leads} />
			))}
		</ul>
	);
}

function RunRow({ run, leads }: { run: Run; leads: Loaded<Lead[]> }) {
	const [open, setOpen] = useState(false);
	const trigger = run.trigger === "scheduled" ? "Scheduled" : "Manual";

	return (
		<li>
			<button
				type="button"
				aria-expanded={open}
				className="flex w-full items-center gap-3 px-5 py-3 text-start transition-colors hover:bg-hairline-soft"
				onClick={() => setOpen(!open)}
			>
				<span className="text-label-sm text-ink">{date(run.startedAt)}</span>
				<span className="font-mono text-eyebrow text-mute uppercase">{trigger}</span>
				<span className={`ms-auto text-body-sm ${STATUS_STYLES[run.status]}`}>
					{STATUS_LABELS[run.status]}
				</span>
			</button>
			<Details open={open} run={run} leads={leads} />
		</li>
	);
}

function Details({ open, run, leads }: { open: boolean; run: Run; leads: Loaded<Lead[]> }) {
	if (!open) return null;
	return <Scrapes run={run} leads={leads} />;
}

// A run's scrapes: per lead and source, what was found and how much of it was new, or why it
// failed.
function Scrapes({ run, leads }: { run: Run; leads: Loaded<Lead[]> }) {
	const [scrapes] = useCommand(() => api.scrapes(run.id), run.id);

	if (scrapes.state === "loading") return <Skeleton className="mx-5 mb-3 h-16" />;
	if (scrapes.state === "failed")
		return <p className="px-5 pb-3 text-body-sm text-error">{scrapes.error}</p>;
	return (
		<table className="mx-5 mb-4 w-[calc(100%-2.5rem)] text-body-sm">
			<tbody>
				{scrapes.data.map((scrape) => (
					<ScrapeRow key={scrape.id} scrape={scrape} leads={leads} />
				))}
			</tbody>
		</table>
	);
}

function ScrapeRow({ scrape, leads }: { scrape: Scrape; leads: Loaded<Lead[]> }) {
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
	return <span>{leadLabel(lead)}</span>;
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
