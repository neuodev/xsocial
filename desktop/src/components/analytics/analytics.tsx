import { Chart, Page, type Series, Skeleton } from "@xsocial/ui";
import { sumBy } from "remeda";

import { type Analytics as AnalyticsData, api, type EngagementDay } from "@/api";
import type { Topic } from "@/changes";
import { StageMoves } from "@/components/analytics/flow";
import { Leads } from "@/components/analytics/leads";
import { rate, Section, type TileData, Tiles } from "@/components/analytics/section";
import { Unavailable } from "@/components/common/unavailable";
import { calendarDay, count } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

/** How far back the screen looks, in days. */
const DAYS = 30;

/**
 * What the analytics hold: the leads on the list, added and removed, and their stages ("leads");
 * the activities collected each day and the responses to the user's comments ("activities");
 * what became of their proposals ("proposals"), scheduled ("schedules") or done on LinkedIn
 * ("engagements"); and the leads' tiers, as the runs check them ("runs").
 */
const ANALYTICS_TOPICS: readonly Topic[] = [
	"leads",
	"activities",
	"proposals",
	"schedules",
	"engagements",
	"runs",
];

/**
 * The Analytics screen: how the list of leads is doing (`Leads`), where its leads moved between
 * stages (`StageMoves`), then what comes of what the runs collect: today's numbers, then the last
 * 30 days, day by day. Each day counts the activities collected that day and what became of their
 * proposals so far (src-tauri/src/analytics.rs), so a day keeps moving while its proposals wait
 * for review. Read again as what it counts changes (`ANALYTICS_TOPICS`).
 */
export function Analytics() {
	const [analytics] = useCommand(() => api.analytics(DAYS), "", { topics: ANALYTICS_TOPICS });
	return (
		<Page>
			<Body analytics={analytics} />
		</Page>
	);
}

/** The sections once the analytics load; their shape while loading; a line when they failed. */
function Body({ analytics }: { analytics: Loaded<AnalyticsData> }) {
	if (analytics.state === "loading") return <BodySkeleton />;
	if (analytics.state === "failed") return <Unavailable what="the analytics" />;
	return (
		<>
			<Leads leads={analytics.data.leads} tiers={analytics.data.tiers} days={DAYS} />
			<StageMoves stageMoves={analytics.data.stageMoves} days={DAYS} />
			<Today today={analytics.data.days.at(-1)} />
			<Month engagementDays={analytics.data.days} />
		</>
	);
}

/**
 * Today's numbers as tiles: what was collected, how much of it got a proposal, and what became
 * of those so far.
 */
function Today({ today }: { today: EngagementDay | undefined }) {
	if (today === undefined) return null;
	return (
		<Section title="Today" help="What was collected today, and what became of it so far.">
			<DayTiles dayCounts={today} />
		</Section>
	);
}

/**
 * The last 30 days: the totals, then a chart of what was collected each day against how much of
 * it was commented on and skipped.
 */
function Month({ engagementDays }: { engagementDays: EngagementDay[] }) {
	return (
		<Section
			title={`Last ${DAYS} days`}
			help="Each day: what was collected, and what became of its proposals so far."
		>
			<DayTiles dayCounts={sumDayCounts(engagementDays)} />
			<Chart
				label={`Activities collected a day over the last ${DAYS} days, against those commented on and skipped`}
				labels={engagementDays.map((engagementDay) => calendarDay(engagementDay.date))}
				series={buildDaySeries(engagementDays)}
				format={count}
			/>
		</Section>
	);
}

/**
 * Builds the chart's three lines: what was collected (the subject) and the two outcomes that
 * matter, commented on and skipped. No line for the proposals: one is made for every activity
 * collected, so it would lie on the collected one.
 */
function buildDaySeries(engagementDays: EngagementDay[]): Series[] {
	return [
		{
			name: "Collected",
			values: engagementDays.map((engagementDay) => engagementDay.collected),
			style: "area",
			tone: "link",
		},
		{
			name: "Commented",
			values: engagementDays.map((engagementDay) => engagementDay.commented),
			style: "line",
			tone: "warning",
		},
		{
			name: "Skipped",
			values: engagementDays.map((engagementDay) => engagementDay.skipped),
			style: "line",
			tone: "error",
		},
	];
}

/**
 * A day's (or a total's) numbers as a row of tiles: what was collected, then what became of it,
 * each outcome with its share of the proposals. No tile for the proposals themselves: one is
 * made for every activity collected, so it would repeat the first.
 *
 *   Collected   Commented     Reacted or reposted   Scheduled     Skipped       To review
 *   10          3             2                     1             3             1
 *               30% of them   20% of them           10% of them   30% of them   10% of them
 */
function DayTiles({ dayCounts }: { dayCounts: DayCounts }) {
	const dayTiles: TileData[] = [
		{ label: "Collected", value: dayCounts.collected, share: null },
		{
			label: "Commented",
			value: dayCounts.commented,
			share: writeProposalShare(dayCounts.commented, dayCounts.proposed),
		},
		{
			label: "Reacted or reposted",
			value: dayCounts.engaged,
			share: writeProposalShare(dayCounts.engaged, dayCounts.proposed),
		},
		{
			label: "Scheduled",
			value: dayCounts.scheduled,
			share: writeProposalShare(dayCounts.scheduled, dayCounts.proposed),
		},
		{
			label: "Skipped",
			value: dayCounts.skipped,
			share: writeProposalShare(dayCounts.skipped, dayCounts.proposed),
		},
		{
			label: "To review",
			value: dayCounts.toReview,
			share: writeProposalShare(dayCounts.toReview, dayCounts.proposed),
		},
	];
	return <Tiles tiles={dayTiles} />;
}

/**
 * Writes an outcome's share of the proposals, as its tile says it: 3 of 10 → "30% of them";
 * null without proposals.
 */
function writeProposalShare(outcomes: number, proposals: number): string | null {
	const share = rate(outcomes, proposals);
	if (share === null) return null;
	return `${share} of them`;
}

/** A day's counts, without its date: what the tiles show, for one day or several added up. */
type DayCounts = Omit<EngagementDay, "date">;

/**
 * Sums the days' counts, each on its own.
 *
 * For days of `{ collected: 2, commented: 1 }` and `{ collected: 3, commented: 0 }`:
 * `{ collected: 5, commented: 1, … }`; for none, every count 0.
 */
export function sumDayCounts(engagementDays: readonly EngagementDay[]): DayCounts {
	return {
		collected: sumBy(engagementDays, (engagementDay) => engagementDay.collected),
		proposed: sumBy(engagementDays, (engagementDay) => engagementDay.proposed),
		commented: sumBy(engagementDays, (engagementDay) => engagementDay.commented),
		engaged: sumBy(engagementDays, (engagementDay) => engagementDay.engaged),
		scheduled: sumBy(engagementDays, (engagementDay) => engagementDay.scheduled),
		skipped: sumBy(engagementDays, (engagementDay) => engagementDay.skipped),
		toReview: sumBy(engagementDays, (engagementDay) => engagementDay.toReview),
		writing: sumBy(engagementDays, (engagementDay) => engagementDay.writing),
		failed: sumBy(engagementDays, (engagementDay) => engagementDay.failed),
	};
}

/**
 * In the shape of what comes: the two donuts side by side, the funnel, the growth chart, the
 * stage flow, then today's tiles and the month's chart.
 */
function BodySkeleton() {
	return (
		<>
			<div className="grid gap-4 lg:grid-cols-2">
				<Skeleton className="h-72 w-full rounded-md" label="Loading the analytics" />
				<Skeleton className="h-72 w-full rounded-md" />
			</div>
			<Skeleton className="h-64 w-full rounded-md" />
			<Skeleton className="h-80 w-full rounded-md" />
			<Skeleton className="h-80 w-full rounded-md" />
			<Skeleton className="h-36 w-full rounded-md" />
			<Skeleton className="h-80 w-full rounded-md" />
		</>
	);
}
