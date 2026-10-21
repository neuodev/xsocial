import { Button, Page, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, attempt, type Lead, type Run, type Status } from "@/api";
import { More } from "@/components/common/more";
import { Unavailable } from "@/components/common/unavailable";
import { BudgetCoverage } from "@/components/runs/coverage";
import { RunReport } from "@/components/runs/report";
import { Usage } from "@/components/runs/usage";
import { clock, date, upcoming } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { usePages } from "@/hooks/pages";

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

// The Runs screen: where the monitor stands and Run now, what runs spent on Apify, then the
// latest monitor runs; open one for its report: how far the budget went in each tier, what was
// new, and every check behind a button. The bar lines up
// with the page's title and the cards' edges below it: where the monitor stands on the left, Run
// now on the far right, whether or not there is anything on the left.
export function Runs({ status }: { status: Loaded<Status> }) {
	const [leads] = useCommand(api.leads);

	return (
		<Page eyebrow="8am and 1pm, plus Run now" title="Runs">
			<div className="flex items-center gap-3">
				<div className="flex-1">
					<MonitorState status={status} />
				</div>
				<RunNow status={status} />
			</div>
			<Usage />
			<BudgetCoverage />
			<RunList leads={leads} />
		</Page>
	);
}

// "Running since 8:00 AM" during a run, otherwise when the next scheduled run is, or that the
// automatic runs are off (turned on and off in Settings). Nothing when the status could not
// load: its toast says why.
function MonitorState({ status }: { status: Loaded<Status> }) {
	if (status.state === "loading") return <Skeleton className="h-4 w-32" />;
	if (status.state === "failed") return null;

	const { running, nextRunAt } = status.data;
	if (running) {
		return (
			<span className="flex items-center gap-2 text-body-md text-ink">
				<span className="size-2 animate-pulse rounded-full bg-link" />
				Running since {clock(running.startedAt)}
			</span>
		);
	}
	if (!status.data.autoRun) {
		return (
			<span className="text-body-md text-mute">
				Automatic runs are off: turn them on in Settings
			</span>
		);
	}
	if (nextRunAt === null) return null;
	return <span className="text-body-md text-body">Next run {upcoming(nextRunAt)}</span>;
}

// Starts a run now, billed to the Apify account; a toast says why when it cannot (no token, no
// leads).
function RunNow({ status }: { status: Loaded<Status> }) {
	const running = status.state === "ready" && status.data.running !== null;
	return (
		<Button variant="primary" disabled={running} onClick={() => attempt(api.runNow)}>
			Run now
		</Button>
	);
}

// Every run, the latest first, a page at a time as the list scrolls (hooks/pages.ts).
function RunList({ leads }: { leads: Loaded<Lead[]> }) {
	const [runs, more] = usePages(
		async (from) => {
			const page = await api.runs(from);
			return { items: page.runs, next: page.next, total: null };
		},
		"runs",
		(run) => run.id,
	);
	if (runs.state === "loading") return <RunsSkeleton />;
	if (runs.state === "failed") return <Unavailable what="the runs" />;
	if (runs.data.items.length === 0) {
		return <p className="py-8 text-center text-body-md text-mute">No runs yet.</p>;
	}
	return (
		<div className="flex flex-col gap-3">
			<ul className="divide-y divide-hairline rounded-md border border-hairline bg-canvas-elevated">
				{runs.data.items.map((run) => (
					<RunRow key={run.id} run={run} leads={leads} />
				))}
			</ul>
			<More next={runs.data.next} onMore={more}>
				<RunsSkeleton />
			</More>
		</div>
	);
}

function RunsSkeleton() {
	return <Skeleton className="h-40 w-full rounded-md" label="Loading runs" />;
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

// An opened run's report (components/runs/report.tsx).
function Details({ open, run, leads }: { open: boolean; run: Run; leads: Loaded<Lead[]> }) {
	if (!open) return null;
	return <RunReport runId={run.id} leads={leads} />;
}
