import type {
	LinkedinPlan,
	MemberVisits,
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
 * Chooses the line under the breakdown, or none:
 *
 * - Near or over a limit, the warning, saying for how long to view fewer, by the shortest period
 *   near or over: the day's "until tomorrow", the week's "for a few days", the month's "for a few
 *   weeks".
 * - With the member's own browsing not counted, that it isn't, so the number is never mistaken
 *   for the whole.
 *
 * Both, when both hold, the warning first.
 *
 *     day near                     → "LinkedIn may warn you: view fewer profiles until tomorrow."
 *     all calm, browsing counted   → null
 *     all calm, browsing off       → "Your own browsing isn't counted."
 */
export function chooseHint(visits: MemberVisits): string | null {
	const lines = [findWarning(visits), findBrowsingNote(visits)].filter(
		(line): line is string => line !== null,
	);
	if (lines.length === 0) return null;
	return lines.join(" ");
}

/** Finds the warning for the shortest period near or over its limit; null when all are calm. */
function findWarning(visits: MemberVisits): string | null {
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

/** Notes that the member's own browsing isn't counted, when it isn't; null when it is. */
function findBrowsingNote(visits: MemberVisits): string | null {
	if (visits.countBrowsing) return null;
	return "Your own browsing isn't counted.";
}

/**
 * Lists the breakdown's lines: what Xsocial viewed today, then what the member did, while their
 * browsing is counted.
 *
 *     ["Xsocial: 62 profiles, 30 posts", "You: 44 profiles, 12 searches"]
 */
export function listBreakdown(visits: MemberVisits): string[] {
	const xsocialLine = `Xsocial: ${describeKinds(visits.byKind, "xsocial")}`;
	if (!visits.countBrowsing) return [xsocialLine];
	return [xsocialLine, `You: ${describeKinds(visits.byKind, "own")}`];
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
