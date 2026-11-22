import {
	LINKEDIN_PLANS,
	type LinkedinPlan,
	type MemberVisits,
	type SourceCounts,
	type VisitLevel,
} from "@xsocial/common";
import { Bars, type Column, type Limit, Menu, Meter } from "@xsocial/ui";
import { cva } from "class-variance-authority";

import { type AccountStanding, api } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { orgOf } from "@/components/org/org";
import { Block, Group, Row } from "@/components/settings/card";
import {
	describeAgainstLimit,
	describeSources,
	formatChartDay,
	NAME_BY_PLAN,
	sumSources,
} from "@/components/settings/profiles";
import { TeamViews } from "@/components/settings/team";
import { count } from "@/format";
import { useSaved } from "@/hooks/optimistic/saved";

/**
 * Settings → LinkedIn health (docs/visits.md §6): how many profiles the member's LinkedIn
 * account viewed, Xsocial's opens and their own browsing, against the limits the org set for
 * their LinkedIn plan, which LinkedIn may warn or restrict an account past.
 *
 *     Your account
 *     ╭──────────────────────────────────────────────────────────────╮
 *     │ LinkedIn plan                                   (Premium ⌄)  │
 *     │ ◔ Today          ◔ This week          ◔ This month           │
 *     │ 134 / 200        612 / 1,000          2,140 / 3,400          │
 *     │ Last 30 days                       ■ Xsocial ■ Yours ‒ Limit │
 *     │ ▂▃▅▂▁▆█▃…                                                    │
 *     ╰──────────────────────────────────────────────────────────────╯
 *
 * The limits are fixed by plan (core's `compute_plan_limits`): no one sets them. For an admin,
 * under it, every member's counts (team.tsx).
 */
export function LinkedinHealth({
	visits,
	account,
	onChanged,
}: {
	/** The member's visits, from the status; null when the app couldn't read them. */
	visits: MemberVisits | null;
	/** Who is signed in, for whether they are an admin. */
	account: AccountStanding;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	const isAdmin = orgOf(account)?.role === "admin";
	return (
		<>
			<YourAccount visits={visits} onChanged={onChanged} />
			<AdminGroups isAdmin={isAdmin} />
		</>
	);
}

/** Every member's counts, for an admin; nothing for a member. */
function AdminGroups({ isAdmin }: { isAdmin: boolean }) {
	if (!isAdmin) return null;
	return <TeamViews />;
}

/** The member's own: their plan, their counts and their 30 days. */
function YourAccount({
	visits,
	onChanged,
}: {
	visits: MemberVisits | null;
	onChanged: () => Promise<void>;
}) {
	const help =
		"LinkedIn may warn or restrict an account that views too many profiles. Xsocial counts every profile your account viewed, what it opened for you and your own browsing alike, against the limits your org set for your plan.";
	if (visits === null) {
		return (
			<Group title="Your account" help={help}>
				<Unavailable what="your profile views" />
			</Group>
		);
	}
	return (
		<Group title="Your account" help={help}>
			<PlanRow plan={visits.plan} onChanged={onChanged} />
			<Block label="Profiles viewed">
				<PeriodTiles visits={visits} />
			</Block>
			<Block label="Last 30 days" help="Profiles viewed each day, by who opened them.">
				<DaysChart visits={visits} />
			</Block>
		</Group>
	);
}

/** What the plan select shows while the member hasn't picked a plan: no option has it. */
const NO_PLAN = "none";

/** The plan select's options, in the settings' order. */
const PLAN_OPTIONS = LINKEDIN_PLANS.map((plan) => ({ value: plan, label: NAME_BY_PLAN[plan] }));

/**
 * The member's LinkedIn plan, which decides their limits; "Not set" weighs them as Free. A plan
 * picked shows at once (saved.ts).
 */
function PlanRow({
	plan,
	onChanged,
}: {
	plan: LinkedinPlan | null;
	onChanged: () => Promise<void>;
}) {
	const [shownPlan, changePlan] = useSaved({
		saved: plan,
		save: api.setLinkedinPlan,
		reload: onChanged,
	});

	/** Saves the plan picked, as one of the plans; the select offers no other. */
	function pickPlan(picked: string) {
		const found = LINKEDIN_PLANS.find((option) => option === picked);
		if (found !== undefined) changePlan(found);
	}

	return (
		<Row
			label="LinkedIn plan"
			help="The plan your LinkedIn account is on. Weighed as Free until you pick one."
		>
			<Menu
				aria-label="LinkedIn plan"
				value={shownPlan ?? NO_PLAN}
				options={PLAN_OPTIONS}
				placeholder="Not set"
				onChange={pickPlan}
			/>
		</Row>
	);
}

/** The three periods the tiles show, in order, with their titles. */
const PERIOD_TILES = [
	{ period: "day", title: "Today" },
	{ period: "week", title: "This week" },
	{ period: "month", title: "This month" },
] as const;

/** Today's, this week's and this month's profiles, side by side. */
function PeriodTiles({ visits }: { visits: MemberVisits }) {
	return (
		<div className="grid grid-cols-3 gap-3">
			{PERIOD_TILES.map((tile) => (
				<PeriodTile
					key={tile.period}
					title={tile.title}
					profiles={visits.profiles[tile.period]}
					weighing={{
						limit: visits.limits[tile.period],
						level: visits.levels[tile.period],
					}}
				/>
			))}
		</div>
	);
}

/**
 * A count's colour by its level: ink while calm, the warning's deep amber near the limit (its
 * light hue, the ring's, can't be read as text), danger over it.
 */
const levelText = cva("text-heading-md tabular-nums", {
	variants: {
		level: { calm: "text-ink", near: "text-warning-deep", over: "text-danger" },
	},
});

/**
 * One period's profiles, Linear's stat: its ring and title, the count against its limit, then
 * how many were Xsocial's and the member's own, quieter.
 *
 *     ◔ Today
 *     134 / 200
 *     90 Xsocial · 44 yours
 */
function PeriodTile({
	title,
	profiles,
	weighing,
}: {
	title: string;
	profiles: SourceCounts;
	/** The period's limit and level. */
	weighing: { limit: number | null; level: VisitLevel };
}) {
	const viewed = describeAgainstLimit({ count: sumSources(profiles), limit: weighing.limit });
	return (
		<div className="flex flex-col gap-1 rounded-md border border-hairline px-3 py-2.5">
			<div className="flex items-center gap-1.5 text-body-sm text-mute">
				<Meter
					counts={{ xsocial: profiles.xsocial, own: profiles.own, limit: weighing.limit }}
					level={weighing.level}
					label={`${viewed} profiles ${title.toLowerCase()}`}
				/>
				{title}
			</div>
			<p className={levelText({ level: weighing.level })}>{viewed}</p>
			<p className="text-body-sm text-mute tabular-nums">{describeSources(profiles, "yours")}</p>
		</div>
	);
}

/**
 * The last 30 days' profiles, a column a day, Xsocial's under the member's own, with the daily
 * limit as a dashed line across.
 */
function DaysChart({ visits }: { visits: MemberVisits }) {
	const labels = visits.days.map((day) => formatChartDay(day.date));
	const xsocialColumn: Column = {
		name: "Xsocial",
		values: visits.days.map((day) => day.xsocial),
		tone: "link",
	};
	const ownColumn: Column = {
		name: "Yours",
		values: visits.days.map((day) => day.own),
		tone: "mute",
	};
	return (
		<Bars
			labels={labels}
			columns={[xsocialColumn, ownColumn]}
			limit={buildDayLimit(visits.limits.day)}
			format={count}
			label="Profiles viewed each day, the last 30 days"
		/>
	);
}

/** The chart's daily limit line, or none with no daily limit. */
function buildDayLimit(day: number | null): Limit | undefined {
	if (day === null) return undefined;
	return { name: "Daily limit", value: day, tone: "warning" };
}
