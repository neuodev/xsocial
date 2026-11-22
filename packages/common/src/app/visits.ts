import { z } from "zod";

/**
 * The LinkedIn pages a member's account viewed (docs/visits.md), as the desktop app answers
 * them, to the window and through MCP to the side panel alike. Each schema mirrors a type in
 * packages/core/src/visits.rs.
 */

/** Who made a page open: Xsocial (`xsocial`) or the member, browsing (`own`). */
export const VISIT_SOURCES = ["xsocial", "own"] as const;
export type VisitSource = (typeof VISIT_SOURCES)[number];

/** Where in Xsocial a page was opened from. */
export const VISIT_ORIGINS = ["panel", "window", "agent"] as const;
export type VisitOrigin = (typeof VISIT_ORIGINS)[number];

/** What kind of LinkedIn page was viewed. Only profiles count against the limits. */
export const VISIT_KINDS = [
	"profile",
	"post",
	"company",
	"search",
	"feed",
	"messaging",
	"other",
] as const;
export type VisitKind = (typeof VISIT_KINDS)[number];

/** The member's LinkedIn subscription, in the order the settings list them. */
export const LINKEDIN_PLANS = ["free", "premium", "sales-navigator"] as const;
export type LinkedinPlan = (typeof LINKEDIN_PLANS)[number];

/** How close a count is to its limit: under 80%, from 80%, or from 100%. */
export const VISIT_LEVELS = ["calm", "near", "over"] as const;
export type VisitLevel = (typeof VISIT_LEVELS)[number];

/** A limit: the most profiles in a period before the member is warned, or null for none. */
const LimitSchema = z.int().min(1).nullable();

/** The most profiles in the last day, week and month, each a whole number from 1 or none. */
export const VisitLimitsSchema = z.strictObject({
	day: LimitSchema,
	week: LimitSchema,
	month: LimitSchema,
});
export type VisitLimits = z.infer<typeof VisitLimitsSchema>;

/** How many profiles were viewed from each source: `{ xsocial: 90, own: 44 }`. */
const SourceCountsSchema = z.strictObject({
	xsocial: z.int(),
	own: z.int(),
});
export type SourceCounts = z.infer<typeof SourceCountsSchema>;

/** How many visits of one kind and one source were made in each period. */
const VisitCountsOfKindSchema = z.strictObject({
	source: z.enum(VISIT_SOURCES),
	kind: z.enum(VISIT_KINDS),
	day: z.int(),
	week: z.int(),
	month: z.int(),
});
export type VisitCountsOfKind = z.infer<typeof VisitCountsOfKindSchema>;

/** The profiles viewed on one local date, such as "2026-11-22", from each source. */
const DayProfileCountsSchema = z.strictObject({
	date: z.string(),
	xsocial: z.int(),
	own: z.int(),
});
export type DayProfileCounts = z.infer<typeof DayProfileCountsSchema>;

/**
 * A member's visits: their plan, whether their own browsing is counted, the profiles of the last
 * day, week and month from each source, their limits, each period's level and the worst, every
 * kind's counts, and the last 30 days, oldest first.
 */
export const MemberVisitsSchema = z.strictObject({
	/** The plan they picked; null weighs them against `free`'s limits. */
	plan: z.enum(LINKEDIN_PLANS).nullable(),
	countBrowsing: z.boolean(),
	profiles: z.strictObject({
		day: SourceCountsSchema,
		week: SourceCountsSchema,
		month: SourceCountsSchema,
	}),
	limits: VisitLimitsSchema,
	levels: z.strictObject({
		day: z.enum(VISIT_LEVELS),
		week: z.enum(VISIT_LEVELS),
		month: z.enum(VISIT_LEVELS),
		worst: z.enum(VISIT_LEVELS),
	}),
	byKind: z.array(VisitCountsOfKindSchema),
	days: z.array(DayProfileCountsSchema),
});
export type MemberVisits = z.infer<typeof MemberVisitsSchema>;

/**
 * Every LinkedIn plan's limits: those in force, whether the org set them, the plan's starting
 * limits, and its daily estimate, shown beside the fields.
 */
export const PlanLimitsListSchema = z.strictObject({
	plans: z.array(
		z.strictObject({
			plan: z.enum(LINKEDIN_PLANS),
			limits: VisitLimitsSchema,
			isSet: z.boolean(),
			start: VisitLimitsSchema,
			estimatePerDay: z.int(),
		}),
	),
});
export type PlanLimitsList = z.infer<typeof PlanLimitsListSchema>;
