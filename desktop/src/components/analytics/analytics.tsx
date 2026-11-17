import { Chart, Page, type Series, Skeleton } from "@xsocial/ui";

import { type Analytics as AnalyticsData, api, type EngagementDay } from "@/api";
import type { Topic } from "@/changes";
import { Leads } from "@/components/analytics/leads";
import { rate, Section, type TileData, Tiles } from "@/components/analytics/section";
import { Unavailable } from "@/components/common/unavailable";
import { calendarDay, count } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// How far back the screen looks.
const DAYS = 30;

/**
 * What the analytics hold: the leads on the list, added and removed ("leads"); the activities
 * collected each day and the responses to the user's comments ("activities"); what became of
 * their proposals ("proposals"), scheduled ("schedules") or done on LinkedIn ("engagements"); and
 * the leads' tiers, as the runs check them ("runs").
 */
const ANALYTICS_TOPICS: readonly Topic[] = [
	"leads",
	"activities",
	"proposals",
	"schedules",
	"engagements",
	"runs",
];

// The Analytics screen: how the list of leads is doing (`Leads`), then what comes of what the
// runs collect: today's numbers, then the last 30 days, day by day. Each day counts the
// activities collected that day and what became of their proposals so far
// (src-tauri/src/analytics.rs), so a day keeps moving while its proposals wait for review. Read
// again as what it counts changes (`ANALYTICS_TOPICS`).
export function Analytics() {
	const [analytics] = useCommand(() => api.analytics(DAYS), "", { topics: ANALYTICS_TOPICS });
	return (
		<Page>
			<Body analytics={analytics} />
		</Page>
	);
}

function Body({ analytics }: { analytics: Loaded<AnalyticsData> }) {
	if (analytics.state === "loading") return <BodySkeleton />;
	if (analytics.state === "failed") return <Unavailable what="the analytics" />;
	const days = analytics.data.days;
	return (
		<>
			<Leads leads={analytics.data.leads} tiers={analytics.data.tiers} days={DAYS} />
			<Today today={days.at(-1)} />
			<Month days={days} />
		</>
	);
}

// Today's numbers as tiles: what was collected, how much of it got a proposal, and what became
// of those so far.
function Today({ today }: { today: EngagementDay | undefined }) {
	if (today === undefined) return null;
	return (
		<Section title="Today" help="What was collected today, and what became of it so far.">
			<DayTiles day={today} />
		</Section>
	);
}

// The last 30 days: the totals, then a chart of what was collected each day against how much of
// it was commented on and skipped.
function Month({ days }: { days: EngagementDay[] }) {
	const sum = total(days);
	return (
		<Section
			title={`Last ${DAYS} days`}
			help="Each day: what was collected, and what became of its proposals so far."
		>
			<DayTiles day={sum} />
			<Chart
				label={`Activities collected a day over the last ${DAYS} days, against those commented on and skipped`}
				labels={days.map((day) => calendarDay(day.date))}
				series={series(days)}
				format={count}
			/>
		</Section>
	);
}

// The three lines: what was collected (the subject) and the two outcomes that matter, commented
// on and skipped. No line for the proposals: one is made for every activity collected, so it
// would lie on the collected one.
function series(days: EngagementDay[]): Series[] {
	return [
		{ name: "Collected", values: days.map((day) => day.collected), style: "area", tone: "link" },
		{ name: "Commented", values: days.map((day) => day.commented), style: "line", tone: "warning" },
		{ name: "Skipped", values: days.map((day) => day.skipped), style: "line", tone: "error" },
	];
}

// A day's (or a total's) numbers as a row of tiles: what was collected, then what became of it,
// each outcome with its share of the proposals. No tile for the proposals themselves: one is
// made for every activity collected, so it would repeat the first.
//
//   Collected   Commented     Reacted or reposted   Scheduled     Skipped       To review
//   10          3             2                     1             3             1
//               30% of them   20% of them           10% of them   30% of them   10% of them
function DayTiles({ day }: { day: Counts }) {
	const tiles: TileData[] = [
		{ label: "Collected", value: day.collected, share: null },
		{ label: "Commented", value: day.commented, share: ofThem(day.commented, day.proposed) },
		{ label: "Reacted or reposted", value: day.engaged, share: ofThem(day.engaged, day.proposed) },
		{ label: "Scheduled", value: day.scheduled, share: ofThem(day.scheduled, day.proposed) },
		{ label: "Skipped", value: day.skipped, share: ofThem(day.skipped, day.proposed) },
		{ label: "To review", value: day.toReview, share: ofThem(day.toReview, day.proposed) },
	];
	return <Tiles tiles={tiles} />;
}

// An outcome's share of the proposals, as its tile says it: 3 of 10 → "30% of them"; null
// without proposals.
function ofThem(part: number, whole: number): string | null {
	const share = rate(part, whole);
	if (share === null) return null;
	return `${share} of them`;
}

// A day's counts, without its date: what the tiles show, for one day or several added up.
type Counts = Omit<EngagementDay, "date">;

// The days added up: every count summed.
//
// For days of `{ collected: 2, commented: 1 }` and `{ collected: 3, commented: 0 }`:
// `{ collected: 5, commented: 1, … }`; for none, every count 0.
export function total(days: EngagementDay[]): Counts {
	const empty: Counts = {
		collected: 0,
		proposed: 0,
		commented: 0,
		engaged: 0,
		scheduled: 0,
		skipped: 0,
		toReview: 0,
		writing: 0,
		failed: 0,
	};
	return days.reduce(
		(sum, day) => ({
			collected: sum.collected + day.collected,
			proposed: sum.proposed + day.proposed,
			commented: sum.commented + day.commented,
			engaged: sum.engaged + day.engaged,
			scheduled: sum.scheduled + day.scheduled,
			skipped: sum.skipped + day.skipped,
			toReview: sum.toReview + day.toReview,
			writing: sum.writing + day.writing,
			failed: sum.failed + day.failed,
		}),
		empty,
	);
}

// In the shape of what comes: the two donuts side by side, the funnel, the growth chart, then
// today's tiles and the month's chart.
function BodySkeleton() {
	return (
		<>
			<div className="grid gap-4 lg:grid-cols-2">
				<Skeleton className="h-72 w-full rounded-md" label="Loading the analytics" />
				<Skeleton className="h-72 w-full rounded-md" />
			</div>
			<Skeleton className="h-64 w-full rounded-md" />
			<Skeleton className="h-80 w-full rounded-md" />
			<Skeleton className="h-36 w-full rounded-md" />
			<Skeleton className="h-80 w-full rounded-md" />
		</>
	);
}
