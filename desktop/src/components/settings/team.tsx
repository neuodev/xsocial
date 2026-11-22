import type { MemberVisits } from "@xsocial/common";
import { Meter, Skeleton } from "@xsocial/ui";

import { api, type Member } from "@/api";
import { MemberAvatar } from "@/components/org/avatar";
import { useDirectory } from "@/components/org/directory";
import { Group } from "@/components/settings/card";
import {
	describeAgainstLimit,
	describeSources,
	NAME_BY_PLAN,
	sumSources,
} from "@/components/settings/profiles";
import { type Loaded, useCommand } from "@/hooks/command";

/**
 * For an admin, Settings → LinkedIn health's members (docs/visits.md §6): a row per member of
 * the org with their plan and their profiles today, the week and the month against its limits,
 * Xsocial's and their own. Counts only: an admin never sees the pages a member viewed.
 *
 *     Members
 *     ╭──────────────────────────────────────────────────────────────╮
 *     │ (JD) Jane Doe        ◔ 134 / 200 today    612 / 1,000 week   │
 *     │      Premium         90 Xsocial · 44 their own               │
 *     ╰──────────────────────────────────────────────────────────────╯
 */
export function TeamViews() {
	const members = useDirectory();
	return (
		<Group
			title="Members"
			help="What each member's LinkedIn account viewed, against their plan's limits. Only the counts: never the pages."
		>
			{members.map((member) => (
				<MemberRow key={member.userId} member={member} />
			))}
		</Group>
	);
}

/** One member's row: who they are and their plan, then their counts once loaded. */
function MemberRow({ member }: { member: Member }) {
	const [memberVisits] = useCommand(() => api.memberVisits(member.userId), member.userId, {
		topics: ["visits", "members"],
	});
	return (
		<div className="flex min-h-15 items-center gap-3 py-3">
			<MemberAvatar member={member} size="sm" />
			<div className="flex min-w-0 flex-1 flex-col gap-0.5">
				<p className="truncate text-label-sm text-ink">{member.name}</p>
				<MemberPlan memberVisits={memberVisits} />
			</div>
			<MemberCounts memberVisits={memberVisits} />
		</div>
	);
}

/** The member's plan under their name, "Not set" before they picked one; nothing until loaded. */
function MemberPlan({ memberVisits }: { memberVisits: Loaded<MemberVisits> }) {
	if (memberVisits.state !== "ready") return null;
	const plan = memberVisits.data.plan;
	const planName = plan === null ? "Plan not set" : NAME_BY_PLAN[plan];
	return <p className="text-body-sm text-mute">{planName}</p>;
}

/**
 * The member's counts, at the row's end: today's ring and count against its limit, with the
 * week's, over how many were Xsocial's and their own today. A skeleton while loading, a quiet
 * note when they couldn't load.
 */
function MemberCounts({ memberVisits }: { memberVisits: Loaded<MemberVisits> }) {
	if (memberVisits.state === "loading") {
		return <Skeleton className="h-8 w-48" label="Loading their profile views" />;
	}
	if (memberVisits.state === "failed") {
		return <p className="text-body-sm text-mute">Couldn't load their counts</p>;
	}
	const visits = memberVisits.data;
	const today = visits.profiles.day;
	const todayText = `${describeAgainstLimit({ count: sumSources(today), limit: visits.limits.day })} today`;
	const weekText = `${describeAgainstLimit({ count: sumSources(visits.profiles.week), limit: visits.limits.week })} week`;
	return (
		<div className="flex shrink-0 flex-col items-end gap-0.5 tabular-nums">
			<div className="flex items-center gap-2 text-body-md text-ink">
				<Meter
					counts={{ xsocial: today.xsocial, own: today.own, limit: visits.limits.day }}
					level={visits.levels.worst}
					label={`${todayText}, ${weekText}`}
				/>
				{todayText}
				<span className="text-mute">· {weekText}</span>
			</div>
			<p className="text-body-sm text-mute">{describeSources(today, "their own")}</p>
		</div>
	);
}
