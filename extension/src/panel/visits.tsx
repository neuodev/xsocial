import { LINKEDIN_PLANS, type LinkedinPlan, type MemberVisits, safe } from "@xsocial/common";
import { Button, Chip, Dialog, IconButton, Meter, Skeleton, Tooltip, toast } from "@xsocial/ui";
import { cva } from "class-variance-authority";
import { MessageSquare, ThumbsUp, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { desktop } from "@/panel/connection";
import {
	addPendingOpens,
	chooseHint,
	describeAgainstLimit,
	formatCount,
	listBreakdown,
	listEngagementBreakdown,
	listPeriodTotals,
	NAME_BY_PLAN,
} from "@/panel/counts";
import { rememberVisits, useOpenQuestion, usePendingOpens } from "@/panel/opens";
import { usePanelHost } from "@/panel/views/host";

/**
 * The visits strip under the panel's header (docs/visits.md §6), on every view, one row of
 * today's figures: the profiles the member's LinkedIn account viewed against their plan's
 * limit, as a `Meter` ring and a count, then the comments and reactions they made:
 *
 *     ◔ 134 / 200 profiles  ·  💬 4  ·  👍 12  today
 *
 * Hovering the profiles shows today's breakdown by kind and source, the week's and the month's
 * against their limits, and the warning near one; hovering the comments and reactions shows
 * their last 24 hours, 7 days and 30 days (counts.ts).
 * A profile the panel opens counts at once, before the app's next count includes it (opens.ts).
 * Under it, while the member hasn't said which LinkedIn plan they have, the plan question.
 */

/**
 * What the strip shows: a skeleton until the app first answers, then its latest answer; nothing
 * when the app couldn't be asked before it ever answered (the view under it says why).
 */
type Shown =
	| { state: "loading" }
	| { state: "shown"; visits: MemberVisits }
	| { state: "unavailable" };

/**
 * Reads the member's visits from the app when mounted and each time the panel may have changed
 * (`host.onChanged`), and returns what to show, with how to read them again at once. A read that
 * fails after one worked keeps the last answer. Each answer is handed to the panel's opens too
 * (`rememberVisits`), to weigh the next profile against the limit.
 */
function useVisits(): { shown: Shown; reload: () => Promise<void> } {
	const host = usePanelHost();
	const [shown, setShown] = useState<Shown>({ state: "loading" });

	/** Asks the app for the visits; keeps what shows when it can't be asked. */
	const reload = useCallback(async () => {
		const readStartedAt = Date.now();
		const stop = await host.blocked();
		if (stop !== null) return setShown(keepShownOrGiveUp);
		const visits = await safe(desktop().countVisits());
		if (visits.errored()) return setShown(keepShownOrGiveUp);
		rememberVisits(visits.unwrap(), readStartedAt);
		setShown({ state: "shown", visits: visits.unwrap() });
	}, [host]);

	useEffect(() => {
		void reload();
		return host.onChanged(() => void reload());
	}, [host, reload]);
	return { shown, reload };
}

/** Keeps an answer already shown; gives up on one never shown, showing nothing. */
function keepShownOrGiveUp(current: Shown): Shown {
	if (current.state === "shown") return current;
	return { state: "unavailable" };
}

/**
 * The strip, with the profiles the panel just opened counted, and the plan question under it
 * while the member's plan isn't known.
 */
export function VisitsStrip() {
	const { shown, reload } = useVisits();
	const pendingOpens = usePendingOpens();
	if (shown.state === "unavailable") return null;
	if (shown.state === "loading") return <StripSkeleton />;
	return (
		<>
			<Strip visits={addPendingOpens(shown.visits, pendingOpens)} />
			<PlanQuestion visits={shown.visits} reload={reload} />
		</>
	);
}

/** The strip's shape while the app first answers: the ring and today's figures, pulsing. */
function StripSkeleton() {
	return (
		<div className="flex h-7 items-center gap-2 border-hairline border-b px-4">
			<Skeleton className="size-3.5 rounded-full" label="Loading your profile views" />
			<Skeleton className="h-3 w-56" />
		</div>
	);
}

/**
 * A count's colour by its level: the quiet tertiary grey while calm, the warning's deep amber
 * near the limit (its light hue, the ring's, can't be read as text on white), danger over it.
 */
const levelText = cva("", {
	variants: {
		level: { calm: "text-fg-tertiary", near: "text-warning-deep", over: "text-danger" },
	},
});

/**
 * The strip's one row, today's figures only, the rest in its hovers:
 *
 *     ◔ 20 / 200 profiles  ·  💬 4  ·  👍 12  today
 *
 * - the ring of today's profiles, coloured by the worst of the three periods, so a week or a
 *   month near its limit still shows; then today's count against its limit, coloured by its
 *   own. Hovering them shows today's breakdown by source and kind, the week's and the month's
 *   against their limits, and the warning near one;
 * - the comments and reactions made on the leads' posts today, no limits (LinkedIn publishes
 *   none). Hovering them shows the last 24 hours, 7 days and 30 days.
 */
function Strip({ visits }: { visits: MemberVisits }) {
	const today = visits.profiles.day;
	const todayProfiles = describeAgainstLimit({
		count: today.xsocial + today.own,
		limit: visits.limits.day,
	});
	const todayText = `${todayProfiles} profiles today`;
	return (
		<div className="flex h-7 min-w-0 items-center gap-2 border-hairline border-b px-4 text-body-sm text-fg-tertiary tabular-nums">
			<Tooltip
				label={todayText}
				points={[...listBreakdown(visits), ...listPeriodTotals(visits)]}
				hint={chooseHint(visits) ?? undefined}
				side="bottom"
			>
				<span className="flex shrink-0 items-center gap-2">
					<Meter
						counts={{ xsocial: today.xsocial, own: today.own, limit: visits.limits.day }}
						level={visits.levels.worst}
						label={todayText}
					/>
					<span className={levelText({ level: visits.levels.day })}>{todayProfiles} profiles</span>
				</span>
			</Tooltip>
			<Separator />
			<Tooltip
				label="Your comments and reactions on your leads' posts"
				points={listEngagementBreakdown(visits.engagements)}
				side="bottom"
			>
				<span className="flex shrink-0 items-center gap-2">
					<span className="flex items-center gap-1">
						<MessageSquare aria-hidden="true" className="size-3 text-mute" />
						{formatCount(visits.engagements.day.comments)}
						<span className="sr-only"> comments</span>
					</span>
					<Separator />
					<span className="flex items-center gap-1">
						<ThumbsUp aria-hidden="true" className="size-3 text-mute" />
						{formatCount(visits.engagements.day.reactions)}
						<span className="sr-only"> reactions</span>
					</span>
				</span>
			</Tooltip>
			<span className="text-mute">today</span>
		</div>
	);
}

/** The quiet dot between the strip's figures. */
function Separator() {
	return (
		<span aria-hidden="true" className="text-mute">
			·
		</span>
	);
}

/** Where the panel remembers the member skipped the plan question, in `chrome.storage.local`. */
const PLAN_QUESTION_SKIPPED_KEY = "plan-question-skipped";

/**
 * Whether the member skipped the plan question on this computer: null until read, then true or
 * false; `skip` remembers it at once.
 */
function usePlanQuestionSkipped(): { skipped: boolean | null; skip: () => void } {
	const [skipped, setSkipped] = useState<boolean | null>(null);
	useEffect(() => {
		void readPlanQuestionSkipped().then(setSkipped);
	}, []);

	/** Hides the question now, and for good on this computer. */
	const skip = () => {
		setSkipped(true);
		void chrome.storage.local.set({ [PLAN_QUESTION_SKIPPED_KEY]: true });
	};
	return { skipped, skip };
}

/** Reads whether the plan question was skipped; false when it never was. */
async function readPlanQuestionSkipped(): Promise<boolean> {
	const stored = await chrome.storage.local.get(PLAN_QUESTION_SKIPPED_KEY);
	return stored[PLAN_QUESTION_SKIPPED_KEY] === true;
}

/**
 * The plan question, asked once, while the member hasn't said which LinkedIn plan they have
 * (weighed as Free meanwhile), nor skipped it:
 *
 *     Your LinkedIn plan?  Free  Premium  Sales Navigator                                 ×
 *
 * A plan picked hides it at once, then the app saves it and the strip reads its limits again; a
 * failure toasts and asks again.
 */
function PlanQuestion({ visits, reload }: { visits: MemberVisits; reload: () => Promise<void> }) {
	const [isAnswered, setIsAnswered] = useState(false);
	const planQuestion = usePlanQuestionSkipped();
	if (visits.plan !== null || isAnswered || planQuestion.skipped !== false) return null;

	/** Hides the question, saves the plan, then reads the limits again; asks again on failure. */
	const choosePlan = async (plan: LinkedinPlan) => {
		setIsAnswered(true);
		const saved = await safe(desktop().setLinkedinPlan(plan));
		if (saved.errored()) {
			toast(`Couldn't save your LinkedIn plan: ${saved.error().message}`);
			return setIsAnswered(false);
		}
		await reload();
	};
	return (
		<div className="flex flex-wrap items-center gap-x-2 gap-y-1 border-hairline border-b px-4 py-1.5 text-body-sm">
			<span className="text-mute">Your LinkedIn plan?</span>
			{LINKEDIN_PLANS.map((plan) => (
				<PlanChoice key={plan} plan={plan} choosePlan={choosePlan} />
			))}
			<IconButton
				label="Not now"
				hint="Weighed as Free. Set it later in the app's settings."
				size="sm"
				icon={<X aria-hidden="true" />}
				onClick={planQuestion.skip}
				className="ms-auto"
			/>
		</div>
	);
}

/** One plan to pick, by its name. */
function PlanChoice({
	plan,
	choosePlan,
}: {
	plan: LinkedinPlan;
	choosePlan: (plan: LinkedinPlan) => Promise<void>;
}) {
	return <Chip label={NAME_BY_PLAN[plan]} active={false} onClick={() => void choosePlan(plan)} />;
}

/**
 * The confirm a profile opened from the panel asks first, over the day's limit (opens.ts), once
 * an hour; nothing while none waits. Closing it (×, Escape, a click outside) is "Cancel".
 *
 *     ╭ Over today's limit ─────────────────────────────────────────────── × ╮
 *     │ Your account viewed 201 profiles today, over Premium's limit of 200.  │
 *     │ Open anyway?                                                          │
 *     │                                              (Cancel) (Open anyway)   │
 *     ╰───────────────────────────────────────────────────────────────────────╯
 */
export function OverLimitConfirm() {
	const question = useOpenQuestion();
	if (question === null) return null;
	return (
		<Dialog
			open
			onOpenChange={(isOpen) => {
				if (!isOpen) question.answer(false);
			}}
			size="small"
			title="Over today's limit"
			description={question.text}
		>
			<div className="flex justify-end gap-2 pt-4">
				<Button variant="ghost" onClick={() => question.answer(false)}>
					Cancel
				</Button>
				<Button variant="primary" onClick={() => question.answer(true)}>
					Open anyway
				</Button>
			</div>
		</Dialog>
	);
}
