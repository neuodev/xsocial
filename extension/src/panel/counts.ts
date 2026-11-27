import type {
	LinkedinPlan,
	MemberVisits,
	PartCounts,
	PartCountsByPeriod,
	VisitCountsOfKind,
	VisitKind,
	VisitSource,
} from "@xsocial/common";
import { filter, map, pipe, sortBy } from "remeda";

/**
 * What the panel's visits strip says (visits.tsx, docs/visits.md §6): the member's profiles
 * against their limits, the breakdown its hover shows, and the warning near a limit, each worked
 * out here from the app's answer (`MemberVisits`), apart from React so it is tested alone.
 */

/** Each LinkedIn plan's name, as the plan question offers it. */
export const NAME_BY_PLAN: Record<LinkedinPlan, string> = {
	free: "Free",
	premium: "Premium",
	"sales-navigator": "Sales Navigator",
};

/** What a page of each kind is called in the breakdown: one, then many. */
const NOUNS_BY_KIND: Record<VisitKind, { one: string; many: string }> = {
	profile: { one: "profile", many: "profiles" },
	post: { one: "post", many: "posts" },
	company: { one: "company page", many: "company pages" },
	search: { one: "search", many: "searches" },
	feed: { one: "feed view", many: "feed views" },
	messaging: { one: "inbox view", many: "inbox views" },
	other: { one: "other page", many: "other pages" },
};

/** Writes a count with its thousands grouped: 2140 → "2,140". */
export function formatCount(count: number): string {
	return count.toLocaleString("en-US");
}

/**
 * Writes a count against its limit, or alone when there is none.
 *
 *     { count: 134, limit: 200 }   → "134 / 200"
 *     { count: 2140, limit: 3400 } → "2,140 / 3,400"
 *     { count: 134, limit: null }  → "134"
 */
export function describeAgainstLimit(counted: { count: number; limit: number | null }): string {
	if (counted.limit === null) return formatCount(counted.count);
	return `${formatCount(counted.count)} / ${formatCount(counted.limit)}`;
}

/**
 * Describes what one source viewed today, kind by kind, the most first; pages of a kind not
 * viewed today are left out, and "nothing yet" stands for none at all.
 *
 *     xsocial: 62 profiles, 1 post today       → "62 profiles, 1 post"
 *     own: 44 profiles, 12 searches, 80 other  → "80 other pages, 44 profiles, 12 searches"
 *     nothing today                            → "nothing yet"
 */
export function describeKinds(byKind: VisitCountsOfKind[], source: VisitSource): string {
	const parts = pipe(
		byKind,
		filter((kindCounts) => kindCounts.source === source && kindCounts.day > 0),
		sortBy([(kindCounts) => kindCounts.day, "desc"]),
		map((kindCounts) => describeKindCount(kindCounts.kind, kindCounts.day)),
	);
	if (parts.length === 0) return "nothing yet";
	return parts.join(", ");
}

/** Writes how many pages of `kind` were viewed: (profile, 1) → "1 profile", (search, 12) → "12 searches". */
function describeKindCount(kind: VisitKind, count: number): string {
	const nouns = NOUNS_BY_KIND[kind];
	return `${formatCount(count)} ${count === 1 ? nouns.one : nouns.many}`;
}

/**
 * Chooses the warning under the breakdown, near or over a limit, saying for how long to view
 * fewer, by the shortest period near or over: the day's "until tomorrow", the week's "for a few
 * days", the month's "for a few weeks"; null while all are calm.
 *
 *     day near, week over → "LinkedIn may warn you: view fewer profiles until tomorrow."
 *     all calm            → null
 */
export function chooseHint(visits: MemberVisits): string | null {
	if (visits.levels.day !== "calm") {
		return "LinkedIn may warn you: view fewer profiles until tomorrow.";
	}
	if (visits.levels.week !== "calm") {
		return "LinkedIn may warn you: view fewer profiles for a few days.";
	}
	if (visits.levels.month !== "calm") {
		return "LinkedIn may warn you: view fewer profiles for a few weeks.";
	}
	return null;
}

/**
 * Lists the breakdown's lines: what Xsocial viewed today, then what the member did.
 *
 *     ["Xsocial: 62 profiles, 30 posts", "You: 44 profiles, 12 searches"]
 */
export function listBreakdown(visits: MemberVisits): string[] {
	return [
		`Xsocial: ${describeKinds(visits.byKind, "xsocial")}`,
		`You: ${describeKinds(visits.byKind, "own")}`,
	];
}

/**
 * Lists the week's and the month's profiles against their limits, for the hover of today's,
 * which the strip no longer shows beside it.
 *
 *     ["Last 7 days: 612 / 1,000 profiles", "Last 30 days: 2,140 / 3,400 profiles"]
 */
export function listPeriodTotals(visits: MemberVisits): string[] {
	const describePeriod = (period: "week" | "month") => {
		const profiles = visits.profiles[period];
		const counted = { count: profiles.xsocial + profiles.own, limit: visits.limits[period] };
		return `${describeAgainstLimit(counted)} profiles`;
	};
	return [`Last 7 days: ${describePeriod("week")}`, `Last 30 days: ${describePeriod("month")}`];
}

/** What a comment and a reaction are called in the strip: one, then many. */
const NOUNS_BY_PART: Record<keyof PartCounts, { one: string; many: string }> = {
	comments: { one: "comment", many: "comments" },
	reactions: { one: "reaction", many: "reactions" },
};

/**
 * Describes how many comments or reactions were made, their thousands grouped.
 *
 *     ("comments", 1) → "1 comment"     ("reactions", 1240) → "1,240 reactions"
 */
export function describePartCount(part: keyof PartCounts, count: number): string {
	const nouns = NOUNS_BY_PART[part];
	return `${formatCount(count)} ${count === 1 ? nouns.one : nouns.many}`;
}

/**
 * Lists what the engagement row's hover says: each period's comments and reactions.
 *
 *     ["Last 24 hours: 4 comments, 12 reactions", "Last 7 days: 18 comments, 60 reactions",
 *      "Last 30 days: 41 comments, 130 reactions"]
 */
export function listEngagementBreakdown(engagements: PartCountsByPeriod): string[] {
	const describeParts = (parts: PartCounts) =>
		`${describePartCount("comments", parts.comments)}, ${describePartCount("reactions", parts.reactions)}`;
	return [
		`Last 24 hours: ${describeParts(engagements.day)}`,
		`Last 7 days: ${describeParts(engagements.week)}`,
		`Last 30 days: ${describeParts(engagements.month)}`,
	];
}

/**
 * Adds the profiles the panel just opened, not counted by the app yet, to Xsocial's profiles of
 * the day, week and month, so the strip shows them at once. The levels stay the app's until its
 * next read.
 *
 *     Xsocial's 90 today, 2 pending → 92
 */
export function addPendingOpens(visits: MemberVisits, pendingOpens: number): MemberVisits {
	if (pendingOpens === 0) return visits;
	const profiles = visits.profiles;
	return {
		...visits,
		profiles: {
			day: { ...profiles.day, xsocial: profiles.day.xsocial + pendingOpens },
			week: { ...profiles.week, xsocial: profiles.week.xsocial + pendingOpens },
			month: { ...profiles.month, xsocial: profiles.month.xsocial + pendingOpens },
		},
	};
}

/**
 * Decides whether the account is at or over the day's limit, with the profiles the panel just
 * opened: one more profile would go past it. Never with no daily limit.
 *
 *     134 + 0 of 200 → false;  199 + 1 of 200 → true;  any of none → false
 */
export function isOverDayLimit(visits: MemberVisits, pendingOpens: number): boolean {
	if (visits.limits.day === null) return false;
	const today = visits.profiles.day;
	return today.xsocial + today.own + pendingOpens >= visits.limits.day;
}

/**
 * Describes where the account stands against the day's limit, for the confirm before one more
 * profile, naming the member's plan (Free while they haven't said); null with no daily limit.
 *
 *     200 of Premium's 200 → "Your account viewed 200 profiles today, reaching Premium's limit of 200. Open anyway?"
 *     201 of Premium's 200 → "Your account viewed 201 profiles today, over Premium's limit of 200. Open anyway?"
 */
export function describeOverLimit(visits: MemberVisits, pendingOpens: number): string | null {
	const limit = visits.limits.day;
	if (limit === null) return null;
	const today = visits.profiles.day;
	const viewed = today.xsocial + today.own + pendingOpens;
	const planName = NAME_BY_PLAN[visits.plan ?? "free"];
	const standing = viewed > limit ? "over" : "reaching";
	return `Your account viewed ${formatCount(viewed)} profiles today, ${standing} ${planName}'s limit of ${formatCount(limit)}. Open anyway?`;
}
