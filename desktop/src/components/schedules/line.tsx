import type { Part } from "@xsocial/common";
import { Clamped, IconButton, REACTION_LOOKS } from "@xsocial/ui";
import { MessageSquare, Repeat2, RotateCcw, X } from "lucide-react";
import { startTransition, useOptimistic } from "react";

import { api, type Schedule } from "@/api";
import { ago, ahead, date } from "@/format";
import { useItem } from "@/hooks/optimistic/item";

/** The line's icons' size: 16px. */
const ICON = "size-4";

/** How many lines of a comment's words show before "Show more". */
const COMMENT_LINES = 3;

/**
 * One thing the app sends through Publora for an activity, on one line: what it sends, where it
 * stands and when, then what can still be done with it.
 *
 *   👍 Reacts with Like                           in 12 min.          [✕]
 *   ⟳ Reposts it                                 Published 3 hr. ago
 *   💬 "Well said, Jane!"                         Failed: Publora is down   [↻]
 *
 * Shown under an activity in To review, and on the Schedules screen. `shown` is the schedule as
 * its actions make it at once, until the list loads it again (Actions).
 */
export function ScheduleLine({ schedule }: { schedule: Schedule }) {
	const [shown, show] = useOptimistic(schedule);
	return (
		<li className="flex items-start gap-3">
			<PartIcon schedule={shown} className={`mt-0.5 ${ICON}`} />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<What schedule={shown} />
				<Where schedule={shown} />
			</div>
			<Actions schedule={shown} onShow={show} />
		</li>
	);
}

/**
 * A part just sent from the composer, before the app answers with its schedule: what it sends,
 * and "Queued" (or "Sending now…", posted now), without a time, which the app paces it at; no
 * Cancel until the app has it (hooks/optimistic/queued.ts).
 *
 *   👍 Reacts with Like                           Queued
 *   💬 "Well said, Jane!"                         Sending now…
 */
export function QueuedLine({ part, sending }: { part: Part; sending: boolean }) {
	return (
		<li className="flex items-start gap-3">
			<PartIcon schedule={part} className={`mt-0.5 ${ICON}`} />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<What schedule={part} />
				<span className="text-body-sm text-mute">{queuedStanding(sending)}</span>
			</div>
		</li>
	);
}

/** Where a queued part stands: sending, posted now; else waiting for its turn. */
function queuedStanding(sending: boolean): string {
	if (sending) return "Sending now…";
	return "Queued";
}

/**
 * What it sends as an icon: the reaction's own, the repost's arrows, a comment's bubble, grey.
 * `className` sizes and places it: 16px a hair down to sit on the line's first row here
 * (`mt-0.5 size-4`), 12px in a row of the Schedules list (`size-3`), as small as its text.
 */
export function PartIcon({ schedule, className }: { schedule: Part; className: string }) {
	const look = `shrink-0 text-mute ${className}`;
	if (schedule.part === "reaction") {
		const ReactionIcon = REACTION_LOOKS[schedule.reaction].Icon;
		return <ReactionIcon aria-hidden="true" className={look} />;
	}
	if (schedule.part === "repost") return <Repeat2 aria-hidden="true" className={look} />;
	return <MessageSquare aria-hidden="true" className={look} />;
}

/** What it sends: the reaction, the repost, or the comment's own words. */
function What({ schedule }: { schedule: Part }) {
	if (schedule.part === "reaction") {
		return (
			<span className="text-body-md text-ink">
				Reacts with {REACTION_LOOKS[schedule.reaction].label}
			</span>
		);
	}
	if (schedule.part === "repost") return <span className="text-body-md text-ink">Reposts it</span>;
	return <Clamped text={schedule.text} lines={COMMENT_LINES} className="text-body-md text-ink" />;
}

/**
 * Where it stands, the exact time on hover; a failure in the error colour, with why.
 *
 * | status    | reads                          |
 * | --------- | ------------------------------ |
 * | scheduled | "in 12 min."                   |
 * | sending   | "Sending now…"                 |
 * | done      | "Published 3 hr. ago"          |
 * | failed    | "Failed: Publora is down"      |
 * | cancelled | "Cancelled"                    |
 */
function Where({ schedule }: { schedule: Schedule }) {
	const now = Date.now();
	if (schedule.status === "failed") {
		return <span className="text-body-sm text-error">Failed: {schedule.error}</span>;
	}
	return (
		<span className="text-body-sm text-mute" title={date(when(schedule))}>
			{standing(schedule, now)}
		</span>
	);
}

/**
 * Where a schedule that has not failed stands, as `Where` reads it, `now` the time it reads at.
 *
 *   scheduled, due in 12 minutes → "in 12 min."
 *   done 3 hours ago             → "Published 3 hr. ago"
 */
function standing(schedule: Schedule, now: number): string {
	if (schedule.status === "scheduled") return ahead(schedule.dueAt, now);
	if (schedule.status === "sending") return "Sending now…";
	if (schedule.status === "done") return `Published ${ago(schedule.updatedAt, now)}`;
	return "Cancelled";
}

/** The moment its line is about: when it is due while it waits, when it last changed after. */
export function when(schedule: Schedule): number {
	if (schedule.status === "scheduled") return schedule.dueAt;
	return schedule.updatedAt;
}

/**
 * Cancel while it waits; Retry once it failed. Nothing for the others. Each an icon, as a line's
 * actions are (only a page's primary action is labelled).
 *
 * Each is optimistic (hooks/optimistic/item.ts): the line shows where it then stands at once
 * (Cancelled; due now), and leaves the Schedules screen's list it no longer belongs to, held until
 * the list loads again; a refusal (it started sending meanwhile) toasts, and the reload puts it
 * back.
 *
 * | did    | the line shows at once        | on the Schedules screen   |
 * | ------ | ----------------------------- | ------------------------- |
 * | Cancel | status cancelled: "Cancelled" | leaves the Queue          |
 * | Retry  | status scheduled, due now     | leaves Failed             |
 */
function Actions({
	schedule,
	onShow,
}: {
	/** The schedule as the line shows it. */
	schedule: Schedule;
	/** Shows the line as `next` at once, until the list loads it again. */
	onShow: (next: Schedule) => void;
}) {
	const item = useItem();

	/** Shows the line as `next` and leaves the list, while `act` asks the app for it. */
	function leaveAs(next: Schedule, act: () => Promise<unknown>) {
		startTransition(async () => {
			onShow(next);
			await item.leave(act());
		});
	}

	if (schedule.status === "scheduled") {
		return (
			<IconButton
				label="Cancel"
				hint="It will not go out. What else is scheduled for this activity still does."
				icon={<X className={ICON} aria-hidden="true" />}
				tone="outline"
				onClick={() => leaveAs(cancelled(schedule), () => api.cancelSchedule(schedule.id))}
			/>
		);
	}
	if (schedule.status === "failed") {
		return (
			<IconButton
				label="Retry"
				hint="Schedules it again, due now: it goes out next, paced as everything is."
				icon={<RotateCcw className={ICON} aria-hidden="true" />}
				tone="outline"
				onClick={() => leaveAs(dueNow(schedule), () => api.retrySchedule(schedule.id))}
			/>
		);
	}
	return null;
}

/** A failed schedule as retrying makes it: waiting again, due now, its failure cleared. */
function dueNow(schedule: Schedule): Schedule {
	return { ...schedule, status: "scheduled", dueAt: Date.now(), error: null };
}

/** A schedule cancelled: it will not go out. */
function cancelled(schedule: Schedule): Schedule {
	return { ...schedule, status: "cancelled" };
}
