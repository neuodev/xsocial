import { Avatar, Bars, Chip, EmptyState, Page, Skeleton } from "@xsocial/ui";
import { useState } from "react";
import { z } from "zod";

import {
	api,
	type BestTime,
	type Channel,
	type Group,
	type Insights as InsightsData,
	type Ranked,
	type Week,
} from "@/api";
import type { Topic } from "@/changes";
import { Section } from "@/components/analytics/section";
import { Unavailable } from "@/components/common/unavailable";
import { TileArt } from "@/components/content/art";
import { AskAgent } from "@/components/content/ask";
import { CHANNEL_TOPICS } from "@/components/content/channels";
import { loadedChannels } from "@/components/content/drafts/channels";
import { Composer, type Opening, openSaved } from "@/components/content/drafts/composer";
import { nameOf, pictureOf } from "@/components/content/drafts/results";
import {
	bestTimeOf,
	groupName,
	type Kind,
	PERIODS,
	type Period,
	percent,
	spanOf,
} from "@/components/content/insights/labels";
import { BarActions } from "@/components/frame";
import { calendarDay, compact, count, shortDate } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useRemembered } from "@/hooks/remembered";

/**
 * What the insights change with: "publications", the posts they count (a post sent, deleted, or
 * its figures read); "content-tags", whose names "What works" groups posts by; "settings", the
 * member's time zone their weeks and best times are counted in.
 */
const INSIGHT_TOPICS: readonly Topic[] = ["publications", "content-tags", "settings"];

// Content's Insights (docs/content.md, §4.7): what the org's posts that went out in the last 30
// or 90 days say, read from Publora and computed each time it opens (api/src/insights.rs), in
// the user's time zone, the same Claude reads (get_content_insights). One open column, as
// Linear's insights read: the period's figures in a strip, then each part under a hairline,
// dense rows rather than boxes.
//
//                                                             (30 days) (90 days)  ← the bar
//   Publications │ Impressions │ Interactions │ Rate
//   2            │ 5,527       │ 152          │ 2.8%
//   ───────────────────────────────────────────────────
//   Interactions by week          the bars, from the second week on
//   Best times                    (JM) Jane Mock            Tuesdays, 9 AM · 4.1% over 3 posts
//   What works                    FORMAT                    TAG
//                                 Documents   2 posts  5.0% Hiring      4 posts  4.4%
//   Top posts                     BY INTERACTIONS           BY RATE
//
// A rate is the interactions (reactions, comments, reposts, quotes) over the impressions, of the
// posts whose impressions are counted: LinkedIn's.
export function Insights() {
	const [opened, setOpened] = useState<Opening | null>(null);
	const [period, setPeriod] = useRemembered<Period>("insights-period", PeriodSchema, 30);
	const [insights] = useCommand(
		() => api.contentInsights(spanOf(period, Date.now())),
		`insights:${period}`,
		{ topics: INSIGHT_TOPICS },
	);
	const [channels] = useCommand(api.channels, "", { topics: CHANNEL_TOPICS });
	if (opened !== null) {
		return <Composer key={opened.key} opening={opened} onBack={() => setOpened(null)} />;
	}
	return (
		<>
			<BarActions>
				<AskAgent
					hint="Ask what the figures say, and what to post next, and when."
					draft={`Looking at our posts' insights for the last ${period} days: `}
				/>
				<nav aria-label="Period" className="flex items-center gap-1">
					{PERIODS.map((days) => (
						<Chip
							key={days}
							label={`${days} days`}
							active={period === days}
							onClick={() => setPeriod(days)}
						/>
					))}
				</nav>
			</BarActions>
			<Page>
				<Body
					insights={insights}
					period={period}
					channels={loadedChannels(channels)}
					onOpen={(id) => setOpened(openSaved(id))}
				/>
			</Page>
		</>
	);
}

const PeriodSchema = z.union([z.literal(30), z.literal(90)]);

function Body({
	insights,
	period,
	channels,
	onOpen,
}: {
	insights: Loaded<InsightsData>;
	period: Period;
	channels: Channel[];
	onOpen: (id: string) => void;
}) {
	if (insights.state === "loading") return <BodySkeleton />;
	if (insights.state === "failed") return <Unavailable what="the insights" />;
	const data = insights.data;
	if (data.publications === 0) return <Empty period={period} />;
	return (
		<div className="flex flex-col">
			<Figures insights={data} />
			<ByWeek weeks={data.weeks} />
			<BestTimes times={data.bestTimes} channels={channels} />
			<WhatWorks insights={data} />
			<Top insights={data} onOpen={onOpen} />
		</div>
	);
}

// The period's figures in one strip, each under its name, apart by hairlines; the hairline under
// it is the next section's (`Section`'s open look draws its own top line).
//
//   Publications │ Impressions │ Interactions │ Rate
//   2            │ 5,527       │ 152          │ 2.8%
function Figures({ insights }: { insights: InsightsData }) {
	const impressions = insights.weeks.reduce((sum, week) => sum + week.impressions, 0);
	const interactions = insights.weeks.reduce((sum, week) => sum + week.interactions, 0);
	return (
		<dl className="grid grid-cols-2 pb-8 sm:grid-cols-4 sm:divide-x sm:divide-hairline">
			<Figure name="Publications" value={count(insights.publications)} />
			<Figure name="Impressions" value={count(impressions)} />
			<Figure name="Interactions" value={count(interactions)} />
			<Figure name="Rate" value={rateOf(insights.weeks)} />
		</dl>
	);
}

function Figure({ name, value }: { name: string; value: string }) {
	return (
		<div className="flex flex-col gap-1 px-6 first:ps-0">
			<dt className="text-body-sm text-mute">{name}</dt>
			<dd className="text-heading-md text-ink tabular-nums">{value}</dd>
		</div>
	);
}

// The period's rate, from its weeks': each week's rated interactions (its rate times its
// impressions) over all the impressions; "–" without impressions.
//
//   weeks of 1,200 impressions at 3.8%, 800 at 2.5% → (46 + 20) / 2,000 = 3.3%
function rateOf(weeks: Week[]): string {
	const impressions = weeks.reduce((sum, week) => sum + week.impressions, 0);
	if (impressions === 0) return "–";
	const rated = weeks.reduce((sum, week) => sum + ratedOf(week), 0);
	return percent(rated / impressions);
}

// A week's interactions on posts with impressions: its rate times its impressions; none without.
function ratedOf(week: Week): number {
	if (week.rate === null) return 0;
	return week.rate * week.impressions;
}

// Interactions each week, by its Monday, as bars; a chart of one week says nothing, so until a
// second there is a line saying when it starts.
function ByWeek({ weeks }: { weeks: Week[] }) {
	return (
		<Section
			look="open"
			title="Interactions by week"
			help="Reactions, comments, reposts and quotes on the posts that went out each week."
		>
			<WeekBars weeks={weeks} />
		</Section>
	);
}

function WeekBars({ weeks }: { weeks: Week[] }) {
	if (weeks.length < 2) {
		return (
			<p className="text-body-sm text-faint">
				The chart starts once posts go out in a second week.
			</p>
		);
	}
	return (
		<Bars
			label="Interactions each week"
			labels={weeks.map((week) => calendarDay(week.start))}
			columns={[
				{ name: "Interactions", values: weeks.map((week) => week.interactions), tone: "link" },
			]}
			format={compact}
		/>
	);
}

// Each channel's best weekday and hour, or how far it is from one.
//
//   (JM) Jane Mock                         Tuesdays, 9 AM · 4.1% over 3 posts
//   (AM) Acme Mock                    Not enough yet: 4 of 10 posts a week old
function BestTimes({ times, channels }: { times: BestTime[]; channels: Channel[] }) {
	return (
		<Section
			look="open"
			title="Best times"
			help="The weekday and hour whose posts drew the highest median rate, in your time zone."
			notes={[
				"Only posts a week old or more count: younger ones are still gathering.",
				"A time needs 3 posts, and a channel 10, to say.",
			]}
		>
			<ul className="-my-2 divide-y divide-hairline">
				{times.map((time) => (
					<BestTimeRow key={time.channel} time={time} channels={channels} />
				))}
			</ul>
		</Section>
	);
}

function BestTimeRow({ time, channels }: { time: BestTime; channels: Channel[] }) {
	const name = nameOf(time.channel, channels);
	return (
		<li className="flex h-11 items-center gap-3 text-body-md">
			<Avatar label={name} url={pictureOf(time.channel, channels)} size="sm" />
			<bdi className="min-w-0 flex-1 truncate text-ink">{name}</bdi>
			<BestTimeSaid time={time} />
		</li>
	);
}

// What the channel's best time is, in ink; how far it is from one, faint.
function BestTimeSaid({ time }: { time: BestTime }) {
	if (time.best === null) {
		return <span className="shrink-0 text-body-sm text-faint">{bestTimeOf(time)}</span>;
	}
	return <span className="shrink-0 text-body-md text-body tabular-nums">{bestTimeOf(time)}</span>;
}

// The median rate by what posts carried, their tags, their length and where they came from: four
// ranked lists, two across, the best first; a comparison with no group is left out.
function WhatWorks({ insights }: { insights: InsightsData }) {
	const works = insights.whatWorks;
	return (
		<Section
			look="open"
			title="What works"
			help="The median rate of each kind of post. Few posts make a weak sign: each says how many."
		>
			<div className="grid grid-cols-1 gap-x-10 gap-y-6 md:grid-cols-2">
				<Works kind="formats" title="Format" groups={works.formats} />
				<Works kind="tags" title="Tag" groups={works.tags} />
				<Works kind="lengths" title="Length" groups={works.lengths} />
				<Works kind="sources" title="Source" groups={works.sources} />
			</div>
		</Section>
	);
}

// One comparison, under its eyebrow: a row per group, its name, how many posts, its rate.
//
//   FORMAT
//   Documents                 2 posts    5.0%
//   Text only                 1 post     3.0%
function Works({ kind, title, groups }: { kind: Kind; title: string; groups: Group[] }) {
	if (groups.length === 0) return null;
	return (
		<div className="flex flex-col">
			<h3 className="mb-1 font-mono text-eyebrow text-mute uppercase">{title}</h3>
			<ul className="divide-y divide-hairline">
				{groups.map((group) => (
					<WorksRow key={group.key} kind={kind} group={group} />
				))}
			</ul>
		</div>
	);
}

function WorksRow({ kind, group }: { kind: Kind; group: Group }) {
	return (
		<li className="flex h-9 items-center gap-3 text-body-md">
			<span dir="auto" className="min-w-0 flex-1 truncate text-ink">
				{groupName(kind, group.key)}
			</span>
			<span className="shrink-0 text-body-sm text-faint tabular-nums">{postsOf(group.posts)}</span>
			<span className="w-14 shrink-0 text-end text-body-md text-body tabular-nums">
				{percent(group.rate)}
			</span>
		</li>
	);
}

// "1 post", "4 posts".
function postsOf(posts: number): string {
	if (posts === 1) return "1 post";
	return `${count(posts)} posts`;
}

// The best publications, by interactions and by rate, two lists across, each row opening its
// post.
function Top({ insights, onOpen }: { insights: InsightsData; onOpen: (id: string) => void }) {
	return (
		<Section
			look="open"
			title="Top posts"
			help="The publications that did best, all their channels together."
		>
			<div className="grid grid-cols-1 gap-x-10 gap-y-6 md:grid-cols-2">
				<Ranking title="By interactions" ranked={insights.top.byInteractions} onOpen={onOpen} />
				<Ranking title="By rate" ranked={insights.top.byRate} onOpen={onOpen} />
			</div>
		</Section>
	);
}

function Ranking({
	title,
	ranked,
	onOpen,
}: {
	title: string;
	ranked: Ranked[];
	onOpen: (id: string) => void;
}) {
	if (ranked.length === 0) return null;
	return (
		<div className="flex flex-col">
			<h3 className="mb-1 font-mono text-eyebrow text-mute uppercase">{title}</h3>
			<ol className="-mx-2 flex flex-col">
				{ranked.map((each) => (
					<RankedRow key={each.id} ranked={each} onOpen={() => onOpen(each.id)} />
				))}
			</ol>
		</div>
	);
}

// One of the best: its first line, when it went out, its interactions and rate.
//
//   Hiring is a team sport.        Oct 19      78 · 3.8%
function RankedRow({ ranked, onOpen }: { ranked: Ranked; onOpen: () => void }) {
	return (
		<li>
			<button
				type="button"
				onClick={onOpen}
				className="flex h-9 w-full cursor-pointer items-center gap-3 rounded-sm px-2 text-start text-body-md hover:bg-hairline-soft focus-visible:bg-hairline-soft focus-visible:outline-none"
			>
				<span dir="auto" className="min-w-0 flex-1 truncate text-ink">
					{ranked.title}
				</span>
				<span className="shrink-0 text-body-sm text-faint">{shortDate(ranked.at)}</span>
				<span className="w-20 shrink-0 text-end text-body-md text-body tabular-nums">
					{figuresOf(ranked)}
				</span>
			</button>
		</li>
	);
}

// "78 · 3.8%", or "78" without a rate.
function figuresOf(ranked: Ranked): string {
	if (ranked.rate === null) return compact(ranked.interactions);
	return `${compact(ranked.interactions)} · ${percent(ranked.rate)}`;
}

// Nothing out in the period, as Linear shows an empty screen.
function Empty({ period }: { period: Period }) {
	return (
		<EmptyState
			art={<TileArt />}
			title={`Nothing out in the last ${period} days`}
			text="Insights show here once posts go out and Publora reports how they did."
		/>
	);
}

// The strip's and a section's shape while they load.
function BodySkeleton() {
	return (
		<div className="flex flex-col gap-8">
			<span className="sr-only">Loading the insights</span>
			<div className="grid grid-cols-4 gap-6 border-hairline border-b pb-6">
				<Skeleton className="h-12" />
				<Skeleton className="h-12" />
				<Skeleton className="h-12" />
				<Skeleton className="h-12" />
			</div>
			<Skeleton className="h-48 w-full" />
			<Skeleton className="h-24 w-full" />
		</div>
	);
}
