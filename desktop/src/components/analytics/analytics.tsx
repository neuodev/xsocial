import { Chart, Page, type Series, Skeleton } from "@xsocial/ui";
import type { ReactNode } from "react";

import { type Analytics as AnalyticsData, api, type EngagementDay } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { calendarDay, count } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// How far back the screen looks.
const DAYS = 30;

// The Analytics screen: what comes of what the runs collect. Today's numbers first, then the
// last 30 days, day by day. Each day counts the activities collected that day and what became of
// their proposals so far (src-tauri/src/analytics.rs), so a day keeps moving while its proposals
// wait for review. Read again whenever the app says something changed.
export function Analytics() {
	const [analytics] = useCommand(() => api.analytics(DAYS));
	return (
		<Page eyebrow="What comes of what is collected" title="Analytics">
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
			<Today today={days.at(-1)} />
			<Month days={days} />
		</>
	);
}

// A titled card, as the other screens' sections.
function Section({ title, help, children }: { title: string; help: string; children: ReactNode }) {
	return (
		<section className="flex flex-col gap-4 rounded-md border border-hairline bg-canvas-elevated p-5">
			<div>
				<h2 className="text-label-sm text-ink">{title}</h2>
				<p className="text-body-sm text-mute">{help}</p>
			</div>
			{children}
		</section>
	);
}

// Today's numbers as tiles: what was collected, how much of it got a proposal, and what became
// of those so far.
function Today({ today }: { today: EngagementDay | undefined }) {
	if (today === undefined) return null;
	return (
		<Section title="Today" help="What was collected today, and what became of it so far.">
			<Tiles day={today} />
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
			<Tiles day={sum} />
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
function Tiles({ day }: { day: Counts }) {
	const tiles: TileData[] = [
		{ label: "Collected", value: day.collected, share: null },
		{ label: "Commented", value: day.commented, share: rate(day.commented, day.proposed) },
		{ label: "Reacted or reposted", value: day.engaged, share: rate(day.engaged, day.proposed) },
		{ label: "Scheduled", value: day.scheduled, share: rate(day.scheduled, day.proposed) },
		{ label: "Skipped", value: day.skipped, share: rate(day.skipped, day.proposed) },
		{ label: "To review", value: day.toReview, share: rate(day.toReview, day.proposed) },
	];
	return (
		<dl className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-6">
			{tiles.map((tile) => (
				<Tile key={tile.label} tile={tile} />
			))}
		</dl>
	);
}

type TileData = { label: string; value: number; share: string | null };

function Tile({ tile }: { tile: TileData }) {
	return (
		<div className="flex flex-col gap-1 rounded-sm bg-hairline-soft p-3">
			<dt className="text-body-sm text-mute">{tile.label}</dt>
			<dd className="text-heading-md text-ink tabular-nums">{count(tile.value)}</dd>
			<Share share={tile.share} />
		</div>
	);
}

function Share({ share }: { share: string | null }) {
	if (share === null) return null;
	return <dd className="text-body-sm text-faint">{share} of them</dd>;
}

// A part's share of a whole, as a whole percent; null without a whole to share.
//
// | part, whole | share   |
// | ----------- | ------- |
// | 3, 10       | `"30%"` |
// | 1, 3        | `"33%"` |
// | 0, 10       | `"0%"`  |
// | 0, 0        | null    |
export function rate(part: number, whole: number): string | null {
	if (whole === 0) return null;
	return `${Math.round((part / whole) * 100)}%`;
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

function BodySkeleton() {
	return (
		<>
			<Skeleton className="h-36 w-full rounded-md" label="Loading the analytics" />
			<Skeleton className="h-80 w-full rounded-md" />
		</>
	);
}
