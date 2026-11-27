import { Button, IconButton, More, Skeleton, Tooltip } from "@xsocial/ui";
import { cva } from "class-variance-authority";
import { CircleAlert, CircleCheck, CircleX, Play, Square } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";

import { api, type Lead, type Run, type Status, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { BarActions } from "@/components/frame";
import { BudgetCoverage } from "@/components/runs/coverage";
import { RunReport } from "@/components/runs/report";
import { Usage } from "@/components/runs/usage";
import { clock, date, lasted, plural, upcoming } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useNow } from "@/hooks/now";
import { useOpenItem } from "@/hooks/open";
import { useHeld } from "@/hooks/optimistic/held";
import { type Pages, usePages } from "@/hooks/pages";

/** A run's status in its colour: blue while running or once it succeeded, amber, red. */
const statusTone = cva("", {
	variants: {
		status: {
			running: "text-link",
			succeeded: "text-link",
			partial: "text-warning-deep",
			failed: "text-error",
		},
	},
});

/** A run's status in words, by its status: "partial" reads "Partly failed". */
const LABEL_BY_STATUS: Record<Run["status"], string> = {
	running: "Running",
	succeeded: "Succeeded",
	partial: "Partly failed",
	failed: "Failed",
};

/** A finished run's status as an icon, by its status: a check, a warning, a cross. */
const ICON_BY_STATUS = { succeeded: CircleCheck, partial: CircleAlert, failed: CircleX };

/**
 * The Runs screen, split as Linear's Inbox: on the left, what runs spent on Apify and how far
 * each run's budget got, then every monitor run, one dense row each, the latest first; on the
 * right, the run open, the latest at first: its report, how far the budget went in each tier,
 * what was new, and every check behind a button. A click opens another run, and J or ↓, K or ↑
 * move through them (hooks/open.ts). Each side scrolls on its own. Run now sits at the right of
 * the panel's bar (`BarActions`), where the monitor stands in its tooltip; during a run, what it
 * is doing, and End run (`RunNow`).
 *
 *   Runs                                                                         (▷)
 *   Apify usage    Runs  Research   │ ⚠ 21 Oct 2026 at 11:42 · Manual · 2 min
 *   $5.12 spent over 27 runs        │                               Partly failed
 *   [the chart]                     │ Checked 252 of 1,272 leads; its budget ran out…
 *   Budget coverage (i) …           │ HOW FAR THE BUDGET WENT
 *   ────────────────────────────────│ Fresh  12 of 12  ██████████ 100%
 *   Runs                            │ …
 *   ⚠ 21 Oct 2026 at 11:42  Manual  │
 *   ✓ 21 Oct 2026 at 08:00  Sched…  │
 */
export function Runs({ status }: { status: Loaded<Status> }) {
	const [leads] = useCommand(api.leads, "", { topics: ["leads"] });
	const [runs, loadMoreRuns] = usePages(
		/** A page of the runs from `from` on, the latest first. */
		async (from) => {
			const runPage = await api.runs(from);
			return { items: runPage.runs, next: runPage.next, total: null };
		},
		"runs",
		{ id: (run) => run.id, topics: ["runs"] },
	);
	const [openRunId, openRunById] = useOpenItem(listRunIds(runs));
	const shownRun = findOpenRun(runs, openRunId);

	return (
		<div className="flex h-full">
			<BarActions>
				<RunNow status={status} />
			</BarActions>
			<div className="flex w-120 shrink-0 flex-col overflow-y-auto border-hairline border-e">
				<div className="px-5">
					<Usage />
					<BudgetCoverage />
				</div>
				<RunList runs={runs} more={loadMoreRuns} open={openRunId} onOpen={openRunById} />
			</div>
			<Opened run={shownRun} leads={leads} />
		</div>
	);
}

/** Lists the runs' ids, in the list's order; none while they load. */
function listRunIds(runs: Loaded<Pages<Run>>): string[] {
	if (runs.state !== "ready") return [];
	return runs.data.items.map((run) => run.id);
}

/** Finds the run open; none while the runs load, or when there are none. */
function findOpenRun(runs: Loaded<Pages<Run>>, openRunId: string | null): Run | null {
	if (runs.state !== "ready") return null;
	const openedRun = runs.data.items.find((run) => run.id === openRunId);
	if (openedRun === undefined) return null;
	return openedRun;
}

/**
 * Starts a run now, billed to the Apify account: the page's primary action, so the labelled
 * primary pill, what it stands on in its tooltip; a toast says why when it cannot (no token, no
 * leads). During a run, in its place, what is happening (`Running`); "Run now" back once it ends.
 *
 *   (▶ Run now)   →   ( ● Starting run )   →   ( ● Running since 13:02 ) (■)
 *
 * Both are optimistic: pressed, Run now gives way at once to "Starting run" (`useStarting`),
 * until the status shows the run, so it cannot be pressed twice; a refusal toasts and puts Run
 * now back. Ending a run brings Run now back at once (hooks/optimistic/held.ts), until the status
 * says the run ended; a refusal toasts and shows the run again.
 */
function RunNow({ status }: { status: Loaded<Status> }) {
	const runningRun = findRunningRun(status);
	const [running, holdRunning, dropRunning] = useHeld(runningRun);
	const runStarting = useStarting(runningRun);

	/** Shows the run starting at once, then asks for it; a refusal shows Run now again. */
	async function startRun() {
		runStarting.show();
		const started = await toastFailure(api.runNow());
		if (!started) runStarting.clear();
	}

	/** Shows no run at once, then ends `run`; a refusal shows it again. */
	async function endRun(run: Run) {
		holdRunning(null);
		const ended = await toastFailure(api.endRun(run.id));
		if (!ended) dropRunning();
	}

	if (running !== null) return <Running run={running} onEnd={() => endRun(running)} />;
	if (runStarting.shown) return <RunPill isQuiet={false}>Starting run</RunPill>;
	return <StartRun status={status} onStart={startRun} />;
}

/**
 * The longest "Starting run" shows without the status showing the run, in milliseconds: a run
 * starts within seconds, so after 30 × 1,000 = 30,000 ms Run now comes back rather than staying
 * hidden behind a run that never began.
 */
const MAX_STARTING_MS = 30 * 1000;

/**
 * Whether a run asked for is starting: shown from `show()` until the status shows a run
 * (`runningRun`), `clear()` (a refusal), or MAX_STARTING_MS. Plain state rather than `useHeld`,
 * which would show it again once the run ended and none ran, the value it was held over.
 */
function useStarting(runningRun: Run | null) {
	const [shown, setShown] = useState(false);

	// The run shows: it started.
	useEffect(() => {
		if (runningRun !== null) setShown(false);
	}, [runningRun]);

	// No run after MAX_STARTING_MS: Run now comes back.
	useEffect(() => {
		if (!shown) return;
		const startingTimer = setTimeout(() => setShown(false), MAX_STARTING_MS);
		return () => clearTimeout(startingTimer);
	}, [shown]);

	return { shown, show: () => setShown(true), clear: () => setShown(false) };
}

/**
 * How long a run's desktop may go unheard before the bar says so, in milliseconds: it holds its
 * run every minute (desktop/src-tauri/src/monitor.rs, `hold`), so two minutes is one hold missed
 * and the next late: 2 × 60 × 1,000 = 120,000 ms.
 */
const QUIET_AFTER = 2 * 60 * 1000;

/**
 * How often the running pill reads the clock again, in milliseconds, to turn quiet on time:
 * 30 × 1,000 = 30,000 ms, so it says so at most half a minute after QUIET_AFTER.
 */
const CLOCK_EVERY = 30 * 1000;

/** The run pill's dot: blue and pulsing while the run is heard from, amber and still once quiet. */
const runDot = cva("size-2 rounded-full", {
	variants: {
		isQuiet: {
			true: "bg-warning",
			false: "animate-pulse bg-link",
		},
	},
});

/**
 * A run under way, rather than a faded button: a quiet hairline pill, a pulsing blue dot, and
 * what the run is doing; an amber dot once its desktop has gone quiet.
 *
 *   ( ● Running since 22:26 )        ( ● Not heard from since 22:41 )
 */
function RunPill({ isQuiet, children }: { isQuiet: boolean; children: ReactNode }) {
	return (
		<span
			role="status"
			className="flex h-8 items-center gap-2 rounded-full border border-hairline px-3 text-label-sm text-body"
		>
			<span aria-hidden="true" className={runDot({ isQuiet })} />
			{children}
		</span>
	);
}

/**
 * A run under way: since when; once its desktop has gone quiet (asleep, quit, offline) for over
 * QUIET_AFTER, when it was last heard from instead (the API ends it 5 minutes after that on its
 * own). Beside it, End run, for its member or an admin to end it now: one stuck on a computer
 * that quit, or one started by mistake.
 *
 *   ( ● Running since 22:26 ) (■)        ( ● Not heard from since 22:41 ) (■)
 */
function Running({ run, onEnd }: { run: Run; onEnd: () => void }) {
	const quietSince = findQuietSince(run, useNow(CLOCK_EVERY));
	return (
		<>
			<RunPill isQuiet={quietSince !== null}>{writeRunningLabel(run, quietSince)}</RunPill>
			<IconButton
				label="End run"
				hint="Ends it now; what it checked so far stays. For a run stuck on a computer that slept or quit: its member or an admin can."
				icon={<Square aria-hidden="true" className="size-4" />}
				onClick={onEnd}
			/>
		</>
	);
}

/**
 * Finds when the run's desktop was last heard from, once that is more than QUIET_AFTER before
 * `now`; null while it is heard from, or when the API does not say (before 1.4.0).
 *
 * | heardAt | now   | quiet since |
 * | ------- | ----- | ----------- |
 * | 22:41   | 22:42 | null        |
 * | 22:41   | 22:44 | 22:41       |
 * | null    | any   | null        |
 */
function findQuietSince(run: Run, now: number): number | null {
	if (run.heardAt === null || now - run.heardAt <= QUIET_AFTER) return null;
	return run.heardAt;
}

/** Writes "Running since 22:26", or "Not heard from since 22:41" once quiet. */
function writeRunningLabel(run: Run, quietSince: number | null): string {
	if (quietSince === null) return `Running since ${clock(run.startedAt)}`;
	return `Not heard from since ${clock(quietSince)}`;
}

/** Run now, the page's primary action. */
function StartRun({ status, onStart }: { status: Loaded<Status>; onStart: () => void }) {
	return (
		<Tooltip label="Run now" hint={writeRunHint(status)}>
			<Button variant="primary" icon={<Play aria-hidden="true" />} onClick={onStart}>
				Run now
			</Button>
		</Tooltip>
	);
}

/** Finds the run in progress; null when none is, or while the status loads. */
function findRunningRun(status: Loaded<Status>): Run | null {
	if (status.state !== "ready") return null;
	return status.data.running;
}

/**
 * Writes where the monitor stands, for Run now's tooltip: when the next scheduled run is, or that
 * the automatic runs are off (turned on and off in Settings); and what a run costs.
 *
 * | status                     | hint                                                    |
 * | -------------------------- | ------------------------------------------------------- |
 * | runs on, next Sat 8:00 AM  | Next run Sat 8:00 AM. Billed to your Apify account.     |
 * | runs off                   | Automatic runs are off: turn them on in Settings. Billed… |
 * | loading, or none scheduled | Billed to your Apify account.                           |
 */
function writeRunHint(status: Loaded<Status>): string {
	const billedNote = "Billed to your Apify account.";
	if (status.state !== "ready") return billedNote;
	if (!status.data.autoRun) {
		return `Automatic runs are off: turn them on in Settings. ${billedNote}`;
	}
	if (status.data.nextRunAt === null) return billedNote;
	return `Next run ${upcoming(status.data.nextRunAt)}. ${billedNote}`;
}

/** The runs as loaded, and which one is open, as the list on the left takes them. */
type Listed = {
	/** Every run loaded so far, the latest first. */
	runs: Loaded<Pages<Run>>;
	/** Loads the next page of runs, from `from` on. */
	more: (from: string) => void;
	/** The id of the run open; null for none. */
	open: string | null;
	/** Opens the run with this id. */
	onOpen: (id: string) => void;
};

/**
 * Every run, the latest first, a page at a time as the list scrolls (hooks/pages.ts), under a
 * group row, Linear-style.
 */
function RunList({ runs, more, open, onOpen }: Listed) {
	return (
		<section aria-label="Runs" className="border-hairline border-t">
			<div className="flex h-10 items-center border-hairline border-b bg-hairline-soft px-5">
				<span className="text-label-sm text-ink">Runs</span>
			</div>
			<Rows runs={runs} more={more} open={open} onOpen={onOpen} />
		</section>
	);
}

/** The list's rows: their shape while they load, "No runs yet." before the first. */
function Rows({ runs, more, open, onOpen }: Listed) {
	if (runs.state === "loading") return <RowsSkeleton />;
	if (runs.state === "failed") return <Unavailable what="the runs" />;
	if (runs.data.items.length === 0) {
		return <p className="py-14 text-center text-body-md text-mute">No runs yet.</p>;
	}
	return (
		<>
			<ul className="divide-y divide-hairline">
				{runs.data.items.map((run) => (
					<RunRow key={run.id} run={run} open={run.id === open} onOpen={() => onOpen(run.id)} />
				))}
			</ul>
			<More next={runs.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</>
	);
}

/** A few rows' shape while they load. */
function RowsSkeleton() {
	return (
		<div className="divide-y divide-hairline">
			<span className="sr-only">Loading runs</span>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

/** One row's shape: its icon, when it started, how long it took. */
function RowSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 px-5">
			<Skeleton className="size-4 rounded-full" />
			<Skeleton className="h-4 w-40" />
			<Skeleton className="ms-auto h-4 w-12" />
		</div>
	);
}

/** A run's row: the open one filled; the rest lighter on hover. */
const runRow = cva(
	"flex h-11 w-full cursor-pointer items-center gap-3 px-5 text-start text-body-md transition-colors",
	{
		variants: {
			open: {
				true: "bg-hairline",
				false: "hover:bg-hairline-soft",
			},
		},
	},
);

/**
 * One run, as one dense line: its status's icon, when it started, scheduled or by hand, and how
 * long it took. Filled while open, and scrolled into view as the keys move to it.
 */
function RunRow({ run, open, onOpen }: { run: Run; open: boolean; onOpen: () => void }) {
	const rowButton = useRef<HTMLButtonElement>(null);

	/** Scrolls the row into view once it opens, as J or K move to it. */
	useEffect(() => {
		if (open) rowButton.current?.scrollIntoView({ block: "nearest" });
	}, [open]);

	return (
		<li>
			<button
				ref={rowButton}
				type="button"
				aria-current={open ? "true" : undefined}
				onClick={onOpen}
				className={runRow({ open })}
			>
				<StatusIcon status={run.status} />
				<span className="min-w-0 flex-1 truncate text-ink tabular-nums">{date(run.startedAt)}</span>
				<span className="shrink-0 text-body-sm text-mute">{writeTrigger(run)}</span>
				<span className="w-24 shrink-0 text-end text-body-sm text-faint">{writeDuration(run)}</span>
			</button>
		</li>
	);
}

/**
 * A run's status as an icon, in its colour, its name for screen readers; a pulsing dot while it
 * runs.
 */
function StatusIcon({ status }: { status: Run["status"] }) {
	if (status === "running") {
		return (
			<span className="flex size-4 shrink-0 items-center justify-center">
				<span className="size-2 animate-pulse rounded-full bg-link" />
				<span className="sr-only">{LABEL_BY_STATUS[status]}</span>
			</span>
		);
	}
	const StatusGlyph = ICON_BY_STATUS[status];
	return (
		<span className="flex shrink-0" title={LABEL_BY_STATUS[status]}>
			<StatusGlyph aria-hidden="true" className={statusTone({ status, className: "size-4" })} />
			<span className="sr-only">{LABEL_BY_STATUS[status]}</span>
		</span>
	);
}

/** Writes what started the run: "Scheduled" or "Manual". */
function writeTrigger(run: Run): string {
	if (run.trigger === "scheduled") return "Scheduled";
	return "Manual";
}

/** Writes how long it took: "2 min"; "running" while it runs. */
function writeDuration(run: Run): string {
	if (run.finishedAt === null) return "running";
	return lasted(run.startedAt, run.finishedAt);
}

/**
 * The run open, on the right, at a readable width, scrolling on its own: when it started,
 * scheduled or by hand, the leads it set out to check and how long it took, its status, and its
 * report (report.tsx). Keyed by it, so another opens at its top. Nothing while none is.
 *
 *   ⚠ 21 Oct 2026 at 11:42                                    Partly failed
 *   Manual · 120 leads · 2 min
 *   the run's report
 */
function Opened({ run, leads }: { run: Run | null; leads: Loaded<Lead[]> }) {
	if (run === null) return <div className="flex-1" />;
	return (
		<div key={run.id} className="min-w-0 flex-1 overflow-y-auto">
			<article className="mx-auto flex max-w-2xl flex-col gap-6 px-8 py-6">
				<header className="flex flex-col gap-1">
					<div className="flex items-center gap-2">
						<StatusIcon status={run.status} />
						<h2 className="text-heading-md text-ink">{date(run.startedAt)}</h2>
						<span className={statusTone({ status: run.status, className: "ms-auto text-body-sm" })}>
							{LABEL_BY_STATUS[run.status]}
						</span>
					</div>
					<p className="text-body-sm text-mute">{writeRunFacts(run)}</p>
				</header>
				<RunReport runId={run.id} leads={leads} />
			</article>
		</div>
	);
}

/**
 * Writes a run's facts in a line, each one known: the leads it set out to check left out when the
 * API does not say.
 *
 *   manual, 120 planned, 2 min → "Manual · 120 leads · 2 min"
 *   scheduled, none said       → "Scheduled · 2 min"
 */
function writeRunFacts(run: Run): string {
	const runFacts = [writeTrigger(run)];
	if (run.planned !== null) runFacts.push(plural(run.planned, "lead", "leads"));
	runFacts.push(writeDuration(run));
	return runFacts.join(" · ");
}
