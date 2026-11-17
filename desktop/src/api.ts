import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import {
	ActivityCardSchema,
	type ActivityId,
	ActivitySchema,
	type AdvocateId,
	AdvocateIdSchema,
	type AssetId,
	AssetIdSchema,
	type BoostPartId,
	BoostPartIdSchema,
	BriefSchema,
	type ByHand,
	CardPageSchema,
	ChatChangesSchema,
	type ChatId,
	ChatSchema,
	type ChatSince,
	ChatViewSchema,
	type CompanyId,
	CompanyPageSchema,
	CompanySchema,
	type ContentTagId,
	ContentTagSchema,
	ENGAGEMENT_PARTS,
	type Engage,
	EngagementSchema,
	FindingSchema,
	FollowedSchema,
	historySchema,
	type IdeaGroupId,
	IdeaGroupIdSchema,
	type IdeaId,
	IdeaIdSchema,
	type Importance,
	ImportanceCountsSchema,
	type InvitationId,
	InvitationIdSchema,
	type IssueId,
	IssueIdSchema,
	type IssueLabelId,
	IssueLabelIdSchema,
	type Kind,
	type LeadId,
	LeadIdSchema,
	type MemberStrategy,
	MemberStrategyDraftSchema,
	MemberStrategySchema,
	type MessageImage,
	MessageImageSchema,
	MessageSchema,
	type NoteId,
	NoteIdSchema,
	type OrgId,
	OrgIdSchema,
	PLATFORMS,
	type Platform,
	PresenceSchema,
	type ProjectId,
	ProjectIdSchema,
	ProposalCardSchema,
	type ProposalId,
	ProposalPageSchema,
	ProposalSchema,
	type ProposalStatus,
	type PubloraAccountId,
	PubloraAccountIdSchema,
	type PubloraKeyId,
	PubloraKeyIdSchema,
	REACTIONS,
	type ReferableKind,
	ReferencePageSchema,
	type RefId,
	RefIdSchema,
	type RefKind,
	RefSchema,
	type RepositoryId,
	RepositoryIdSchema,
	type RunId,
	RunIdSchema,
	type Said,
	SCHEDULE_STATUSES,
	type ScheduleId,
	SchedulePageSchema,
	type ScheduleStatus,
	type Seen,
	type SessionId,
	SessionIdSchema,
	type Strategy,
	StrategyDraftSchema,
	StrategySchema,
	type Subject,
	type SubjectTagId,
	SubjectTagIdSchema,
	SubjectTagSchema,
	safe,
	type Task,
	ToReviewSchema,
	type UploadId,
	UploadIdSchema,
	type UserId,
	UserIdSchema,
	VersionedMemberStrategySchema,
	VersionedStrategySchema,
} from "@xsocial/common";
import type { AttachmentRef, FileToSend } from "@xsocial/ui";
import { z } from "zod";

import { toast } from "@/toasts";

// The native side's commands (src-tauri/src/commands.rs), one function each. Every answer is
// parsed with a strict schema mirroring the Rust struct it comes from, so a field renamed on one
// side fails loudly here instead of rendering as undefined.
//
// The schemas the Chrome extension's panel reads too (activities, proposals, chats, refs) live in
// @xsocial/common, as MCP answers with the same JSON; they are re-exported here, so the window
// reaches everything the app answers through this one module.
export {
	type Activity,
	type ActivityCard,
	ActivitySchema,
	type ByHand,
	type Chat,
	type ChatView,
	type Choice,
	type ContentTag,
	type Engagement,
	type EngagementCounts,
	EngagementSchema,
	type EngagementSource,
	type Importance,
	KINDS,
	type Kind,
	type Media,
	type MediaCard,
	type MediaImage,
	type Message,
	PLATFORMS,
	type Platform,
	PROPOSAL_STATUSES,
	type Proposal,
	type ProposalCard,
	type ProposalStatus,
	REACTIONS,
	REF_KINDS,
	type Reaction,
	type Ref,
	type RefFile,
	type RefKind,
	type Response,
	SCHEDULE_STATUSES,
	type Schedule,
	type ScheduleCard,
	type ScheduleStatus,
	type Suggestion,
	SuggestionSchema,
	type Target,
} from "@xsocial/common";

// The engagement the user chose for an activity, as schedule_engagement takes it: shared with
// the extension's composer (@xsocial/common, engage.ts).
export type { Engage };

export const RUN_STATUSES = ["running", "succeeded", "partial", "failed"] as const;
// Past runs scraped reactions too, so a run's scrapes can still name that source.
export const SOURCES = ["posts", "comments", "reactions"] as const;
export const SCRAPE_STATUSES = ["running", "succeeded", "failed"] as const;
// How active a lead is, in the order a run checks them (src-tauri/src/priority.rs): fresh (nothing
// known yet), active (posted in the last 14 days), quiet (in the last 60) and dormant (not since).
export const TIERS = ["fresh", "active", "quiet", "dormant"] as const;

export type Tier = (typeof TIERS)[number];

// A count of leads in each tier.
const TiersSchema = z.strictObject({
	fresh: z.int().min(0),
	active: z.int().min(0),
	quiet: z.int().min(0),
	dormant: z.int().min(0),
});

// One tier of a run: the leads of it the run planned to check and those it reached before its
// budget ran out (src-tauri/src/report.rs, `Coverage`).
const TierShareSchema = z.strictObject({
	tier: z.enum(TIERS),
	planned: z.int().min(0),
	checked: z.int().min(0),
});

export type TierShare = z.infer<typeof TierShareSchema>;

// The Claude models the AI engine may answer with, and how hard it may think; mirror `Model` and
// `Effort` in src-tauri/src/models/settings.rs, Sonnet 5.5 and "high" by default.
export const MODELS = [
	"claude-sonnet-5-5",
	"claude-opus-5-5",
	"claude-fable-5-1",
	"claude-haiku-5-5",
] as const;
export type Model = (typeof MODELS)[number];
export const EFFORTS = ["low", "medium", "high", "xhigh", "max"] as const;
export type Effort = (typeof EFFORTS)[number];

export const LeadSchema = z.strictObject({
	id: LeadIdSchema,
	// The member who owns it, by user id: whose review its activities go to and whose desktop
	// writes its proposals.
	ownerId: UserIdSchema,
	linkedinUrl: z.string(),
	name: z.string().nullable(),
	// Their LinkedIn profile picture; the link expires after a few weeks, so it may not load.
	pictureUrl: z.string().nullable(),
	// What they do and where they are, as the page they were added from showed it (the Chrome
	// extension sends it): "SR HR at Estarta Solutions", "Egypt".
	headline: z.string().nullable(),
	location: z.string().nullable(),
	createdAt: z.int(),
	removedAt: z.int().nullable(),
	// When its owner archived it: off the list, out of runs and the review; null while on it.
	archivedAt: z.int().nullable(),
	// The org's lead tags it has, by id, in no order.
	tagIds: z.array(SubjectTagIdSchema),
});

export type Lead = z.infer<typeof LeadSchema>;

// One page of the leads matching a search (src-tauri/src/search.rs): `total` matching across
// every page, and the lead the `next` page starts at, to pass back, null after the last.
const LeadPageSchema = z.strictObject({
	leads: z.array(LeadSchema),
	total: z.int(),
	next: z.string().nullable(),
});

// A lead's importance within its tier (src-tauri/src/priority.rs, `Band`), by its posts of the
// last 60 days: one of high importance, one of medium and none of high, or neither.
export const BANDS = ["high", "medium", "other"] as const;

export type Band = (typeof BANDS)[number];

// Which leads the Leads screen lists: those holding every word of `search`, of a tier and a band
// of it (null for every one).
export type LeadsQuery = {
	search: string;
	tier: Tier | null;
	importance: Band | null;
	// The member whose leads alone are listed, by their user id; every member's when null.
	owner: string | null;
};

// One tier's leads, all of them and by band.
const BandCountsSchema = z.strictObject({
	all: z.int(),
	high: z.int(),
	medium: z.int(),
	other: z.int(),
});

// How many leads match a search in each tier, and in each band of the tiers that have posts to
// judge (src-tauri/src/search.rs, `Counts`): the Leads screen's tabs.
const LeadCountsSchema = z.strictObject({
	all: z.int(),
	fresh: z.int(),
	active: BandCountsSchema,
	quiet: BandCountsSchema,
	dormant: z.int(),
});

export type LeadCounts = z.infer<typeof LeadCountsSchema>;

// The way a lead's post or comment went (src-tauri/src/profile.rs, `Path`): how important it was,
// what the user did with it, and how the lead answered the user's comment; each from the most to
// the least.
export const LEVELS = ["high", "medium", "low", "unjudged"] as const;
export const MOVES = ["commented", "reacted", "nothing"] as const;
export const OUTCOMES = ["answered", "unanswered"] as const;

export type Level = (typeof LEVELS)[number];
export type Move = (typeof MOVES)[number];
export type Outcome = (typeof OUTCOMES)[number];

// A lead's profile (src-tauri/src/profile.rs).
const ProfileSchema = z.strictObject({
	lead: LeadSchema,
	// Where the lead stands in the order a run checks leads: its tier and band, its place (from 1)
	// of `of` in the next run, when its posts were last checked and when it last posted. Null off
	// the list, which no run checks.
	standing: z
		.strictObject({
			tier: z.enum(TIERS),
			band: z.enum(BANDS),
			place: z.int(),
			of: z.int(),
			checkedAt: z.int().nullable(),
			postedAt: z.int().nullable(),
		})
		.nullable(),
	// Its posts and comments collected; its activities the user engaged with, and how (reactions
	// taken back left out); the lead's own likes and replies to the user's comments, and how many
	// of those comments it answered.
	summary: z.strictObject({
		posts: z.int(),
		comments: z.int(),
		engaged: z.int(),
		yourComments: z.int(),
		yourReactions: z.int(),
		yourReposts: z.int(),
		likes: z.int(),
		replies: z.int(),
		answered: z.int(),
	}),
	// Its posts and comments by local day, from `first` (a Sunday a year back) to `today`; the days
	// with none are left out.
	calendar: z.strictObject({
		first: z.string(),
		today: z.string(),
		days: z.array(z.strictObject({ date: z.string(), posts: z.int(), comments: z.int() })),
	}),
	// Its posts and comments by the importance Claude judged them of.
	importance: z.strictObject({
		high: z.int(),
		medium: z.int(),
		low: z.int(),
		unjudged: z.int(),
	}),
	// Its posts and comments by the way each went, each with how many went it: how important
	// Claude judged it, what the user did with it (commented; else reacted, a like still standing
	// or a repost; else nothing), and, once the user commented, whether the lead liked or replied
	// to it (null otherwise).
	paths: z.array(
		z.strictObject({
			level: z.enum(LEVELS),
			you: z.enum(MOVES),
			they: z.enum(OUTCOMES).nullable(),
			activities: z.int(),
		}),
	),
	// What Apify charged for checking it, in US dollars, over how many checks.
	cost: z.strictObject({ usd: z.number(), checks: z.int() }),
});

export type Profile = z.infer<typeof ProfileSchema>;
export type Standing = NonNullable<Profile["standing"]>;
export type ProfileSummary = Profile["summary"];
export type Path = Profile["paths"][number];

// What adding did; mirrors `Added` in src-tauri/src/state.rs. `rejected` holds what was not a
// profile, `blocked` the profiles on the blocklist, which are never added; each as given.
const AddedSchema = z.strictObject({
	leads: z.array(LeadSchema),
	rejected: z.array(z.string()),
	blocked: z.array(z.string()),
});

export type Added = z.infer<typeof AddedSchema>;

const FeedPageSchema = z.strictObject({
	activities: z.array(ActivitySchema),
	next: z.string().nullable(),
});

export type FeedPage = z.infer<typeof FeedPageSchema>;

// Which activities the feed shows; null widens it. `from` is the previous page's `next`.
export type FeedQuery = {
	kind: Kind | null;
	// Only these leads' activity; every lead's when empty.
	leadIds: string[];
	// Only this level of importance, the unranked ones with medium (the feed's sub-tabs).
	importance: Importance | null;
	from: string | null;
};

export const RunSchema = z.strictObject({
	id: RunIdSchema,
	trigger: z.enum(["scheduled", "manual"]),
	slot: z.string().nullable(),
	status: z.enum(RUN_STATUSES),
	// How many leads it set out to check; those it did not reach before the day's budget was
	// spent are this less its scrapes of posts. Null for the runs before runs checked leads one by
	// one.
	planned: z.int().nullable(),
	// Those leads by tier, adding up to `planned`; null for the runs before runs recorded it.
	plannedTiers: TiersSchema.nullable(),
	startedAt: z.int(),
	// When its desktop was last heard from: its start, a report, or the hold it sends every
	// minute while it runs. Null from an API before 1.4.0.
	heardAt: z.int().nullable(),
	finishedAt: z.int().nullable(),
});

export type Run = z.infer<typeof RunSchema>;

// Where updating to the latest GitHub release stands (src-tauri/src/updates.rs): `off` in the dev
// build, `unknown` before the first check or after one failed (offline), `current` when this is
// the latest, `downloading`, `ready` or `installing` with the new version.
const UpdateSchema = z.discriminatedUnion("state", [
	z.strictObject({ state: z.literal("off") }),
	z.strictObject({ state: z.literal("unknown") }),
	z.strictObject({ state: z.literal("current") }),
	// A newer release, being downloaded in the background.
	z.strictObject({ state: z.literal("downloading"), version: z.string() }),
	// Downloaded: it installs itself when Xsocial is idle, or now from the top bar.
	z.strictObject({ state: z.literal("ready"), version: z.string() }),
	z.strictObject({ state: z.literal("installing"), version: z.string() }),
]);

export type Update = z.infer<typeof UpdateSchema>;

export type ImportanceCounts = z.infer<typeof ImportanceCountsSchema>;

// How LinkedIn's limits pace the user's account (api/src/publisher.rs, xsocial_core::limits):
// after a limit, nothing goes out until `pausedUntil` (null when not paused), the parts go
// `minGapMinutes` to `maxGapMinutes` apart (10 to 20 before any limit), and at most `mostADay`
// in 24 hours (null before any). The app eases it back on its own as parts go out cleanly.
const PaceSchema = z.strictObject({
	pausedUntil: z.int().nullable(),
	minGapMinutes: z.int(),
	maxGapMinutes: z.int(),
	mostADay: z.int().nullable(),
	strikes: z.int(),
});

export type Pace = z.infer<typeof PaceSchema>;

const StatusSchema = z.strictObject({
	running: RunSchema.nullable(),
	recent: z.array(RunSchema),
	nextRunAt: z.int().nullable(),
	// The schedule as local times of day: ["08:00", "13:00"].
	schedule: z.array(z.string()),
	// Whether the scheduled runs happen on their own; when off, only Run now collects, and
	// `nextRunAt` is null.
	autoRun: z.boolean(),
	// The saved Apify token with its middle hidden ("apify_api_4b…NoP6"); null when none is
	// saved. The token itself never reaches the window.
	apifyTokenHint: z.string().nullable(),
	launchAtLogin: z.boolean(),
	// Whether runs collect the leads' comments as well as their posts; off until turned on.
	collectComments: z.boolean(),
	// Whether the app makes things on LinkedIn through Publora (the queue, "Post now"); on until
	// turned off. Off, the user engages by hand, and approving is refused.
	scheduling: z.boolean(),
	// Whether the app gives every post its suggested reaction on its own, and reposts the ones
	// Xsocial suggests reposting, before the user approves; each paced in the queue.
	autoReact: z.boolean(),
	autoRepost: z.boolean(),
	// The most proposals of one lead that go out a day through the queue, 1 to 50; null for no
	// limit. "Post now" is not held to it.
	dailyLimit: z.int().min(1).max(50).nullable(),
	pace: PaceSchema,
	// Whether the window shows its advanced views, such as a proposal's transcript.
	advanced: z.boolean(),
	model: z.enum(MODELS),
	effort: z.enum(EFFORTS),
	// What one run may spend on Apify, in US cents: 100 for $1.00.
	runBudgetCents: z.int(),
	// The most posts a run collects of one lead, its latest: 1 to 30.
	postsPerLead: z.int().min(1).max(30),
	// The member the org's new leads go to, by user id; null for whoever adds them.
	defaultOwnerId: UserIdSchema.nullable(),
	// The saved Publora API key with its middle hidden; null when none is saved. The key itself
	// never reaches the window.
	publoraKeyHint: z.string().nullable(),
	// The saved GitHub token the agent reads the org's repositories with, its middle hidden;
	// null when none is saved. The token itself never leaves the API.
	githubTokenHint: z.string().nullable(),
	// The LinkedIn connection comments are published as, "linkedin-Tz9W5i6ZYG"; null until one
	// is chosen.
	publoraPlatform: z.string().nullable(),
	// Whether the org develops with the mocked Publora (api/src/mock.rs); null in a copy that
	// doesn't offer it, the installed app.
	mockPublora: z.boolean().nullable(),
	// How many proposals Claude is writing right now, and how many it failed to write: the
	// Writing pill's count is their sum.
	writing: z.int(),
	failedWriting: z.int(),
	// How many schedules wait in the queue or are being sent, and how many failed: the
	// Schedules tab's counts.
	queued: z.int(),
	failed: z.int(),
	// How many leads are monitored.
	leads: z.int(),
	// How many activities wait for the user's review: `total`, the Activity tab's count and To
	// review's pill's, and `byImportance`, the counts of its sub-tabs, the unranked ones with
	// medium, which add up to it. Mirrors `ToReview` in src-tauri/src/state.rs.
	toReview: ToReviewSchema,
	// The app's version, "1.1.0": desktop/package.json's, which its GitHub release is tagged with.
	version: z.string(),
	// Whether a newer release is out to install, as last checked.
	update: UpdateSchema,
});

export type Status = z.infer<typeof StatusSchema>;

// One run on the usage chart (src-tauri/src/budget.rs, `RunSpend`).
const RunSpendSchema = z.strictObject({
	runId: RunIdSchema,
	// When it started, in milliseconds.
	startedAt: z.int(),
	// What Apify charged for checking its leads, in US dollars.
	spentUsd: z.number().min(0),
});

export type RunSpend = z.infer<typeof RunSpendSchema>;

// One day of the research the agent ran on profiles (src-tauri/src/budget.rs, `ResearchDay`).
const ResearchDaySchema = z.strictObject({
	// The local date, "2026-10-11".
	date: z.string(),
	// Profiles researched that day.
	researches: z.int(),
	// Items Apify returned for them, each billed.
	returned: z.int(),
	// What Apify charged for them, in US dollars.
	costUsd: z.number(),
});

export type ResearchDay = z.infer<typeof ResearchDaySchema>;

/** One day of the companies looked up on HarvestAPI (src-tauri/src/budget.rs, `LookupDay`). */
const LookupDaySchema = z.strictObject({
	/** The local date, "2026-10-11". */
	date: z.string(),
	/** Companies looked up that day, the same one again counting again. */
	lookups: z.int(),
	/** What Apify charged for them, in US dollars. */
	costUsd: z.number(),
});

export type LookupDay = z.infer<typeof LookupDaySchema>;

/** What was spent on Apify: the runs, against their budget, the research and the look-ups. */
const UsageSchema = z.strictObject({
	/** What one run may spend, in US dollars, as set now; it covers the runs alone. */
	budgetUsd: z.number(),
	/** Each run, oldest first. */
	runs: z.array(RunSpendSchema),
	/** The research, each day, oldest first, today last. */
	research: z.array(ResearchDaySchema),
	/** The company look-ups, each day, oldest first, today last. */
	lookups: z.array(LookupDaySchema),
});

export type Usage = z.infer<typeof UsageSchema>;

// What checking a tier in full costs a run, and how much of it the run budget covers
// (src-tauri/src/coverage.rs, `TierCost`).
const TierCostSchema = z.strictObject({
	tier: z.enum(TIERS),
	// Its leads, as the latest run planned them.
	leads: z.int().min(0),
	// What one check of a lead of it costs, in US dollars, as checks cost lately.
	checkUsd: z.number().min(0),
	// What checking every lead of it and of the tiers before it costs a run.
	cumulativeUsd: z.number().min(0),
	// How many of its leads the run budget affords, once the tiers before it are paid for, and
	// their share of the tier, a whole percent rounded down; null for a tier with no leads.
	covered: z.int().min(0),
	coveredPercent: z.int().min(0).max(100).nullable(),
});

export type TierCost = z.infer<typeof TierCostSchema>;

// How far the run budget goes (src-tauri/src/coverage.rs, `BudgetCoverage`).
const CoverageSchema = z.strictObject({
	// What one run may spend, as set now.
	budgetUsd: z.number(),
	// Each run that recorded tiers, oldest first, with each tier planned against checked.
	runs: z.array(
		z.strictObject({ runId: z.string(), startedAt: z.int(), tiers: z.array(TierShareSchema) }),
	),
	// Each tier in the order runs check them; empty before any run recorded tiers.
	costs: z.array(TierCostSchema),
});

export type Coverage = z.infer<typeof CoverageSchema>;

// One day of the analytics (src-tauri/src/analytics.rs): the activities collected that local day,
// how many got a proposal, and what became of those so far. `proposed` is the sum of the
// outcomes after it.
const EngagementDaySchema = z.strictObject({
	// "2026-10-12"
	date: z.string(),
	collected: z.int(),
	proposed: z.int(),
	// Commented on (or replied to) on LinkedIn, by the app or by hand.
	commented: z.int(),
	// Reacted to or reposted, without a comment.
	engaged: z.int(),
	// Something waits to go out for it, nothing done yet.
	scheduled: z.int(),
	// Settled with nothing done on it.
	skipped: z.int(),
	toReview: z.int(),
	writing: z.int(),
	failed: z.int(),
});

export type EngagementDay = z.infer<typeof EngagementDaySchema>;

// The list of leads over the analytics' days (src-tauri/src/analytics/leads.rs), counting only the
// leads on the list now.
const LeadsAnalyticsSchema = z.strictObject({
	// Each step keeps only the leads of the one before: on the list, then of those the active ones
	// (posted or commented), then of those the ones the user engaged with (reacted, reposted or
	// commented), then of those the ones that liked or replied to the user's comment.
	funnel: z.strictObject({
		listed: z.int(),
		active: z.int(),
		engaged: z.int(),
		responded: z.int(),
	}),
	// Of the leads the user commented on, how many liked or replied to the comment.
	comments: z.strictObject({ commented: z.int(), responded: z.int() }),
	// Leads added and removed each week, Sunday to Saturday, by its Sunday ("2026-10-11"), oldest
	// first, this week so far last.
	weeks: z.array(z.strictObject({ start: z.string(), added: z.int(), removed: z.int() })),
});

export type LeadsAnalytics = z.infer<typeof LeadsAnalyticsSchema>;

// `days` oldest first, today last. `tiers`: the leads on the list now in each tier, as a run
// would order them now, the Runs screen's tiers.
const AnalyticsSchema = z.strictObject({
	days: z.array(EngagementDaySchema),
	leads: LeadsAnalyticsSchema,
	tiers: TiersSchema,
});

export type Analytics = z.infer<typeof AnalyticsSchema>;

// A LinkedIn account connected to the user's Publora account (src-tauri/src/publora.rs).
const LinkedinSchema = z.strictObject({
	platformId: z.string(),
	displayName: z.string().nullable(),
	username: z.string().nullable(),
	profileImageUrl: z.string().nullable(),
	profileUrl: z.string().nullable(),
	// "active", or "reconnect_required" when it must be reconnected on app.publora.com.
	// Publora's own value, so not kebab-case, and not narrowed to these two in case it adds more.
	connectionStatus: z.string().nullable(),
});

export type Linkedin = z.infer<typeof LinkedinSchema>;

// Whose a channel is (`Owner` in packages/core/src/channels.rs): the org's own (its page, as
// "we"), or one member's (their account, as "I": employee advocacy).
const OwnerSchema = z.discriminatedUnion("kind", [
	z.strictObject({ kind: z.literal("org") }),
	z.strictObject({ kind: z.literal("member"), memberId: z.string() }),
]);

export type Owner = z.infer<typeof OwnerSchema>;

// One of the org's channels: an account connected to its Publora on a platform we publish to,
// Publora's fields beside its platform, and whose it is, null until someone says (`Channel` in
// packages/core/src/channels.rs).
const ChannelSchema = z.strictObject({
	platform: z.enum(PLATFORMS),
	...LinkedinSchema.shape,
	owner: OwnerSchema.nullable(),
});

export type Channel = z.infer<typeof ChannelSchema>;

/**
 * One of the org's Publora keys (`PubloraKey` in src-tauri/src/models/keys.rs): never its value,
 * only its hint; whether the org's posts go out through it, how it stood at its last sync.
 */
const PubloraKeySchema = z.strictObject({
	id: PubloraKeyIdSchema,
	/** What the org calls it: "Agency". */
	name: z.string(),
	/** Its first 12 and last 4 characters, the middle hidden: "sk_pub_4bWn…P6". */
	hint: z.string(),
	/** Whether the org's posts live in its Publora: one key at most. */
	publishes: z.boolean(),
	/** `refused` when Publora refused it at its last sync: its value to be saved again. */
	status: z.enum(["working", "refused"]),
	/** When its accounts were last read from Publora; null before its first sync. */
	syncedAt: z.number().nullable(),
	createdBy: UserIdSchema,
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type PubloraKey = z.infer<typeof PubloraKeySchema>;

/** What bringing a key answers: it, and the org's keys of the same value. */
const AddedKeySchema = z.strictObject({
	key: PubloraKeySchema,
	sameAs: z.array(PubloraKeySchema),
});

export type AddedKey = z.infer<typeof AddedKeySchema>;

/** A change to a key (`KeyChange` in src-tauri/src/models/keys.rs), each part left out kept. */
export type KeyChange = { name?: string; key?: string; publishes?: true };

/**
 * One of the org's social accounts (`PubloraAccount` in src-tauri/src/models/socials.rs): once
 * per org however many keys reach it, Publora's fields, whose it is, and the keys reaching it.
 */
const PubloraAccountSchema = z.strictObject({
	id: PubloraAccountIdSchema,
	/** Publora's id: "linkedin-Tz9W5i6ZYG". */
	platformId: z.string(),
	platform: z.enum(PLATFORMS),
	name: z.string().nullable(),
	username: z.string().nullable(),
	pictureUrl: z.string().nullable(),
	profileUrl: z.string().nullable(),
	/** Publora's word, as it gives it: "active", "reconnect_required". */
	connectionStatus: z.string().nullable(),
	owner: OwnerSchema.nullable(),
	/** The keys reaching it, oldest first; none once no key does. */
	keyIds: z.array(PubloraKeyIdSchema),
	seenAt: z.number(),
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type PubloraAccount = z.infer<typeof PubloraAccountSchema>;

/**
 * One of the org's advocates (`Advocate` in src-tauri/src/models/advocates.rs): an account of
 * the org's people, chosen to engage on its posts, with what they commit to.
 */
export const AdvocateSchema = z.strictObject({
	id: AdvocateIdSchema,
	/** The account they engage as. */
	accountId: PubloraAccountIdSchema,
	/** What they commit to on each of the org's posts; one at least. */
	reacts: z.boolean(),
	comments: z.boolean(),
	reposts: z.boolean(),
	/** Who they are and how they write, for their comments; null when nobody said. */
	about: z.string().nullable(),
	/** When they were paused (on leave); null while active. */
	pausedAt: z.number().nullable(),
	createdBy: UserIdSchema,
	updatedBy: UserIdSchema,
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type Advocate = z.infer<typeof AdvocateSchema>;

/** A boost part's fields beside what it sends (`BoostPart` in src-tauri/src/models/boosts.rs). */
const boostPartFields = {
	id: BoostPartIdSchema,
	/** The advocate whose account sends it. */
	advocateId: AdvocateIdSchema,
	/** The publication and the channel whose post it engages on: "linkedin-jane". */
	publicationId: z.string(),
	channel: z.string(),
	/** When it goes; for one sent, when it was due. */
	dueAt: z.number(),
	status: z.enum(SCHEDULE_STATUSES),
	/** The account it went out as, once sent. */
	account: z.string().nullable(),
	/** Why it failed; null unless it did. */
	error: z.string().nullable(),
	createdAt: z.number(),
	updatedAt: z.number(),
};

/**
 * One part of a publication's boost: an advocate's like, repost or comment on one of its posts,
 * what it sends beside its other fields, tagged by its part.
 */
export const BoostPartSchema = z.discriminatedUnion("part", [
	z.strictObject({ ...boostPartFields, part: z.literal("reaction"), reaction: z.enum(REACTIONS) }),
	z.strictObject({ ...boostPartFields, part: z.literal("repost") }),
	z.strictObject({ ...boostPartFields, part: z.literal("comment"), text: z.string() }),
]);

export type BoostPart = z.infer<typeof BoostPartSchema>;

/** An advocate's part a publication leaves out (`Skip` in src-tauri/src/models/boosts.rs). */
export const BoostSkipSchema = z.strictObject({
	advocateId: AdvocateIdSchema,
	part: z.enum(ENGAGEMENT_PARTS),
});

export type BoostSkip = z.infer<typeof BoostSkipSchema>;

/**
 * What is chosen of a publication's boost, whole: boosted or not, and the advocates' parts it
 * leaves out (`BoostChoice` in src-tauri/src/models/boosts.rs).
 */
export const BoostChoiceSchema = z.strictObject({
	boosted: z.boolean(),
	skips: z.array(BoostSkipSchema),
});

export type BoostChoice = z.infer<typeof BoostChoiceSchema>;

/**
 * A publication's boost (`Boost` in src-tauri/src/models/boosts.rs): its choice, and its parts
 * planned on each LinkedIn post, finished ones too; none before it is scheduled.
 */
export const BoostSchema = z.strictObject({
	...BoostChoiceSchema.shape,
	parts: z.array(BoostPartSchema),
});

export type Boost = z.infer<typeof BoostSchema>;

/** What an advocate commits to, each a part of their engagement on the org's posts. */
export const ADVOCATE_PARTS = ["reacts", "comments", "reposts"] as const;
export type AdvocatePart = (typeof ADVOCATE_PARTS)[number];

/**
 * A change to an advocate (`AdvocateChange` in src-tauri/src/models/advocates.rs), each part left
 * out kept; `about: null` forgets it.
 */
export type AdvocateChange = Partial<Record<AdvocatePart, boolean>> & {
	about?: string | null;
	paused?: boolean;
};

const RefPageSchema = z.strictObject({
	refs: z.array(RefSchema),
	next: z.string().nullable(),
});

// Which refs a page keeps (`RefFilter` in src-tauri/src/remote/refs.rs): those holding every one
// given.
export type RefFilter = { kind: RefKind | null; tag: string | null; search: string | null };

// Refs to save at once (`RefsToAdd` in src-tauri/src/state/refs.rs): leads' activities by id,
// web addresses for the app to read, and texts, with the tags to put on them all.
export type RefsToAdd = {
	activities: { id: string; note: string | null }[];
	links: { url: string; note: string | null }[];
	texts: { text: string; url: string | null; note: string | null }[];
	tagIds: string[];
};

// What to change of a file ref (`RefChange` in packages/core/src/refs.rs): each part given
// replaces what it said, "" takes it off, and one left out keeps it.
//
//   { title: "Stripe's pricing page", url: "" } → that title, no address, its source kept
export type RefChange = { title?: string; url?: string; source?: string };

// A part of a link's page, as text: from character `from` on, of `total`, and where the next
// part starts (null after the last).
const PagePartSchema = z.strictObject({
	text: z.string(),
	from: z.int(),
	total: z.int(),
	next: z.int().nullable(),
});

// A group of the Ideas board, with how many ideas it holds (`IdeaGroup` in
// packages/core/src/ideas.rs).
const IdeaGroupSchema = z.strictObject({
	id: IdeaGroupIdSchema,
	name: z.string(),
	position: z.number(),
	ideas: z.number(),
	createdAt: z.number(),
});

export type IdeaGroup = z.infer<typeof IdeaGroupSchema>;

// Where an issue stands, in the lists' order, the backlog first and the closed last
// (`Status` in packages/core/src/issues/status.rs). Before the ideas, which name their issues'.
export const ISSUE_STATUSES = [
	"backlog",
	"todo",
	"in-progress",
	"in-review",
	"done",
	"canceled",
] as const;
export type IssueStatus = (typeof ISSUE_STATUSES)[number];

// An issue carrying an idea out, named in the idea's answer (`LinkedIssue` in
// packages/core/src/issues/issue.rs): who is on it, and how far.
const LinkedIssueSchema = z.strictObject({
	id: IssueIdSchema,
	number: z.int(),
	title: z.string(),
	status: z.enum(ISSUE_STATUSES),
	assigneeId: UserIdSchema.nullable(),
});

export type LinkedIssue = z.infer<typeof LinkedIssueSchema>;

// An idea on the board: its markdown, its group and place in it, who wrote it, its tags, the
// refs that go with it and the issues that carry it out (`Idea` in packages/core/src/ideas.rs).
// Exported for the board's drags, which carry one (components/content/drag.ts).
export const IdeaSchema = z.strictObject({
	id: IdeaIdSchema,
	groupId: IdeaGroupIdSchema,
	position: z.number(),
	body: z.string(),
	createdBy: UserIdSchema,
	tags: z.array(ContentTagSchema),
	refIds: z.array(RefIdSchema),
	issues: z.array(LinkedIssueSchema),
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type Idea = z.infer<typeof IdeaSchema>;

const IdeaPageSchema = z.strictObject({
	ideas: z.array(IdeaSchema),
	next: z.string().nullable(),
});

// Which ideas a page keeps (`IdeaFilter` in src-tauri/src/remote/ideas.rs): one group's, for a
// board's column.
export type IdeaFilter = { group: string | null; tag: string | null; search: string | null };

// What changes of an idea: each part given replaces what it had.
export type IdeaChange = { body?: string; tagIds?: string[]; refIds?: string[] };

// How urgent an issue is, in the lists' order, most urgent first and the unrated last
// (`Priority` in packages/core/src/issues/priority.rs).
export const ISSUE_PRIORITIES = ["urgent", "high", "medium", "low", "none"] as const;
export type IssuePriority = (typeof ISSUE_PRIORITIES)[number];

// One of the org's issue labels ("Bug", "Design"), apart from the leads' tags and the content
// tags (`IssueLabel` in packages/core/src/issues/label.rs).
const IssueLabelSchema = z.strictObject({
	id: IssueLabelIdSchema,
	name: z.string(),
	createdAt: z.number(),
});

export type IssueLabel = z.infer<typeof IssueLabelSchema>;

// The issue another is a step of, named in its answer (`Brief` in issue.rs).
const IssueBriefSchema = z.strictObject({
	id: IssueIdSchema,
	number: z.int(),
	title: z.string(),
	status: z.enum(ISSUE_STATUSES),
});

export type IssueBrief = z.infer<typeof IssueBriefSchema>;

// Where a project stands, in the lists' order (`ProjectStatus` in
// packages/core/src/issues/project.rs).
export const PROJECT_STATUSES = [
	"backlog",
	"planned",
	"in-progress",
	"completed",
	"canceled",
] as const;
export type ProjectStatus = (typeof PROJECT_STATUSES)[number];

// The project an issue belongs to, named in its answer (`ProjectBrief` in project.rs).
const ProjectBriefSchema = z.strictObject({
	id: ProjectIdSchema,
	name: z.string(),
	status: z.enum(PROJECT_STATUSES),
});

export type ProjectBrief = z.infer<typeof ProjectBriefSchema>;

// A project (`Project` in packages/core/src/issues/project.rs): its name, summary and brief
// (markdown), where it stands, how urgent it is, who leads it (a user id), its start and target
// days ("2026-11-02"), and how far its issues are (done of all but the canceled). Exported for
// its page's live copy, which holds the freshest one (live/fresh.ts).
export const ProjectSchema = z.strictObject({
	id: ProjectIdSchema,
	name: z.string(),
	summary: z.string().nullable(),
	description: z.string().nullable(),
	status: z.enum(PROJECT_STATUSES),
	priority: z.enum(ISSUE_PRIORITIES),
	leadId: UserIdSchema.nullable(),
	startOn: z.string().nullable(),
	targetOn: z.string().nullable(),
	issues: z.strictObject({ done: z.int(), total: z.int() }),
	createdBy: UserIdSchema,
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type Project = z.infer<typeof ProjectSchema>;

/** A page of a company's leads, in the order they were linked; `next` null after the last. */
const CompanyLeadsSchema = z.strictObject({
	leads: z.array(LeadSchema),
	/** How many work there, across every page. */
	total: z.int(),
	/** The lead the next page starts at. */
	next: LeadIdSchema.nullable(),
});

/**
 * Which companies a page lists: those holding every word of `search`, and assigned to
 * `assignee` ("me", "none", or a member's user id); anyone's when it is left out.
 */
export type CompanyFilter = { search?: string; assignee?: string };

/** A company followed from its page (any of its pages, in any form), with what the page showed. */
export type NewCompany = { page: string; name: string | null; logoUrl: string | null };

const ProjectPageSchema = z.strictObject({
	projects: z.array(ProjectSchema),
	next: z.string().nullable(),
});

// A project to add: planned and no priority unless given others.
export type NewProject = {
	name: string;
	summary: string | null;
	status: ProjectStatus;
	priority: IssuePriority;
	leadId: UserId | null;
	startOn: string | null;
	targetOn: string | null;
};

// What changes of a project: each part given replaces what it had; null takes off a summary, a
// description, a lead or a day.
export type ProjectChange = {
	name?: string;
	summary?: string | null;
	description?: string | null;
	status?: ProjectStatus;
	priority?: IssuePriority;
	leadId?: UserId | null;
	startOn?: string | null;
	targetOn?: string | null;
};

// An issue (`Issue` in packages/core/src/issues/issue.rs): its number in the org (#42), its
// title and description (markdown), where it stands, how urgent it is, who has it (a user id),
// when it is due (a day, "2026-11-02"), its labels, the issue it is a step of, how far its own
// sub-issues are (done of all but the canceled), and when it started and completed. Exported for
// its page's live copy, which holds the freshest one (live/fresh.ts).
export const IssueSchema = z.strictObject({
	id: IssueIdSchema,
	number: z.int(),
	title: z.string(),
	description: z.string().nullable(),
	status: z.enum(ISSUE_STATUSES),
	priority: z.enum(ISSUE_PRIORITIES),
	assigneeId: UserIdSchema.nullable(),
	dueOn: z.string().nullable(),
	labels: z.array(IssueLabelSchema),
	parent: IssueBriefSchema.nullable(),
	project: ProjectBriefSchema.nullable(),
	ideas: z.array(z.strictObject({ id: IdeaIdSchema, title: z.string() })),
	subIssues: z.strictObject({ done: z.int(), total: z.int() }),
	createdBy: UserIdSchema,
	startedAt: z.number().nullable(),
	completedAt: z.number().nullable(),
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type Issue = z.infer<typeof IssueSchema>;

const IssuePageSchema = z.strictObject({
	issues: z.array(IssueSchema),
	next: z.string().nullable(),
});

// A comment, an issue's or an idea's (`IssueComment` in packages/core/src/issues/comment.rs,
// `IdeaComment` in ideas.rs): its markdown, who wrote it (the only one who edits it), when, and
// when last edited (past `createdAt` once); the comment opening its thread when it is a reply
// (`parentId`). What it is on is the subject's own field (`issueId`, `ideaId`).
const COMMENT = {
	id: z.string(),
	parentId: z.string().nullable(),
	body: z.string(),
	createdBy: z.string(),
	createdAt: z.number(),
	updatedAt: z.number(),
};

// A comment on an issue as a page of threads holds it, with its replies, oldest first (a reply's
// always none); one just written, with none yet.
const ISSUE_COMMENT = { ...COMMENT, issueId: z.string() };
const IssueReplySchema = z.strictObject({ ...ISSUE_COMMENT, replies: z.array(z.never()) });
const IssueCommentSchema = z.strictObject({
	...ISSUE_COMMENT,
	replies: z.array(IssueReplySchema),
});

export type IssueComment = z.infer<typeof IssueCommentSchema>;

const IssueCommentPageSchema = z.strictObject({
	comments: z.array(IssueCommentSchema),
	next: z.string().nullable(),
});

// A comment on an idea, the same.
const IDEA_COMMENT = { ...COMMENT, ideaId: z.string() };
const IdeaReplySchema = z.strictObject({ ...IDEA_COMMENT, replies: z.array(z.never()) });
const IdeaCommentSchema = z.strictObject({
	...IDEA_COMMENT,
	replies: z.array(IdeaReplySchema),
});

const IdeaCommentPageSchema = z.strictObject({
	comments: z.array(IdeaCommentSchema),
	next: z.string().nullable(),
});

// Which issues a page keeps (`IssueFilter` in src-tauri/src/remote/issues.rs): of these statuses
// (any when empty), whose ("me", "none", a user id; anyone's for null), under which issue (its
// id, or "none" for the top-level ones; anywhere for null), of which project (its id, or "none"
// for those of none; any for null).
export type IssueFilter = {
	statuses: IssueStatus[];
	priorities: IssuePriority[];
	assignee: string | null;
	label: string | null;
	parent: string | null;
	project: string | null;
	search: string | null;
};

// An issue to add: the backlog and no priority unless given others; a sub-issue of `parentId`;
// in the project `projectId`.
export type NewIssue = {
	title: string;
	description: string | null;
	status: IssueStatus;
	priority: IssuePriority;
	assigneeId: UserId | null;
	dueOn: string | null;
	labelIds: IssueLabelId[];
	parentId: IssueId | null;
	projectId: ProjectId | null;
	ideaIds: IdeaId[];
};

// What changes of an issue: each part given replaces what it had; null takes off a description,
// an assignee, a due day, a parent or a project.
export type IssueChange = {
	title?: string;
	description?: string | null;
	status?: IssueStatus;
	priority?: IssuePriority;
	assigneeId?: UserId | null;
	dueOn?: string | null;
	labelIds?: IssueLabelId[];
	parentId?: IssueId | null;
	projectId?: ProjectId | null;
	// All the ideas it carries out from now on.
	ideaIds?: IdeaId[];
};

// Where a pull request stands (`State` in packages/core/src/pulls.rs): GitHub's open, told apart
// from a draft.
export const PULL_STATES = ["open", "draft", "merged", "closed"] as const;
export type PullState = (typeof PULL_STATES)[number];

// A pull request as GitHub has it now, on one of the org's repositories (`Pull` in
// packages/core/src/pulls.rs): "acme/app#118", its title and state, who opened it (null once
// their account is gone), its branches and head commit, and its size.
const PullSchema = z.strictObject({
	repositoryId: RepositoryIdSchema,
	owner: z.string(),
	name: z.string(),
	number: z.int(),
	title: z.string(),
	state: z.enum(PULL_STATES),
	url: z.string(),
	author: z.strictObject({ login: z.string(), avatarUrl: z.string() }).nullable(),
	headRef: z.string(),
	baseRef: z.string(),
	headSha: z.string(),
	additions: z.int(),
	deletions: z.int(),
	changedFiles: z.int(),
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type Pull = z.infer<typeof PullSchema>;

// A page of the picker's pull requests, and GitHub's cursor for the next (`Pulls`).
const PullsSchema = z.strictObject({ pulls: z.array(PullSchema), next: z.string().nullable() });

// An issue's link to a pull request (`Linked`): which, who linked it and when, and the PR now,
// null when GitHub can't see it.
const LinkedPullSchema = z.strictObject({
	repositoryId: RepositoryIdSchema,
	owner: z.string(),
	name: z.string(),
	number: z.int(),
	linkedBy: z.string(),
	linkedAt: z.number(),
	pull: PullSchema.nullable(),
});

export type LinkedPull = z.infer<typeof LinkedPullSchema>;

// An issue's pull requests in the order linked, and why GitHub couldn't be asked, if it couldn't
// (`Links`): the links show either way, each without its PR then.
const PullLinksSchema = z.strictObject({
	pulls: z.array(LinkedPullSchema),
	problem: z.string().nullable(),
});

export type PullLinks = z.infer<typeof PullLinksSchema>;

// Which pull requests the picker searches (`PullFilter` in src-tauri/src/remote/pulls.rs): the
// words they hold, and one repository's only; every listed repository's for null.
export type PullFilter = { search: string | null; repositoryId: string | null };

// What an asset is for (`Purpose` in packages/core/src/assets.rs): the org's own, to post; its
// brand, to follow; or someone else's, to learn from, never posted.
export const PURPOSES = ["content", "design-system", "reference"] as const;
export type Purpose = (typeof PURPOSES)[number];

// What an asset is, by its type.
export const ASSET_KINDS = ["image", "video", "file"] as const;
export type AssetKind = (typeof ASSET_KINDS)[number];

// What can hold an asset in the library, so it can't be deleted.
export const ASSET_USES = ["shipped", "post", "ref"] as const;
export type AssetUse = (typeof ASSET_USES)[number];

// An image, a video or a file of the org's library (`Asset` in packages/core/src/assets.rs),
// shown through `assetUrl`. `shippedAt` is when it first went out in a published post.
const AssetSchema = z.strictObject({
	id: AssetIdSchema,
	kind: z.enum(ASSET_KINDS),
	name: z.string(),
	mime: z.string(),
	bytes: z.number(),
	purpose: z.enum(PURPOSES),
	shippedAt: z.number().nullable(),
	note: z.string().nullable(),
	alt: z.string().nullable(),
	source: z.enum(["upload", "url", "ref", "activity"]),
	sourceUrl: z.string().nullable(),
	tags: z.array(ContentTagSchema),
	// What holds it in the library, so it can't be deleted (`Use` in packages/core/src/assets.rs):
	// shipped in a published post, in a post on Publora, or a ref's file; null when it can be.
	inUse: z.enum(ASSET_USES).nullable(),
	createdBy: z.string(),
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type Asset = z.infer<typeof AssetSchema>;

/** Why an upload failed (`UploadFailure`); a refusal carries the API's own words. */
const UploadFailureSchema = z.discriminatedUnion("reason", [
	z.strictObject({ reason: z.literal("too-large") }),
	z.strictObject({ reason: z.literal("unreadable") }),
	z.strictObject({ reason: z.literal("unreachable") }),
	z.strictObject({ reason: z.literal("server-failed") }),
	z.strictObject({ reason: z.literal("refused"), message: z.string() }),
	z.strictObject({ reason: z.literal("signed-out") }),
	z.strictObject({ reason: z.literal("cancelled") }),
]);

export type UploadFailure = z.infer<typeof UploadFailureSchema>;

const UploadedSchema = z.discriminatedUnion("outcome", [
	z.strictObject({ outcome: z.literal("added"), asset: AssetSchema }),
	z.strictObject({ outcome: z.literal("failed"), failure: UploadFailureSchema }),
]);

/** A picked file, not yet read; `bytes` is 0 when unreadable. */
const ChosenSchema = z.strictObject({
	token: UploadIdSchema,
	name: z.string(),
	mime: z.string(),
	bytes: z.number(),
});

/** An upload's progress, as `upload-progress` carries it. */
export const SentSchema = z.strictObject({
	upload: UploadIdSchema,
	sent: z.number(),
	total: z.number(),
});

export type Sent = z.infer<typeof SentSchema>;

const AssetPageSchema = z.strictObject({
	assets: z.array(AssetSchema),
	next: z.string().nullable(),
});

// Which assets a page keeps (`AssetFilter` in src-tauri/src/remote/assets.rs): those holding
// every one given.
export type AssetFilter = {
	kind: AssetKind | null;
	purpose: Purpose | null;
	shipped: boolean | null;
	tag: string | null;
	search: string | null;
};

// What changes of an asset: each part given replaces what it had; a null note or alt takes it
// off; `shipped` marks it gone out in a post, or takes that off.
export type AssetChange = {
	name?: string;
	purpose?: Purpose;
	shipped?: boolean;
	note?: string | null;
	alt?: string | null;
	tagIds?: string[];
};

// A link to an asset's file needing no session, which a `<video>` streams (WebKitGTK plays no
// video from `xsocial://`), until `expires` (ms since the epoch); 12 hours from when it was asked.
const AssetLinkSchema = z.strictObject({ url: z.string(), expires: z.number() });
export type AssetLink = z.infer<typeof AssetLinkSchema>;

// Where the window reads an asset's bytes: the app's own `xsocial://` address for it, served
// natively with the session (src-tauri/src/protocol.rs), as an `<img>` takes it; a video plays
// from `api.assetLink`'s.
export function assetUrl(id: string): string {
	return convertFileSrc(id, "xsocial");
}

// Where a publication, or its post on one channel, stands, as Publora says it (`Status` in
// packages/core/src/publications.rs): being written, waiting for its time, going out, out on
// every channel or some, or failed.
export const PUBLICATION_STATUSES = [
	"draft",
	"scheduled",
	"pending",
	"processing",
	"published",
	"partially-published",
	"failed",
] as const;
export type PublicationStatus = (typeof PUBLICATION_STATUSES)[number];

// What a file in a publication is, as Publora sorts it: a PDF is a document.
export const MEDIUM_KINDS = ["image", "video", "document"] as const;
export type MediumKind = (typeof MEDIUM_KINDS)[number];

// A file in a publication, and which file of the library it is (`assetId`; null for one put in
// on Publora's app); `ready` once Publora has it (`Medium` in core's publications.rs).
const MediumSchema = z.strictObject({
	id: z.string(),
	assetId: AssetIdSchema.nullable(),
	name: z.string().nullable(),
	kind: z.enum(MEDIUM_KINDS).nullable(),
	mime: z.string().nullable(),
	ready: z.boolean(),
});

export type Medium = z.infer<typeof MediumSchema>;

// A publication's post on one channel, once made: how it stands, the platform's id for it, and
// why it failed (`ChannelPost`).
const ChannelPostSchema = z.strictObject({
	platformId: z.string(),
	status: z.enum(PUBLICATION_STATUSES),
	postedId: z.string().nullable(),
	error: z.string().nullable(),
});

// A publication of the org's, whole: one text for every channel (each a channel's `platformId`),
// its time, first comment and files, its post on each channel, and what Xsocial knows of it
// (`Publication`).
const PublicationSchema = z.strictObject({
	id: z.string(),
	status: z.enum(PUBLICATION_STATUSES),
	content: z.string(),
	channels: z.array(z.string()),
	scheduledAt: z.number().nullable(),
	firstComment: z.string().nullable(),
	media: z.array(MediumSchema),
	posts: z.array(ChannelPostSchema),
	ideaId: IdeaIdSchema.nullable(),
	refIds: z.array(RefIdSchema),
	tags: z.array(ContentTagSchema),
	createdBy: z.string().nullable(),
});

export type Publication = z.infer<typeof PublicationSchema>;

// A publication as the lists show it, its files counted (`Listed`).
const ListedSchema = z.strictObject({
	id: z.string(),
	status: z.enum(PUBLICATION_STATUSES),
	content: z.string(),
	channels: z.array(z.string()),
	scheduledAt: z.number().nullable(),
	media: z.number(),
	createdAt: z.number(),
	updatedAt: z.number(),
	ideaId: IdeaIdSchema.nullable(),
	tags: z.array(ContentTagSchema),
});

export type Listed = z.infer<typeof ListedSchema>;

const PublicationPageSchema = z.strictObject({
	publications: z.array(ListedSchema),
	next: z.string().nullable(),
});

// How a post did, or a channel's posts together (`Metrics` in packages/core/src/metrics.rs):
// each figure as the platform counts it, null where it counts none (Mastodon has no
// impressions), never 0 in its place.
const MetricsSchema = z.strictObject({
	impressions: z.number().nullable(),
	reach: z.number().nullable(),
	reactions: z.number().nullable(),
	comments: z.number().nullable(),
	reposts: z.number().nullable(),
	quotes: z.number().nullable(),
	saves: z.number().nullable(),
});

export type Metrics = z.infer<typeof MetricsSchema>;

// Why a post, or a channel, has no metrics: not out yet; a platform Publora measures nothing on
// (X); none just now; a Publora plan without analytics.
export const UNMEASURED = ["not-out", "unreported", "unavailable", "plan"] as const;

export type Unmeasured = (typeof UNMEASURED)[number];

// A publication's post on one channel: where it is once out, and how it did, or why not.
const PostMetricsSchema = z.strictObject({
	channel: z.string(),
	platform: z.enum(PLATFORMS),
	link: z.string().nullable(),
	metrics: MetricsSchema.nullable(),
	unmeasured: z.enum(UNMEASURED).nullable(),
});

export type PostMetrics = z.infer<typeof PostMetricsSchema>;

const PublicationMetricsSchema = z.strictObject({
	id: z.string(),
	posts: z.array(PostMetricsSchema),
});

export type PublicationMetrics = z.infer<typeof PublicationMetricsSchema>;

// A channel's followers, and on LinkedIn how all its posts did together (`ChannelStats`).
const ChannelStatsSchema = z.strictObject({
	channel: z.string(),
	platform: z.enum(PLATFORMS),
	followers: z.number().nullable(),
	totals: MetricsSchema.nullable(),
	unmeasured: z.enum(UNMEASURED).nullable(),
});

export type ChannelStats = z.infer<typeof ChannelStatsSchema>;

// A week's figures, from its Monday ("2026-10-19"), in the user's time zone (`Week` in
// packages/core/src/insights/weeks.rs); `rate` a fraction (0.041 is 4.1%), null without
// impressions counted.
const WeekSchema = z.strictObject({
	start: z.string(),
	posts: z.number(),
	impressions: z.number(),
	interactions: z.number(),
	rate: z.number().nullable(),
});

export type Week = z.infer<typeof WeekSchema>;

export const WEEKDAYS = [
	"monday",
	"tuesday",
	"wednesday",
	"thursday",
	"friday",
	"saturday",
	"sunday",
] as const;

export type Weekday = (typeof WEEKDAYS)[number];

// A channel's best weekday and hour (0 to 23) to post at, with its median rate and how many
// posts made it; null until it has 10 posts a week old or more (`BestTime`).
const BestTimeSchema = z.strictObject({
	channel: z.string(),
	counted: z.number(),
	best: z
		.strictObject({
			weekday: z.enum(WEEKDAYS),
			hour: z.number(),
			rate: z.number(),
			posts: z.number(),
		})
		.nullable(),
});

export type BestTime = z.infer<typeof BestTimeSchema>;

// One group of posts in what works: what they share ("document", "Hiring", "short", "ref"), how
// many, and their median rate.
const GroupSchema = z.strictObject({
	key: z.string(),
	posts: z.number(),
	rate: z.number(),
});

export type Group = z.infer<typeof GroupSchema>;

// A publication among the best, its channels' figures together (`Ranked`).
const RankedSchema = z.strictObject({
	id: z.string(),
	title: z.string(),
	at: z.number(),
	interactions: z.number(),
	impressions: z.number().nullable(),
	rate: z.number().nullable(),
});

export type Ranked = z.infer<typeof RankedSchema>;

// What the posts that went out in a period say (`Insights` in packages/core/src/insights).
const InsightsSchema = z.strictObject({
	after: z.number(),
	before: z.number(),
	publications: z.number(),
	posts: z.number(),
	weeks: z.array(WeekSchema),
	bestTimes: z.array(BestTimeSchema),
	whatWorks: z.strictObject({
		formats: z.array(GroupSchema),
		tags: z.array(GroupSchema),
		lengths: z.array(GroupSchema),
		sources: z.array(GroupSchema),
	}),
	top: z.strictObject({
		byInteractions: z.array(RankedSchema),
		byRate: z.array(RankedSchema),
	}),
});

export type Insights = z.infer<typeof InsightsSchema>;

// A new draft (`NewPublication`): its text, its channels, the idea and refs it comes from, its
// tags and the library's files to put in.
export type NewPublication = {
	content: string;
	channels: string[];
	firstComment: string | null;
	ideaId: string | null;
	refIds: string[];
	tagIds: string[];
	assetIds: string[];
};

// What changes of a publication (`PublicationChange`): each part given replaces it, a
// `firstComment` of "" takes it off, and one left out stays.
export type PublicationChange = {
	content?: string;
	channels?: string[];
	firstComment?: string;
	refIds?: string[];
	tagIds?: string[];
};

// What to check against the platforms' limits (`ToCheck` in src-tauri/src/state/publications.rs):
// a publication by id, with any parts as they are being written; or a draft not made yet.
// The moments a list keeps to, both ends in, in milliseconds (`Span` in core's
// publications.rs): a calendar's weeks.
export type Span = { after: number; before: number };

export type ToCheck = {
	publicationId: string | null;
	content: string | null;
	channels: string[] | null;
	assetIds: string[] | null;
};

// A limit broken on one platform, in words: "X takes 280 characters; this is 312".
const ProblemSchema = z.strictObject({ platform: z.enum(PLATFORMS), says: z.string() });

// How many characters a platform takes, and how many are left of them (below zero past it).
const RoomSchema = z.strictObject({
	platform: z.enum(PLATFORMS),
	takes: z.int(),
	left: z.int(),
});

const CheckedSchema = z.strictObject({
	problems: z.array(ProblemSchema),
	room: z.array(RoomSchema),
});

export type Problem = z.infer<typeof ProblemSchema>;
export type Room = z.infer<typeof RoomSchema>;
export type Checked = z.infer<typeof CheckedSchema>;

// A folder of the user's the AI engine reads, where it is (src-tauri/src/knowledge.rs): its path
// is kept in their settings on the API, and names it.
const FolderSchema = z.strictObject({
	path: z.string(),
	// False once it was moved or deleted, or for one on another of their computers; the AI
	// engine skips it until it is here.
	found: z.boolean(),
	// How many text files and PDFs are in it, counting at most its first 10,000 entries.
	files: z.int(),
});

export type Folder = z.infer<typeof FolderSchema>;

// A file the user uploaded into the app's own knowledge folder.
const KnowledgeFileSchema = z.strictObject({
	name: z.string(),
	// In bytes.
	size: z.int(),
});

export type KnowledgeFile = z.infer<typeof KnowledgeFileSchema>;

// A page the user linked to, saved once for the AI engine (src-tauri/src/models/links.rs).
const LinkSchema = z.strictObject({
	id: z.string(),
	url: z.string(),
	// The page's own title; null when it has none.
	title: z.string().nullable(),
	// The saved page's file name in the links folder.
	file: z.string(),
	fetchedAt: z.int(),
	createdAt: z.int(),
});

export type Link = z.infer<typeof LinkSchema>;

// What the user said each level of importance means, which Claude ranks every activity by; null
// for a level they did not describe. Mirrors `ImportanceLevels` in
// src-tauri/src/models/settings.rs:
//
//   { high: "A lead's launch or funding.", medium: null, low: "Job posts." }
const ImportanceLevelsSchema = z.strictObject({
	high: z.string().nullable(),
	// Optional: what fits neither high nor low is medium anyway.
	medium: z.string().nullable(),
	low: z.string().nullable(),
});

export type ImportanceLevels = z.infer<typeof ImportanceLevelsSchema>;

// A tag the user defined, which Claude attaches to the activities its description fits. Mirrors
// `Tag` in src-tauri/src/models/tags.rs.
const TagSchema = z.strictObject({
	id: z.string(),
	// "Job post"; unique whatever its case, at most 40 characters.
	name: z.string(),
	description: z.string(),
	// Its place among the tags ranked by interest, 0 the highest; null when not ranked. Runs check
	// first the leads whose posts carry the highest-ranked tag.
	priority: z.int().min(0).nullable(),
	createdAt: z.int(),
});

export type Tag = z.infer<typeof TagSchema>;

// Everything the AI engine knows about the user.
const KnowledgeSchema = z.strictObject({
	// Followed in everything written for them; null when they wrote none.
	instructions: z.string().nullable(),
	folders: z.array(FolderSchema),
	files: z.array(KnowledgeFileSchema),
	links: z.array(LinkSchema),
});

export type Knowledge = z.infer<typeof KnowledgeSchema>;

// Where a skill came from (packages/core, `skills::Source`): a file the user picked or dropped,
// a folder of a public GitHub repository, or written in the app.
export const SKILL_SOURCES = ["upload", "github", "written"] as const;

export type SkillSource = (typeof SKILL_SOURCES)[number];

// One of the org's skills, its files apart (packages/core, `skills::Skill`): what its SKILL.md
// says of it, where it came from, whether the agent and the writer use it, and its latest
// version, `bytes` being its zip's size.
const SkillSchema = z.strictObject({
	id: z.string(),
	name: z.string(),
	description: z.string(),
	license: z.string().nullable(),
	compatibility: z.string().nullable(),
	source: z.enum(SKILL_SOURCES),
	// The GitHub address it was fetched from, for a `github` one.
	sourceUrl: z.string().nullable(),
	enabled: z.boolean(),
	// Whether it holds scripts, which the agent may run in a sandbox; such a skill is saved by an
	// admin only.
	scripts: z.boolean(),
	version: z.string(),
	bytes: z.number(),
	createdBy: z.string(),
	updatedBy: z.string(),
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type Skill = z.infer<typeof SkillSchema>;

// One of a skill's files, without its bytes: "scripts/layout.py", 2,048 bytes, runnable.
const SkillFileSchema = z.strictObject({
	path: z.string(),
	bytes: z.number(),
	executable: z.boolean(),
});

export type SkillFile = z.infer<typeof SkillFileSchema>;

// A skill opened (src-tauri/src/state/skills.rs, `Opened`): its SKILL.md whole, its files, and
// where this computer unpacked it for Claude (null while it is off, or not unpacked yet).
const OpenedSkillSchema = z.strictObject({
	skill: SkillSchema,
	text: z.string(),
	files: z.array(SkillFileSchema),
	folder: z.string().nullable(),
});

export type OpenedSkill = z.infer<typeof OpenedSkillSchema>;

// One of the org's GitHub repositories, which the agent reads as the source of truth on the
// product (packages/core, `github::Repository`): "acme/app", what it is, and what to know when
// reading it.
const RepositorySchema = z.strictObject({
	id: RepositoryIdSchema,
	owner: z.string(),
	name: z.string(),
	description: z.string(),
	// Where features land, how releases are tagged, what to skip; null for nothing.
	context: z.string().nullable(),
	createdAt: z.int(),
	updatedAt: z.int(),
});

export type Repository = z.infer<typeof RepositorySchema>;

// One of a repository's layers (`Layer` in packages/core/src/layers.rs): its id, kept through
// renames and moves, its one-line name, and its description of the files it holds, in markdown.
const LayerSchema = z.strictObject({
	id: z.string(),
	name: z.string(),
	description: z.string(),
});

export type Layer = z.infer<typeof LayerSchema>;

// A layer as the list is saved whole (`NewLayer`): a kept one by its id, a new one without.
export type NewLayer = { id?: string; name: string; description: string };

// Where a diff stands (`Status` in packages/core/src/diffs.rs).
export const DIFF_STATUSES = ["waiting", "building", "built", "failed", "superseded"] as const;

// A changed file placed in a layer, and why it changed: "Adds the diffs table." (`Placed`).
const PlacedSchema = z.strictObject({ path: z.string(), why: z.string() });

// One layer's files in the order to read them (`Group`): a layer by its id, or Other (null).
const LayerFilesSchema = z.strictObject({
	layer: z.string().nullable(),
	files: z.array(PlacedSchema),
});

export type LayerFiles = z.infer<typeof LayerFilesSchema>;

// One build of a pull request's changed files at one head commit (`Diff`): where it stands, who
// started it, the device building it and until when, the layers it copied and, once built, its
// groups; how many files it read, and whether GitHub listed only its first 3,000.
const DiffSchema = z.strictObject({
	id: z.string(),
	repositoryId: RepositoryIdSchema,
	number: z.int(),
	headSha: z.string(),
	baseSha: z.string(),
	status: z.enum(DIFF_STATUSES),
	startedBy: z.string(),
	leasedOn: z.string().nullable(),
	heardAt: z.number().nullable(),
	leaseUntil: z.number().nullable(),
	attempts: z.int(),
	layers: z.array(LayerSchema),
	groups: z.array(LayerFilesSchema).nullable(),
	files: z.int(),
	truncated: z.boolean(),
	error: z.string().nullable(),
	supersededBy: z.string().nullable(),
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type Diff = z.infer<typeof DiffSchema>;

// A pull request's latest diffs, newest first (`Diffs`).
const DiffsSchema = z.strictObject({ diffs: z.array(DiffSchema) });

export type Diffs = z.infer<typeof DiffsSchema>;

// A changed file as GitHub listed it (`File`): its patch, a unified diff's hunks, none for a
// binary file or one too large; its path before, for one renamed.
const ChangedFileSchema = z.strictObject({
	path: z.string(),
	status: z.string(),
	additions: z.int(),
	deletions: z.int(),
	patch: z.string().nullable(),
	previous: z.string().nullable(),
});

export type ChangedFile = z.infer<typeof ChangedFileSchema>;

// The files a diff reads, as GitHub listed them when it started (`Snapshot`).
const SnapshotSchema = z.strictObject({
	files: z.array(ChangedFileSchema),
	truncated: z.boolean(),
});

export type Snapshot = z.infer<typeof SnapshotSchema>;

// The files of a diff the member marked viewed, still as marked (`Viewed`).
const ViewedSchema = z.strictObject({ paths: z.array(z.string()) });

// Which side of a pull request a file is read at: before the change (`base`) or after (`head`).
export type Side = "base" | "head";

// A repository's file at a commit (`Content`): its text, null where the commit has no such file.
const ContentSchema = z.strictObject({ text: z.string().nullable() });

export type Content = z.infer<typeof ContentSchema>;

// A pull request's files as GitHub lists them now, before any diff orders them (`PullFiles`).
const PullFilesSchema = z.strictObject({
	headSha: z.string(),
	baseSha: z.string(),
	files: z.array(ChangedFileSchema),
	truncated: z.boolean(),
});

export type PullFiles = z.infer<typeof PullFilesSchema>;

// How far the diff this desktop builds is (differ/progress.rs, `Progress`): the step under way
// and how many of its patches Claude has read. Also the `diff-progress` event's payload.
export const ProgressSchema = z.strictObject({
	diff: z.string(),
	step: z.string(),
	read: z.number(),
	patches: z.number(),
});

export type Progress = z.infer<typeof ProgressSchema>;

// A reply under an annotation, in its thread (`annotations::Reply`).
const AnnotationReplySchema = z.strictObject({
	id: z.string(),
	annotationId: z.string(),
	body: z.string(),
	createdBy: z.string(),
	createdAt: z.number(),
	updatedAt: z.number(),
});

export type AnnotationReply = z.infer<typeof AnnotationReplySchema>;

// Lines of a pull request's changed file a member highlighted, with a comment (`body`) or none,
// on one side, at the commit that side was at, with its thread's replies, oldest first
// (`annotations::Annotation`, docs/pulls.md §6.5).
const AnnotationSchema = z.strictObject({
	id: z.string(),
	repositoryId: RepositoryIdSchema,
	number: z.number(),
	path: z.string(),
	side: z.enum(["head", "base"]),
	startLine: z.number(),
	endLine: z.number(),
	commit: z.string(),
	body: z.string().nullable(),
	createdBy: z.string(),
	createdAt: z.number(),
	updatedAt: z.number(),
	resolvedBy: z.string().nullable(),
	resolvedAt: z.number().nullable(),
	replies: z.array(AnnotationReplySchema),
});

export type Annotation = z.infer<typeof AnnotationSchema>;

const AnnotationsSchema = z.strictObject({ annotations: z.array(AnnotationSchema) });

// Lines to annotate, as the app takes them (`remote::annotations::NewAnnotation`).
export type NewAnnotation = {
	path: string;
	side: Side;
	startLine: number;
	endLine: number;
	commit: string;
	body: string | null;
};

// How to connect Claude Desktop to the app's MCP server (src-tauri/src/mcp.rs).
const ConnectionSchema = z.strictObject({
	// The claude_desktop_config.json entry for Claude Desktop's chat and Cowork. It carries no
	// token: the MCP token never reaches the window.
	claudeDesktop: z.string(),
});

export type Connection = z.infer<typeof ConnectionSchema>;

// Where Xsocial stands in Claude Desktop (src-tauri/src/claude.rs).
const ClaudeSetupSchema = z.strictObject({
	// Claude Desktop looks installed.
	installed: z.boolean(),
	// Its config has the xsocial entry.
	added: z.boolean(),
	// That entry starts this copy of the app; false after the app moved, until updated.
	current: z.boolean(),
});

export type ClaudeSetup = z.infer<typeof ClaudeSetupSchema>;

// The Chrome extension version the app bundles and the one last seen in Chrome
// (src-tauri/src/extension.rs). Only the bundled version is current.
const ExtensionVersionsSchema = z.strictObject({
	// Null when this build of the app bundles no extension.
	bundled: z.string().nullable(),
	// Null until the extension's panel connects, after the app started.
	installed: z.string().nullable(),
	current: z.boolean(),
});

export type ExtensionVersions = z.infer<typeof ExtensionVersionsSchema>;

export const ScrapeSchema = z.strictObject({
	id: z.string(),
	runId: RunIdSchema,
	leadId: LeadIdSchema,
	source: z.enum(SOURCES),
	status: z.enum(SCRAPE_STATUSES),
	apifyRunId: z.string().nullable(),
	found: z.int().nullable(),
	added: z.int().nullable(),
	error: z.string().nullable(),
	// What Apify charged for it, in US dollars; null for the scrapes of a run shared by every
	// lead, and until Apify says.
	costUsd: z.number().min(0).nullable(),
	// The tier the lead was in when the run checked it; null for the scrapes before.
	tier: z.enum(TIERS).nullable(),
	startedAt: z.int(),
	finishedAt: z.int().nullable(),
});

// A run summed up (src-tauri/src/report.rs).
const ReportSchema = z.strictObject({
	// The leads it set out to check, null for the runs before; those it reached (asked for their
	// posts); and those planned but not reached, as the day's budget ran out first.
	planned: z.int().nullable(),
	checked: z.int(),
	notReached: z.int().nullable(),
	// The leads with at least one check that failed.
	failed: z.int(),
	found: z.int(),
	added: z.int(),
	costUsd: z.number(),
	// Each tier in the order the run checks them, planned against reached; empty for the runs
	// before runs recorded tiers.
	tiers: z.array(TierShareSchema),
	// The leads with something new, the most first.
	news: z.array(z.strictObject({ leadId: z.string(), added: z.int() })),
});

export type Report = z.infer<typeof ReportSchema>;

// A page of the runs, the latest first, and the run the next page starts at, to pass back; null
// after the last. Mirrors `RunPage` in src-tauri/src/state.rs.
const RunPageSchema = z.strictObject({
	runs: z.array(RunSchema),
	next: z.string().nullable(),
});

// `checks`: how many scrapes the run made, listed a page at a time (CheckPageSchema).
const RunDetailsSchema = z.strictObject({
	run: RunSchema,
	report: ReportSchema,
	checks: z.int().min(0),
});

// A page of a run's scrapes, in the order they started, and the scrape the next page starts at,
// to pass back; null after the last. Mirrors `CheckPage` in src-tauri/src/state.rs.
const CheckPageSchema = z.strictObject({
	scrapes: z.array(ScrapeSchema),
	next: z.string().nullable(),
});

export type RunDetails = z.infer<typeof RunDetailsSchema>;

export type Scrape = z.infer<typeof ScrapeSchema>;

// Whether Claude Code can write proposals (src-tauri/src/agent.rs).
const ClaudeCodeSetupSchema = z.strictObject({
	// "2.1.285 (Claude Code)"; null when it is not installed.
	version: z.string().nullable(),
	// Signed in to a Claude account; false when it is not installed.
	signedIn: z.boolean(),
});

export type ClaudeCodeSetup = z.infer<typeof ClaudeCodeSetupSchema>;

// Anthropic's Claude Code guides Settings links to: opening a terminal, and installing.
export type Guide = "terminal" | "install";

// One thing the user taught Claude about engaging with a lead (src-tauri/src/models/notes.rs).
const NoteSchema = z.strictObject({
	id: NoteIdSchema,
	leadId: LeadIdSchema,
	text: z.string(),
	createdAt: z.int(),
});

export type Note = z.infer<typeof NoteSchema>;

// One thing the AI engine did while writing a proposal (src-tauri/src/transcript.rs), tagged by
// `kind`: what it wrote, what it thought, or a tool it called with what it gave the tool (any
// JSON) and what the tool returned (its text, which may be JSON; null when the attempt ended
// before the tool answered).
const StepSchema = z.discriminatedUnion("kind", [
	z.strictObject({ kind: z.literal("text"), text: z.string() }),
	z.strictObject({ kind: z.literal("thinking"), text: z.string() }),
	z.strictObject({
		kind: z.literal("tool"),
		name: z.string(),
		input: z.json(),
		output: z.string().nullable(),
		failed: z.boolean(),
	}),
]);

export type Step = z.infer<typeof StepSchema>;

// One time the AI engine was asked: how it ended (`accepted`; `refused` for breaking a rule, or
// `failed` for not answering, each with why), the model, its steps, its end (the answer, an
// error, cost, duration and turns; null when cut short), and every raw message (any JSON).
const AttemptSchema = z.strictObject({
	outcome: z.enum(["accepted", "refused", "failed"]),
	reason: z.string().nullable(),
	model: z.string().nullable(),
	steps: z.array(StepSchema),
	end: z
		.strictObject({
			answer: z.json().nullable(),
			error: z.string().nullable(),
			costUsd: z.number().nullable(),
			durationMs: z.int().nullable(),
			turns: z.int().nullable(),
		})
		.nullable(),
	messages: z.array(z.json()),
});

export type Attempt = z.infer<typeof AttemptSchema>;

// What the AI engine was given and did while writing a proposal: the system prompt and the
// question (Markdown), the schema its answer had to match (any JSON), the tools and folders it
// could read, and each attempt.
const TranscriptSchema = z.strictObject({
	system: z.string(),
	prompt: z.string(),
	// The links of the post's images attached to the prompt, in order; empty for a transcript
	// kept before images were attached.
	images: z.array(z.string()),
	schema: z.json(),
	tools: z.array(z.string()),
	folders: z.array(z.string()),
	attempts: z.array(AttemptSchema),
});

export type Transcript = z.infer<typeof TranscriptSchema>;

// What a member may do in an org (src-tauri/src/cloud.rs, `Role`): run it, its members and
// invitations (`admin`), or work their own leads (`member`).
export const ORG_ROLES = ["admin", "member"] as const;

export type OrgRole = (typeof ORG_ROLES)[number];

// An org the user belongs to, with their role in it (cloud.rs, `Org`).
const OrgSchema = z.strictObject({
	id: OrgIdSchema,
	name: z.string(),
	role: z.enum(ORG_ROLES),
});

export type Org = z.infer<typeof OrgSchema>;

// An account (cloud.rs, `User`): `name` is what the org sees them by ("Jane Doe"; their email's
// local part until they change it), `pictureAt` when their picture was set, null when their
// initials show; it is the `v` of the picture's address (`pictureOf`).
const UserSchema = z.strictObject({
	id: UserIdSchema,
	email: z.string(),
	name: z.string(),
	pictureAt: z.int().nullable(),
});

export type User = z.infer<typeof UserSchema>;

// Who is signed in on this device (src-tauri/src/account.rs, `Signed`): the user, their orgs,
// and the id of the one this device works in, null until they create or join one.
const SignedSchema = z.strictObject({
	user: UserSchema,
	orgs: z.array(OrgSchema),
	org: OrgIdSchema.nullable(),
});

export type Signed = z.infer<typeof SignedSchema>;

// Where this device stands with its account (account.rs, `Standing`): signed out; signed in, as
// whom; or `unreachable`, holding a session the server could not be asked about (offline), which
// still counts as signed in, with the `reason`.
const AccountStandingSchema = z.discriminatedUnion("state", [
	z.strictObject({ state: z.literal("signed-out") }),
	SignedSchema.extend({ state: z.literal("signed-in") }),
	z.strictObject({ state: z.literal("unreachable"), reason: z.string() }),
]);

export type AccountStanding = z.infer<typeof AccountStandingSchema>;

// The local tables the backup sends to the cloud, in the order it sends them
// (packages/core/src/imports.rs, `Table`).
export const BACKUP_TABLES = [
	"leads",
	"blocklist",
	"tags",
	"notes",
	"runs",
	"scrapes",
	"usage",
	"researches",
	"activities",
	"activity-tags",
	"proposals",
	"choices",
	"transcripts",
	"engagements",
	"schedules",
	"responses",
	"profile-views",
	"refs",
	"chats",
	"messages",
	"message-images",
	"links",
	"files",
] as const;

export type BackupTable = (typeof BACKUP_TABLES)[number];

// Work under way the backup lets finish before it copies (src-tauri/src/backup.rs, `Busy`).
export const BACKUP_WAITS = ["run", "writer", "chat"] as const;

export type BackupWait = (typeof BACKUP_WAITS)[number];

// What the backup is doing (backup.rs, `Status`).
const BackupStatusSchema = z.discriminatedUnion("state", [
	z.strictObject({ state: z.literal("needed") }),
	z.strictObject({ state: z.literal("waiting"), on: z.array(z.enum(BACKUP_WAITS)) }),
	z.strictObject({ state: z.literal("copying") }),
	z.strictObject({
		state: z.literal("sending"),
		table: z.enum(BACKUP_TABLES),
		sent: z.number(),
		total: z.number(),
	}),
	z.strictObject({ state: z.literal("checking"), table: z.enum(BACKUP_TABLES) }),
	z.strictObject({ state: z.literal("failed"), reason: z.string() }),
	z.strictObject({ state: z.literal("done") }),
]);

export type BackupStatus = z.infer<typeof BackupStatusSchema>;

// What came of one table (backup.rs, `Outcome`): its rows, those sent, those the org had
// already (merged into its own), and those left out, each with why.
const BackupOutcomeSchema = z.strictObject({
	table: z.enum(BACKUP_TABLES),
	total: z.number(),
	sent: z.number(),
	merged: z.number(),
	skipped: z.array(z.strictObject({ id: z.string(), reason: z.string() })),
});

export type BackupOutcome = z.infer<typeof BackupOutcomeSchema>;

// This device's move to the cloud (state.rs, `BackupView`): whether it is still needed (the
// window shows nothing else until it is done), and where it is.
const BackupSchema = z.strictObject({
	needed: z.boolean(),
	status: BackupStatusSchema,
	tables: z.array(BackupOutcomeSchema),
});

export type Backup = z.infer<typeof BackupSchema>;

// A device the user is signed in on (cloud.rs, `Session`), "Xsocial on Janes-MacBook-Pro";
// `current` for this one.
const SessionSchema = z.strictObject({
	id: SessionIdSchema,
	device: z.string(),
	createdAt: z.int(),
	usedAt: z.int(),
	current: z.boolean(),
});

export type Session = z.infer<typeof SessionSchema>;

// A member of an org (cloud.rs, `Member`): `name` and `pictureAt` as the `User`'s; `createdAt` is
// when they joined.
const MemberSchema = z.strictObject({
	userId: UserIdSchema,
	email: z.string(),
	name: z.string(),
	pictureAt: z.int().nullable(),
	role: z.enum(ORG_ROLES),
	createdAt: z.int(),
});

export type Member = z.infer<typeof MemberSchema>;

// An invitation just made (cloud.rs, `Made`), with its code (5 digits): the only time the code
// is seen. `email` is whom it is for; no other account can use it.
const MadeSchema = z.strictObject({
	id: InvitationIdSchema,
	code: z.string(),
	email: z.string(),
	role: z.enum(ORG_ROLES),
	expiresAt: z.int(),
});

export type Made = z.infer<typeof MadeSchema>;

// One of an org's open invitations, without its code (cloud.rs, `Invitation`): `email` is whom
// it is for, `createdBy` the email of the admin who made it.
const InvitationSchema = z.strictObject({
	id: InvitationIdSchema,
	email: z.string(),
	role: z.enum(ORG_ROLES),
	createdBy: z.string(),
	createdAt: z.int(),
	expiresAt: z.int(),
});

export type Invitation = z.infer<typeof InvitationSchema>;

// What an invitation's code is for, read before it is used (cloud.rs, `Invited`): whom it is for,
// the org it joins (null for an account invitation, whose holder creates their own org), and
// whether that email has an account already, which its holder then signs in to.
const InvitedSchema = z.strictObject({
	email: z.string(),
	org: z.strictObject({ id: z.string(), name: z.string() }).nullable(),
	role: z.enum(ORG_ROLES).nullable(),
	hasAccount: z.boolean(),
});

export type Invited = z.infer<typeof InvitedSchema>;

/**
 * What an action on many at once did (state/bulk.rs, `Many`): how many it acted on, and, of
 * those named by id, those passed over, with why.
 */
const ManySchema = z.strictObject({
	done: z.int(),
	skipped: z.array(z.strictObject({ id: z.string(), reason: z.string() })),
});

/**
 * What the Browser screen's bar and panel show (src-tauri/src/browser/handle.rs, `Navigation`):
 * the page's address and title (each null before the first page has one), whether there is a
 * page to go back and forward to, and whether one is loading. Answered by `showBrowser`, and
 * told as it changes (`browser-changed`).
 */
export const BrowserNavigationSchema = z.strictObject({
	address: z.string().nullable(),
	title: z.string().nullable(),
	back: z.boolean(),
	forward: z.boolean(),
	loading: z.boolean(),
});

export type BrowserNavigation = z.infer<typeof BrowserNavigationSchema>;

/**
 * Where the browser shows on the window: the Browser screen's panel, in CSS pixels from the
 * window's top left corner (src-tauri/src/browser/view.rs, `PanelArea`).
 */
export type PanelArea = { x: number; y: number; width: number; height: number };

// Calls a command and parses its answer. A command that fails rejects with its message. An
// answer that does not fit its schema means the window and the native side are out of step (an
// update reached one before the other): that rejects with a sentence the user can act on, and the
// details go to the console for whoever debugs it.
async function call<T>(schema: z.ZodType<T>, command: string, args?: Record<string, unknown>) {
	return answered(schema, command, await invoke(command, args));
}

// Calls a command with `bytes` as its body, as they are (not as JSON, which would make a 100 MB
// video a 400 MB list of numbers), saying what they are in `headers`; its answer parsed as
// `call`'s.
async function send<T>(
	schema: z.ZodType<T>,
	command: string,
	{ bytes, headers }: { bytes: Uint8Array; headers: Record<string, string> },
) {
	return answered(schema, command, await invoke(command, bytes, { headers }));
}

// A search as the native side takes it: null for none, rather than an empty text.
//
//   "  jane " → "jane";  "" or "  " → null
function searchOrNull(search: string): string | null {
	const trimmed = search.trim();
	if (trimmed === "") return null;
	return trimmed;
}

function answered<T>(schema: z.ZodType<T>, command: string, answer: unknown): T {
	const parsed = schema.safeParse(answer);
	if (parsed.success) return parsed.data;
	console.error(`"${command}" answered in an unexpected shape`, parsed.error.issues);
	throw new Error("This window is out of date with the app. Restart Xsocial to finish updating.");
}

// The publications in `status` timed within `span`, from the page `from` on, after those read
// `before`: this page, then the next, until the last (a calendar's weeks come in one, as a rule).
async function allWithin({
	status,
	span,
	from,
	before,
}: {
	status: PublicationStatus;
	span: Span;
	from: string | null;
	before: Listed[];
}): Promise<Listed[]> {
	const page = await call(PublicationPageSchema, "publications", { status, span, from });
	const all = [...before, ...page.publications];
	if (page.next === null) return all;
	return allWithin({ status, span, from: page.next, before: all });
}

export const api = {
	leads: () => call(z.array(LeadSchema), "leads"),
	// A page of the leads matching `search` (every word, in the name, headline, location or
	// profile) of a tier and band, in the order a run checks them, from the lead `cursor` on (the
	// previous page's `next`, or null for the first): what the Leads screen scrolls through
	// (hooks/pages.ts).
	listLeads: (query: LeadsQuery & { cursor: string | null; limit: number }) =>
		call(LeadPageSchema, "list_leads", { query: { ...query, order: "run" } }),
	// A lead's profile page, removed or not; refused for an unknown id.
	leadProfile: (id: LeadId) => call(ProfileSchema, "lead_profile", { id }),
	// A page of a lead's activities, the latest done first, each as the review shows it, from the
	// activity `from` on: the previous page's `next`, or null for the first (hooks/pages.ts).
	leadActivities: (id: LeadId, from: string | null) =>
		call(CardPageSchema, "lead_activities", { id, from }),
	// How many leads match `search`, and are `owner`'s when given, in each tier and band: the
	// Leads screen's status filter.
	countLeads: (query: { search: string; owner: string | null }) =>
		call(LeadCountsSchema, "count_leads", { query }),
	addLeads: (text: string) => call(AddedSchema, "add_leads", { text }),
	/** The lead of a profile, on the list or archived; null for neither (the Browser screen's panel). */
	findLead: (profile: string) => call(LeadSchema.nullable(), "find_lead", { profile }),
	/**
	 * Adds profiles with what their pages showed; refused when every one is on the blocklist (the
	 * Browser screen's panel adds the one open).
	 */
	addSeenLeads: (people: Seen[]) => call(AddedSchema, "add_seen_leads", { people }),
	removeLead: (id: LeadId) => call(z.boolean(), "remove_lead", { id }),
	// How many of the leads were removed (deleted), on the list or archived.
	removeLeads: (ids: LeadId[]) => call(z.int(), "remove_leads", { ids }),
	// Archives leads: out of runs and the review until unarchived; how many were on the list.
	archiveLeads: (ids: LeadId[]) => call(z.int(), "archive_leads", { ids }),
	// Puts archived leads back on the list; how many were archived.
	unarchiveLeads: (ids: LeadId[]) => call(z.int(), "unarchive_leads", { ids }),
	// A page of the archived leads matching `search` (every word, as listLeads), oldest added
	// first, from the lead `from` on: the previous page's `next`, or null for the first.
	archivedLeads: (search: string, from: string | null) =>
		call(LeadPageSchema, "archived_leads", { search: searchOrNull(search), from }),
	// Gives leads to a member (admins only); how many changed hands.
	assignLeads: (leads: { ids: LeadId[]; owner: UserId }) => call(z.int(), "assign_leads", leads),
	// The posts saved as refs from the extension's panel, the latest saved first.
	channels: () => call(z.array(ChannelSchema), "channels"),
	// Makes `owner` whose the channel is (the org, or a member), or nobody's for null; the
	// channel, with its owner. An admin sets any; a member only takes one nobody has, or lets
	// theirs go.
	setChannelOwner: (owning: { channel: string; owner: Owner | null }) =>
		call(ChannelSchema, "set_channel_owner", owning),
	/** The org's Publora keys, in the order they were brought, each only as its hint. */
	publoraKeys: () => call(z.array(PubloraKeySchema), "publora_keys"),
	/** Brings a key into the org (admins only); it, and the org's keys of the same value. */
	addPubloraKey: (brought: { name: string; key: string }) =>
		call(AddedKeySchema, "add_publora_key", brought),
	/** Renames a key, replaces its value, or publishes through it (admins only). */
	updatePubloraKey: (update: { id: PubloraKeyId; change: KeyChange }) =>
		call(PubloraKeySchema, "update_publora_key", update),
	/** Removes a key (admins only); false when the org had none such. */
	deletePubloraKey: (id: PubloraKeyId) => call(z.boolean(), "delete_publora_key", { id }),
	/** Reads a key's accounts from its Publora now; the key as its sync left it. */
	syncPubloraKey: (id: PubloraKeyId) => call(PubloraKeySchema, "sync_publora_key", { id }),
	/** The org's social accounts, once each, by name; on one platform, or one key's, when given. */
	publoraAccounts: (filter: { platform?: Platform; key?: PubloraKeyId }) =>
		call(z.array(PubloraAccountSchema), "publora_accounts", { filter }),
	/** Makes `owner` whose the account is, or nobody's for null; the account. */
	setPubloraAccountOwner: (owning: { id: PubloraAccountId; owner: Owner | null }) =>
		call(PubloraAccountSchema, "set_publora_account_owner", owning),
	/** The org's advocates, by their account's name. */
	advocates: () => call(z.array(AdvocateSchema), "advocates"),
	/** Makes each of the org's LinkedIn accounts an advocate, every part on; their advocates. */
	addAdvocates: (accountIds: PubloraAccountId[]) =>
		call(z.array(AdvocateSchema), "add_advocates", { accountIds }),
	/** Changes what an advocate commits to, who they are, or pauses them; the advocate. */
	updateAdvocate: (update: { id: AdvocateId; change: AdvocateChange }) =>
		call(AdvocateSchema, "update_advocate", update),
	/** Removes an advocate; false when the org had none such. */
	removeAdvocate: (id: AdvocateId) => call(z.boolean(), "remove_advocate", { id }),
	/** A publication's boost: its choice, and its advocates' parts on each LinkedIn post. */
	publicationBoost: (publication: string) =>
		call(BoostSchema, "publication_boost", { publication }),
	/** Chooses a publication's boost, whole; its boost then, planned or cancelled by it. */
	setPublicationBoost: ({ publication, choice }: { publication: string; choice: BoostChoice }) =>
		call(BoostSchema, "set_publication_boost", { publication, choice }),
	/** Takes a waiting boost part off its post, left out from then on; the boost then. */
	cancelBoostPart: (id: BoostPartId) => call(BoostSchema, "cancel_boost_part", { id }),
	/** Tries a failed boost part again, due now; the publication's boost then. */
	retryBoostPart: (id: BoostPartId) => call(BoostSchema, "retry_boost_part", { id }),
	// A page of ideas in a board's order, for `usePages`.
	ideas: async (filter: IdeaFilter, from: string | null) => {
		const page = await call(IdeaPageSchema, "ideas", { filter, from });
		return { items: page.ideas, next: page.next, total: null };
	},
	idea: (id: IdeaId) => call(IdeaSchema, "idea", { id }),
	addIdea: (idea: { body: string; groupId: IdeaGroupId; tagIds: ContentTagId[] }) =>
		call(IdeaSchema, "add_idea", { idea: { ...idea, refIds: [] } }),
	updateIdea: (update: { id: IdeaId; change: IdeaChange }) =>
		call(IdeaSchema, "update_idea", update),
	moveIdea: (move: { id: IdeaId; groupId: IdeaGroupId; index: number }) =>
		call(IdeaSchema, "move_idea", move),
	removeIdea: (id: IdeaId) => call(z.boolean(), "remove_idea", { id }),
	// A page of an idea's threads, oldest first, each with its replies, for `usePages`.
	ideaComments: async (id: string, from: string | null) => {
		const page = await call(IdeaCommentPageSchema, "idea_comments", { id, from });
		return { items: page.comments, next: page.next, total: null };
	},
	// Opens a thread on an idea, or replies in one (`replyTo`, the comment opening it).
	commentOnIdea: (comment: { id: string; body: string; replyTo: string | null }) =>
		call(IdeaCommentSchema, "comment_on_idea", comment),
	// The member's own comment, only.
	editIdeaComment: (comment: { id: string; body: string }) =>
		call(IdeaCommentSchema, "edit_idea_comment", comment),
	// The member's own comment, or anyone's for an admin; a thread's opener takes its replies.
	removeIdeaComment: (id: string) => call(z.boolean(), "remove_idea_comment", { id }),
	ideaGroups: () => call(z.array(IdeaGroupSchema), "idea_groups"),
	addIdeaGroup: (name: string) => call(IdeaGroupSchema, "add_idea_group", { name }),
	renameIdeaGroup: (group: { id: IdeaGroupId; name: string }) =>
		call(IdeaGroupSchema, "rename_idea_group", group),
	orderIdeaGroups: (ids: IdeaGroupId[]) =>
		call(z.array(IdeaGroupSchema), "order_idea_groups", { ids }),
	removeIdeaGroup: (id: IdeaGroupId) => call(z.boolean(), "remove_idea_group", { id }),
	contentTags: () => call(z.array(ContentTagSchema), "content_tags"),
	addContentTag: (name: string) => call(ContentTagSchema, "add_content_tag", { name }),
	renameContentTag: (tag: { id: ContentTagId; name: string }) =>
		call(ContentTagSchema, "rename_content_tag", tag),
	removeContentTag: (id: ContentTagId) => call(z.boolean(), "remove_content_tag", { id }),
	// A page of issues in the lists' order (by status, then priority, then newest), for
	// `usePages`.
	issues: async (filter: IssueFilter, from: string | null) => {
		const page = await call(IssuePageSchema, "issues", { filter, from });
		return { items: page.issues, next: page.next, total: null };
	},
	// One issue, by its id or its number ("42").
	issue: (key: string) => call(IssueSchema, "issue", { key }),
	addIssue: (issue: NewIssue) => call(IssueSchema, "add_issue", { issue }),
	updateIssue: (update: { key: string; change: IssueChange }) =>
		call(IssueSchema, "update_issue", update),
	removeIssue: (key: string) => call(z.boolean(), "remove_issue", { key }),
	// A page of the projects of `statuses` (any when empty), by status then name, for `usePages`.
	projects: async (statuses: ProjectStatus[], from: string | null) => {
		const page = await call(ProjectPageSchema, "projects", { statuses, from });
		return { items: page.projects, next: page.next, total: null };
	},
	project: (id: ProjectId) => call(ProjectSchema, "project", { id }),
	addProject: (project: NewProject) => call(ProjectSchema, "add_project", { project }),
	updateProject: (update: { id: ProjectId; change: ProjectChange }) =>
		call(ProjectSchema, "update_project", update),
	// Its issues stay, belonging to none.
	removeProject: (id: ProjectId) => call(z.boolean(), "remove_project", { id }),
	/** A page of the companies matching `filter`, the latest added first, for `usePages`. */
	companies: async (filter: CompanyFilter, from: string | null) => {
		const page = await call(CompanyPageSchema, "companies", { filter, from });
		return { items: page.companies, next: page.next, total: page.total };
	},
	company: (id: CompanyId) => call(CompanySchema, "company", { id }),
	/** The company followed at a page (any of its pages); null for none (the Browser screen's panel). */
	findCompany: (page: string) => call(CompanySchema.nullable(), "find_company", { page }),
	/** Followed at once; looked up on HarvestAPI behind it (its `lookedUpAt` null meanwhile). */
	followCompany: (company: NewCompany) => call(FollowedSchema, "follow_company", { company }),
	/** Asks HarvestAPI again, waiting for its answer (billed to the org's Apify account). */
	lookUpCompany: (id: CompanyId) => call(CompanySchema, "look_up_company", { id }),
	assignCompany: (update: { id: CompanyId; assigneeId: UserId | null }) =>
		call(CompanySchema, "assign_company", update),
	/** Its leads stay leads. */
	removeCompany: (id: CompanyId) => call(z.boolean(), "remove_company", { id }),
	/** A page of a company's leads, in the order they were linked, for `usePages`. */
	companyLeads: async (id: CompanyId, from: string | null) => {
		const page = await call(CompanyLeadsSchema, "company_leads", { id, from });
		return { items: page.leads, next: page.next, total: page.total };
	},
	/** How many were linked anew. */
	linkLeads: (update: { id: CompanyId; leads: LeadId[] }) => call(z.int(), "link_leads", update),
	/** How many were linked. */
	unlinkLeads: (update: { id: CompanyId; leads: LeadId[] }) =>
		call(z.int(), "unlink_leads", update),
	leadCompanies: (id: LeadId) => call(z.array(CompanySchema), "lead_companies", { id }),
	/** The org's lead tags or company tags, in the order added. */
	subjectTags: (subject: Subject) => call(z.array(SubjectTagSchema), "subject_tags", { subject }),
	addSubjectTag: (tag: { subject: Subject; name: string; description: string }) =>
		call(SubjectTagSchema, "add_subject_tag", tag),
	updateSubjectTag: (tag: {
		subject: Subject;
		id: SubjectTagId;
		name: string;
		description: string;
	}) => call(SubjectTagSchema, "update_subject_tag", tag),
	removeSubjectTag: (tag: { subject: Subject; id: SubjectTagId }) =>
		call(z.boolean(), "remove_subject_tag", tag),
	/** Sets a lead's tags to exactly these. */
	tagLead: (update: { id: LeadId; tagIds: SubjectTagId[] }) => call(LeadSchema, "tag_lead", update),
	/** Sets a company's tags to exactly these. */
	tagCompany: (update: { id: CompanyId; tagIds: SubjectTagId[] }) =>
		call(CompanySchema, "tag_company", update),
	// A page of an issue's threads, oldest first, each with its replies, for `usePages`.
	issueComments: async (key: string, from: string | null) => {
		const page = await call(IssueCommentPageSchema, "issue_comments", { key, from });
		return { items: page.comments, next: page.next, total: null };
	},
	// Opens a thread, or replies in one (`replyTo`, the comment opening it).
	commentOnIssue: (comment: { key: string; body: string; replyTo: string | null }) =>
		call(IssueCommentSchema, "comment_on_issue", comment),
	// The member's own comment, only.
	editIssueComment: (comment: { id: string; body: string }) =>
		call(IssueCommentSchema, "edit_issue_comment", comment),
	// The member's own comment, or anyone's for an admin.
	removeIssueComment: (id: string) => call(z.boolean(), "remove_issue_comment", { id }),
	issueLabels: () => call(z.array(IssueLabelSchema), "issue_labels"),
	addIssueLabel: (name: string) => call(IssueLabelSchema, "add_issue_label", { name }),
	renameIssueLabel: (label: { id: IssueLabelId; name: string }) =>
		call(IssueLabelSchema, "rename_issue_label", label),
	removeIssueLabel: (id: IssueLabelId) => call(z.boolean(), "remove_issue_label", { id }),
	// A page of the listed repositories' pull requests `filter` keeps, latest updated first, from
	// GitHub's cursor, for `usePages`.
	searchPulls: async (filter: PullFilter, cursor: string | null) => {
		const page = await call(PullsSchema, "search_pulls", { filter, cursor });
		return { items: page.pulls, next: page.next, total: null };
	},
	// An issue's pull requests, by its id or its number, each read live from GitHub.
	issuePulls: (key: string) => call(PullLinksSchema, "issue_pulls", { key }),
	// Links the pull request of `repositoryId` numbered `number` to the issue `key`.
	linkPull: (link: { key: string; repositoryId: RepositoryId; number: number }) =>
		call(LinkedPullSchema, "link_pull", {
			key: link.key,
			pull: { repositoryId: link.repositoryId, number: link.number },
		}),
	unlinkPull: (link: { key: string; repositoryId: RepositoryId; number: number }) =>
		call(z.boolean(), "unlink_pull", link),
	// Starts ordering a pull request's changed files at its head now, superseding the diff under
	// way: one of the member's desktops then builds it.
	startDiff: (pull: { repositoryId: RepositoryId; number: number }) =>
		call(DiffSchema, "start_diff", pull),
	// A pull request's latest diffs, newest first.
	pullDiffs: (pull: { repositoryId: RepositoryId; number: number }) =>
		call(DiffsSchema, "pull_diffs", pull),
	diff: (id: string) => call(DiffSchema, "diff", { id }),
	// A diff's files, each with its patch, as GitHub listed them when it started.
	diffFiles: (id: string) => call(SnapshotSchema, "diff_files", { id }),
	// The diff's files the member marked viewed; and marking files viewed, or not (a folder's,
	// all at once): what reads viewed after.
	diffViews: (id: string) => call(ViewedSchema, "diff_views", { id }),
	markDiffViews: (marking: { id: string; paths: string[]; viewed: boolean }) =>
		call(ViewedSchema, "mark_diff_views", marking),
	// A repository's file at a commit: a pull request's SVG drawn at its base and its head.
	repositoryContent: (asked: { repositoryId: RepositoryId; path: string; commit: string }) =>
		call(ContentSchema, "repository_content", asked),
	// A pull request's files as GitHub lists them now: its page before it is prepared for review.
	pullFiles: (pull: { repositoryId: RepositoryId; number: number }) =>
		call(PullFilesSchema, "pull_files", pull),
	// How far the diff this desktop builds is; null while it builds none.
	diffProgress: () => call(ProgressSchema.nullable(), "diff_progress"),
	// A pull request's annotations on its lines, oldest first, each with its replies; making one,
	// its comment edited (null to only highlight), resolving it or opening it again, removing it;
	// replying under it, a reply edited, and removed.
	annotations: (pull: { repositoryId: RepositoryId; number: number }) =>
		call(AnnotationsSchema, "annotations", pull),
	annotate: (made: { repositoryId: RepositoryId; number: number; annotation: NewAnnotation }) =>
		call(AnnotationSchema, "annotate", made),
	editAnnotation: (edited: { id: string; body: string | null }) =>
		call(AnnotationSchema, "edit_annotation", edited),
	resolveAnnotation: (resolved: { id: string; resolved: boolean }) =>
		call(AnnotationSchema, "resolve_annotation", resolved),
	removeAnnotation: (id: string) => call(z.boolean(), "remove_annotation", { id }),
	replyToAnnotation: (reply: { id: string; body: string }) =>
		call(AnnotationReplySchema, "reply_to_annotation", reply),
	editAnnotationReply: (reply: { id: string; body: string }) =>
		call(AnnotationReplySchema, "edit_annotation_reply", reply),
	removeAnnotationReply: (id: string) => call(z.boolean(), "remove_annotation_reply", { id }),
	// The org's strategy and the member's own (docs/strategy.md), each as last saved; saved whole
	// from the form (the org's by its admins only), a save of one unchanged keeping no version.
	strategy: () => call(VersionedStrategySchema, "strategy"),
	saveStrategy: (strategy: Strategy) =>
		call(VersionedStrategySchema, "save_strategy", { strategy }),
	ownStrategy: () => call(VersionedMemberStrategySchema, "own_strategy"),
	saveOwnStrategy: (strategy: MemberStrategy) =>
		call(VersionedMemberStrategySchema, "save_own_strategy", { strategy }),
	// What is being edited of the org's strategy (its admins') and of the member's own, null when
	// nothing is: saved whole as the form autosaves it, not held to the limits, until published
	// (saveStrategy, saveOwnStrategy) or discarded.
	strategyDraft: () => call(StrategyDraftSchema.nullable(), "strategy_draft"),
	saveStrategyDraft: (strategy: Strategy) =>
		call(StrategyDraftSchema.nullable(), "save_strategy_draft", { strategy }),
	discardStrategyDraft: () => call(z.null(), "discard_strategy_draft"),
	ownStrategyDraft: () => call(MemberStrategyDraftSchema.nullable(), "own_strategy_draft"),
	saveOwnStrategyDraft: (strategy: MemberStrategy) =>
		call(MemberStrategyDraftSchema.nullable(), "save_own_strategy_draft", { strategy }),
	discardOwnStrategyDraft: () => call(z.null(), "discard_own_strategy_draft"),
	// Another member's strategy, by their user id, to read.
	memberStrategy: (memberId: UserId) =>
		call(VersionedMemberStrategySchema, "member_strategy", { memberId }),
	// A page of the org's strategy's versions, or the member's own, the latest first, for
	// `usePages`.
	strategyVersions: async (from: string | null) => {
		const page = await call(historySchema(StrategySchema), "strategy_versions", { from });
		return { items: page.versions, next: page.next, total: null };
	},
	ownStrategyVersions: async (from: string | null) => {
		const page = await call(historySchema(MemberStrategySchema), "own_strategy_versions", {
			from,
		});
		return { items: page.versions, next: page.next, total: null };
	},
	// Deletes an older version of the org's strategy (its admins), or of the member's own; the
	// current one is refused, with why.
	deleteStrategyVersion: (id: string) => call(z.null(), "delete_strategy_version", { id }),
	deleteOwnStrategyVersion: (id: string) => call(z.null(), "delete_own_strategy_version", { id }),
	// What writing `task` reads, and what a text written for it misses of that.
	brief: (task: Task) => call(BriefSchema, "brief", { task }),
	checkText: (check: { text: string; task: Task }) =>
		call(z.array(FindingSchema), "check_text", check),
	// A page of the org's library, the latest added first, for `usePages`.
	assets: async (filter: AssetFilter, from: string | null) => {
		const page = await call(AssetPageSchema, "assets", { filter, from });
		return { items: page.assets, next: page.next, total: null };
	},
	// The asset `id`; null once removed.
	asset: (id: AssetId) => call(AssetSchema.nullable(), "asset", { id }),
	// A link to the asset's file that a video player streams, needing no session.
	assetLink: (id: AssetId) => call(AssetLinkSchema, "asset_link", { id }),
	// Opens the system's file picker, for images and videos (`media`) or any file, and adds what
	// is chosen for `purpose`; none when cancelled.
	pickAssets: (request: { purpose: Purpose; media: boolean }) =>
		call(z.array(AssetSchema), "pick_assets", request),
	// Adds a file pasted or dropped in, its bytes sent as they are.
	addAssetBytes: async ({ file, purpose }: { file: File; purpose: Purpose }) =>
		send(AssetSchema, "add_asset_bytes", {
			bytes: new Uint8Array(await file.arrayBuffer()),
			headers: {
				"x-name": encodeURIComponent(file.name),
				"x-mime": file.type,
				"x-purpose": purpose,
			},
		}),
	// Opens the system's picker; the files chosen, each uploaded later by its token.
	chooseUploads: (media: boolean) => call(z.array(ChosenSchema), "choose_files", { media }),
	addChosenFile: (request: { token: UploadId; purpose: Purpose }) =>
		call(UploadedSchema, "add_chosen_file", request),
	// `addAssetBytes` under the window's `id`, reporting `upload-progress`.
	uploadAssetBytes: async ({ id, file, purpose }: { id: UploadId; file: File; purpose: Purpose }) =>
		send(UploadedSchema, "upload_asset_bytes", {
			bytes: new Uint8Array(await file.arrayBuffer()),
			headers: {
				"x-upload": id,
				"x-name": encodeURIComponent(file.name),
				"x-mime": file.type,
				"x-purpose": purpose,
			},
		}),
	cancelUpload: (id: UploadId) => call(z.boolean(), "cancel_upload", { id }),
	// Fetches the file at a web address, natively, and adds it for `purpose`.
	addAssetUrl: (request: { url: string; purpose: Purpose }) =>
		call(AssetSchema, "add_asset_url", request),
	updateAsset: (update: { id: AssetId; change: AssetChange }) =>
		call(AssetSchema, "update_asset", update),
	removeAsset: (id: AssetId) => call(z.boolean(), "remove_asset", { id }),
	// Saves the asset `id` into the user's Downloads folder, under a name of its own there
	// ("deck (1).pdf" when "deck.pdf" is taken); the path it was saved to.
	downloadAsset: (id: AssetId) => call(z.string(), "download_asset", { id }),
	// A page of the org's publications in a status (every one when null), the latest made first
	// (the scheduled, soonest first), for `usePages`.
	publications: async (status: PublicationStatus | null, from: string | null) => {
		const page = await call(PublicationPageSchema, "publications", { status, span: null, from });
		return { items: page.publications, next: page.next, total: null };
	},
	// Every publication in a status timed within `span` (a calendar's weeks), soonest first.
	publicationsWithin: (status: PublicationStatus, span: Span) =>
		allWithin({ status, span, from: null, before: [] }),
	publication: (id: string) => call(PublicationSchema, "publication", { id }),
	// Drafts a publication in Publora, the library's files it names put in.
	draftPublication: (draft: NewPublication) =>
		call(PublicationSchema, "draft_publication", { draft }),
	updatePublication: (update: { id: string; change: PublicationChange }) =>
		call(PublicationSchema, "update_publication", update),
	// False when there was none.
	deletePublication: (id: string) => call(z.boolean(), "delete_publication", { id }),
	addPublicationMedium: (medium: { id: string; assetId: AssetId }) =>
		call(PublicationSchema, "add_publication_medium", medium),
	removePublicationMedium: (medium: { id: string; mediaId: string }) =>
		call(PublicationSchema, "remove_publication_medium", medium),
	checkPublication: (asked: ToCheck) => call(CheckedSchema, "check_publication", { asked }),
	// Schedules a publication at `at` (milliseconds), or reschedules it; refused for a time past.
	schedulePublication: (scheduling: { id: string; at: number }) =>
		call(PublicationSchema, "schedule_publication", scheduling),
	// Sends a publication now; it answers as Publora has it then, going out or out.
	publishNow: (id: string) => call(PublicationSchema, "publish_now", { id }),
	// Takes a scheduled publication back to a draft.
	unschedulePublication: (id: string) => call(PublicationSchema, "unschedule_publication", { id }),
	// How a publication did on each of its channels, read from Publora now.
	publicationMetrics: (id: string) => call(PublicationMetricsSchema, "publication_metrics", { id }),
	// Live editing (live/wire.ts): says what an editor opened, wrote or points at, to the org's
	// object; and who has what open in the org now, the user included.
	say: (said: Said) => call(z.null(), "say", { said }),
	presences: () => call(z.array(PresenceSchema), "presences"),
	// A channel's followers, and on LinkedIn its posts' totals, read from Publora now.
	channelStats: (channel: string) => call(ChannelStatsSchema, "channel_stats", { channel }),
	// What the posts that went out within `span` say, read from Publora now; 92 days at most.
	contentInsights: (span: Span) => call(InsightsSchema, "content_insights", { span }),
	// A page of the org's refs, the latest saved first, for `usePages`.
	refs: async (filter: RefFilter, from: string | null) => {
		const page = await call(RefPageSchema, "refs", { filter, from });
		return { items: page.refs, next: page.next, total: null };
	},
	// Saves activities, web addresses (read natively) and texts as refs, with their tags.
	addRefs: (refs: RefsToAdd) => call(z.array(RefSchema), "add_refs", { refs }),
	// Saves a file of any kind dropped or pasted on Refs as a file ref, its bytes sent as they are
	// and kept in the library as someone else's; it says nothing yet, for the user to write.
	addFileRef: async (file: File) =>
		send(RefSchema, "add_file_ref", {
			bytes: new Uint8Array(await file.arrayBuffer()),
			headers: { "x-name": encodeURIComponent(file.name), "x-mime": file.type },
		}),
	// Changes a file ref's title, address or source: each given replaces it, "" takes it off.
	updateRef: (update: { id: RefId; change: RefChange }) => call(RefSchema, "update_ref", update),
	// The part of a link's page from character `from` on.
	readRef: (request: { id: RefId; from: number }) => call(PagePartSchema, "read_ref", request),
	// A blank note, or null, takes it off.
	setRefNote: (ref: { id: RefId; note: string | null }) => call(RefSchema, "set_ref_note", ref),
	// All its tags from now on.
	tagRef: (ref: { id: RefId; tagIds: ContentTagId[] }) => call(RefSchema, "tag_ref", ref),
	removeRef: (id: RefId) => call(z.boolean(), "remove_ref", { id }),
	feed: (query: FeedQuery) => call(FeedPageSchema, "feed", { query }),
	// How many activities the feed holds at each importance, for a kind (every kind when null) and
	// some leads (every lead when empty): the counts of the feed's sub-tabs.
	countFeed: (kind: Kind | null, leadIds: LeadId[]) =>
		call(ImportanceCountsSchema, "count_feed", { kind, leadIds }),
	claudeCode: () => call(ClaudeCodeSetupSchema, "claude_code"),
	openGuide: (guide: Guide) => call(z.null(), "open_guide", { guide }),
	status: () => call(StatusSchema, "status"),
	// A page of the runs, the latest first, from the run `from` on: the previous page's `next`, or
	// null for the first page (hooks/pages.ts).
	runs: (from: string | null) => call(RunPageSchema, "runs", { from }),
	// Null for an unknown run.
	runDetails: (runId: RunId) => call(RunDetailsSchema.nullable(), "run_details", { runId }),
	// A page of a run's checks, from the check `from` on: the previous page's `next`, or null for
	// the first page (hooks/pages.ts).
	runChecks: (runId: RunId, from: string | null) =>
		call(CheckPageSchema, "run_checks", { runId, from }),
	runNow: () => call(z.null(), "run_now"),
	// Ends a run now, wherever it runs: one stuck on a computer that slept or quit. Refused for
	// another member's unless an admin, or one ended already.
	endRun: (runId: RunId) => call(RunSchema, "end_run", { runId }),
	checkForUpdate: () => call(UpdateSchema, "check_for_update"),
	// Never resolves when it succeeds: the app restarts into the new version.
	installUpdate: () => call(z.null(), "install_update"),
	setApifyToken: (token: string) => call(z.null(), "set_apify_token", { token }),
	setLaunchAtLogin: (enabled: boolean) => call(z.null(), "set_launch_at_login", { enabled }),
	// What runs spent on Apify over the last `days` days, today included.
	usage: (days: number) => call(UsageSchema, "usage", { days }),
	// How far the run budget went in the runs of the last `days` days, tier by tier.
	coverage: (days: number) => call(CoverageSchema, "coverage", { days }),
	analytics: (days: number) => call(AnalyticsSchema, "analytics", { days }),
	setCollectComments: (enabled: boolean) => call(z.null(), "set_collect_comments", { enabled }),
	setMockPublora: (enabled: boolean) => call(z.null(), "set_mock_publora", { enabled }),
	// The member new leads go to (admins only); null for whoever adds them.
	setDefaultOwner: (owner: string | null) => call(z.null(), "set_default_owner", { owner }),
	// Turning one off also drops what it planned and has not done yet.
	setAutoReact: (enabled: boolean) => call(z.null(), "set_auto_react", { enabled }),
	setAutoRepost: (enabled: boolean) => call(z.null(), "set_auto_repost", { enabled }),
	// From the next proposal written and the next chat message on.
	setModel: (model: Model) => call(z.null(), "set_model", { model }),
	setEffort: (effort: Effort) => call(z.null(), "set_effort", { effort }),
	// Turning it off pauses the queue and drops the reactions and reposts planned on their own.
	setScheduling: (enabled: boolean) => call(z.null(), "set_scheduling", { enabled }),
	setAdvanced: (enabled: boolean) => call(z.null(), "set_advanced", { enabled }),
	// Turned back on, the runs start with the next scheduled time; one missed while off is skipped.
	setAutoRun: (enabled: boolean) => call(z.null(), "set_auto_run", { enabled }),
	// What the AI engine was given and did while writing a proposal (src-tauri/src/transcript.rs);
	// null when there is none (still being written, or written before transcripts were kept).
	proposalTranscript: (id: ProposalId) =>
		call(TranscriptSchema.nullable(), "proposal_transcript", { id }),
	// Between 1 and 50, or null for no limit; a toast says why otherwise.
	setDailyLimit: (limit: number | null) => call(z.null(), "set_daily_limit", { limit }),
	// What one run may spend, in US cents, 100 for $1.00, between 10 and 5000; a toast says why
	// otherwise.
	setRunBudget: (cents: number) => call(z.null(), "set_run_budget", { cents }),
	setPostsPerLead: (posts: number) => call(z.null(), "set_posts_per_lead", { posts }),
	setPubloraKey: (key: string) => call(z.null(), "set_publora_key", { key }),
	// Asks Publora, so it fails (with a toast) while the key is missing or wrong.
	publoraConnections: () => call(z.array(LinkedinSchema), "publora_connections"),
	setPubloraPlatform: (platformId: string) =>
		call(z.null(), "set_publora_platform", { platformId }),
	knowledge: () => call(KnowledgeSchema, "knowledge"),
	setInstructions: (text: string) => call(z.null(), "set_instructions", { text }),
	importanceLevels: () => call(ImportanceLevelsSchema, "importance_levels"),
	// All three at once; a blank level clears it. From the next proposal written on.
	setImportanceLevels: (levels: ImportanceLevels) =>
		call(z.null(), "set_importance_levels", { levels }),
	tags: () => call(z.array(TagSchema), "tags"),
	// Refused, with a toast saying why, without a name or a description, or with a name taken.
	addTag: (tag: { name: string; description: string }) => call(TagSchema, "add_tag", tag),
	updateTag: (tag: { id: string; name: string; description: string }) =>
		call(TagSchema, "update_tag", tag),
	// Also takes it off every activity that has it.
	removeTag: (id: string) => call(z.boolean(), "remove_tag", { id }),
	// The first id highest; every tag left out is unranked. Answers every tag as it stands.
	setPriorityTags: (ids: string[]) => call(z.array(TagSchema), "set_priority_tags", { ids }),
	// Opens the system's folder picker; null when the user cancelled.
	chooseFolder: () => call(FolderSchema.nullable(), "choose_knowledge_folder"),
	removeFolder: (path: string) => call(z.boolean(), "remove_knowledge_folder", { path }),
	// Opens the system's file picker and copies the files chosen; none when the user cancelled.
	chooseFiles: () => call(z.array(KnowledgeFileSchema), "choose_knowledge_files"),
	removeFile: (name: string) => call(z.boolean(), "remove_knowledge_file", { name }),
	// Fetches the page before it answers, so it can take a few seconds; a page behind a sign-in
	// fails, with a toast that says so.
	addLink: (url: string) => call(LinkSchema, "add_link", { url }),
	refreshLink: (id: string) => call(LinkSchema, "refresh_link", { id }),
	removeLink: (id: string) => call(z.boolean(), "remove_link", { id }),
	// The org's skills, by name, on and off.
	skills: () => call(z.array(SkillSchema), "skills"),
	// A skill, opened at its latest version: its SKILL.md and its files.
	skill: (name: string) => call(OpenedSkillSchema, "skill", { name }),
	// Opens the system's file picker for a .zip, a .skill or a SKILL.md and adds it, or saves it
	// as a new version of the skill of its name; null when the user cancelled.
	pickSkill: () => call(SkillSchema.nullable(), "pick_skill"),
	// Adds a skill dropped in, its bytes sent as they are, as pickSkill does.
	addSkillBytes: async (file: File) =>
		send(SkillSchema, "add_skill_bytes", {
			bytes: new Uint8Array(await file.arrayBuffer()),
			headers: { "x-name": encodeURIComponent(file.name), "x-mime": file.type },
		}),
	// Downloads the skill in a public GitHub repository's folder, which can take a few seconds.
	importSkill: (address: string) => call(SkillSchema, "import_skill", { address }),
	// Adds a skill of one file, its SKILL.md written as `text`.
	writeSkill: (text: string) => call(SkillSchema, "write_skill", { text }),
	// Rewrites a skill's SKILL.md, its other files kept; a new name in it renames the skill.
	editSkill: (edit: { name: string; text: string }) => call(SkillSchema, "edit_skill", edit),
	enableSkill: (change: { name: string; enabled: boolean }) =>
		call(SkillSchema, "enable_skill", change),
	removeSkill: (name: string) => call(z.null(), "remove_skill", { name }),
	// The org's GitHub repositories, by owner and name.
	repositories: () => call(z.array(RepositorySchema), "repositories"),
	// By its name ("acme/app") or its address on github.com; refused, with a toast saying why, for
	// one listed already, a list of 20, a member who isn't an admin, or a missing description.
	addRepository: (repository: { repository: string; description: string; context: string }) =>
		call(RepositorySchema, "add_repository", repository),
	// By its name, "acme/app"; its owner and name stay. A blank context clears it.
	updateRepository: (repository: { repository: string; description: string; context: string }) =>
		call(RepositorySchema, "update_repository", repository),
	removeRepository: (repository: string) => call(z.null(), "remove_repository", { repository }),
	// The repository "acme/app"'s layers, in the order its pull requests' changed files are read.
	repositoryLayers: (repository: string) =>
		call(z.array(LayerSchema), "repository_layers", { repository }),
	// Its layers saved whole, in their order, each kept one by its id: the layers as kept.
	setRepositoryLayers: (set: { repository: string; layers: NewLayer[] }) =>
		call(z.array(LayerSchema), "set_repository_layers", set),
	// The token stays on Xsocial's server: only its hint comes back, in the status. An empty one
	// clears it.
	setGithubToken: (token: string) => call(z.null(), "set_github_token", { token }),
	mcpConnection: () => call(ConnectionSchema, "mcp_connection"),
	claudeDesktop: () => call(ClaudeSetupSchema, "claude_desktop"),
	addToClaudeDesktop: () => call(ClaudeSetupSchema, "add_to_claude_desktop"),
	removeFromClaudeDesktop: () => call(ClaudeSetupSchema, "remove_from_claude_desktop"),
	extensionVersions: () => call(ExtensionVersionsSchema, "extension_versions"),
	// Saves the extension to ~/Downloads/Xsocial Extension, shows it in Finder, returns the path.
	downloadExtension: () => call(z.string(), "download_extension"),
	// Saves the app's log where the user picks in the save dialog, and shows it in Finder: where,
	// and how many entries it holds; null when they cancelled (src-tauri/src/logs.rs).
	exportLogs: () =>
		call(z.strictObject({ path: z.string(), entries: z.int() }).nullable(), "export_logs"),
	openLinkedin: (url: string) => call(z.null(), "open_linkedin", { url }),
	// Any web page (http or https), for links in the agent's answers.
	openLink: (url: string) => call(z.null(), "open_link", { url }),
	/**
	 * Shows the in-app browser over `area`, the Browser screen's panel, in the window's CSS pixels
	 * (src-tauri/src/browser/), building it the first time; answers what its bar shows. Called
	 * again each time the panel resizes.
	 */
	showBrowser: (area: PanelArea) => call(BrowserNavigationSchema, "show_browser", { area }),
	/** Hides the browser, as the Browser screen leaves or an overlay opens over it. */
	hideBrowser: () => call(z.null(), "hide_browser"),
	/** The browser bar's back button. */
	goBackInBrowser: () => call(z.null(), "go_back_in_browser"),
	/** The browser bar's forward button. */
	goForwardInBrowser: () => call(z.null(), "go_forward_in_browser"),
	/** The browser bar's reload button. */
	reloadBrowserPage: () => call(z.null(), "reload_browser_page"),
	/**
	 * Opens `typed` in the browser, as the address field's Enter: a web address as it is, a host
	 * over https, words searched (src-tauri/src/browser/address.rs); refused for blank text or
	 * another scheme's address.
	 */
	navigateBrowser: (typed: string) => call(z.null(), "navigate_browser", { typed }),
	/** The page the browser shows, opened in the system's browser. */
	openBrowserPageInSystemBrowser: () => call(z.null(), "open_browser_page_in_system_browser"),
	// A page of the proposals in `status`, oldest first, from the proposal `from` on: the previous
	// page's `next`, or null for the first page (hooks/pages.ts).
	proposals: (status: ProposalStatus, from: string | null) =>
		call(ProposalPageSchema, "proposals", { status, from }),
	activityProposal: (activityId: ActivityId) =>
		call(ProposalSchema.nullable(), "activity_proposal", { activityId }),
	proposal: (id: ProposalId) => call(ProposalCardSchema.nullable(), "proposal", { id }),
	// What the user made by hand on LinkedIn on an activity, as they marked it themselves: an
	// engagement whose source is "manual". What was scheduled for the same part is cancelled.
	recordEngagement: (request: { activityId: ActivityId; made: ByHand }) =>
		call(ActivityCardSchema, "record_engagement", request),
	// What was done on LinkedIn on an activity, the earliest first, whoever made it.
	engagements: (activityId: ActivityId) =>
		call(z.array(EngagementSchema), "list_engagements", { activityId }),
	// Deletes an engagement recorded by mistake; refused for one made through Publora.
	deleteEngagement: (id: string) => call(z.null(), "delete_engagement", { id }),
	// A page of the lead activities waiting for review, the most important first, each with its
	// proposal, schedules and engagements, from the activity `from` on: the previous page's
	// `next`, or null for the first page (hooks/pages.ts).
	// `importance` keeps one level only (To review's sub-tabs), the unranked ones with medium;
	// null keeps them all.
	review: (importance: Importance | null, from: string | null) =>
		call(CardPageSchema, "review", { importance, from }),
	/** How many activities wait for review, in all and at each level (the Browser screen's panel). */
	countToReview: () => call(ToReviewSchema, "count_to_review"),
	// Schedules the engagement the user chose for an activity, paced in the queue, or sent at once
	// with `now`.
	scheduleEngagement: (request: { activityId: ActivityId; engage: Engage; now: boolean }) =>
		call(ActivityCardSchema, "schedule_engagement", request),
	// Settles an activity: it leaves the review.
	settleActivity: (activityId: ActivityId) =>
		call(ActivityCardSchema, "settle_activity", { activityId }),
	// A page of the activities snoozed out of the review until later (To review's Snoozed
	// sub-tab), from the activity `from` on: the previous page's `next`, or null for the first.
	snoozed: (from: string | null) => call(CardPageSchema, "snoozed", { from }),
	// Snoozes an activity out of the review until tomorrow, when it is back on its own; refused
	// for one settled.
	snoozeActivity: (activityId: ActivityId) =>
		call(ActivityCardSchema, "snooze_activity", { activityId }),
	// Wakes a snoozed activity: back in the review now; refused for one not snoozed.
	wakeActivity: (activityId: ActivityId) =>
		call(ActivityCardSchema, "wake_activity", { activityId }),
	// A page of the activities archived out of the review (To review's Archived sub-tab), from the
	// activity `from` on: the previous page's `next`, or null for the first.
	archived: (from: string | null) => call(CardPageSchema, "archived", { from }),
	// Archives an activity out of the review until unarchived or deleted; refused for one settled.
	archiveActivity: (activityId: ActivityId) =>
		call(ActivityCardSchema, "archive_activity", { activityId }),
	// Unarchives an activity: back in the review now; refused for one not archived.
	unarchiveActivity: (activityId: ActivityId) =>
		call(ActivityCardSchema, "unarchive_activity", { activityId }),
	// Deletes an activity for good: out of every list, never collected again.
	deleteActivity: (activityId: ActivityId) =>
		call(ActivityCardSchema, "delete_activity", { activityId }),
	// A page of the schedules in any of `statuses`, each with its activity (the queue is
	// ["scheduled", "sending"]), from the schedule `from` on: the previous page's `next`, or null
	// for the first page (hooks/pages.ts).
	schedules: (statuses: ScheduleStatus[], from: string | null) =>
		call(SchedulePageSchema, "schedules", { statuses, from }),
	// Sends a failed schedule again, due now.
	retrySchedule: (id: ScheduleId) => call(z.null(), "retry_schedule", { id }),
	// Cancels a schedule still waiting.
	cancelSchedule: (id: ScheduleId) => call(z.null(), "cancel_schedule", { id }),
	// Writes a failed or cancelled proposal again; false when it was neither.
	retryProposal: (id: ProposalId) => call(z.boolean(), "retry_proposal", { id }),
	// Cancels a proposal waiting to be written or being written, which stops Claude on it.
	cancelProposal: (id: ProposalId) =>
		call(ManySchema, "cancel_proposals", { proposals: { from: "ids", proposalIds: [id] } }),
	leadNotes: (leadId: LeadId) => call(z.array(NoteSchema), "lead_notes", { leadId }),
	addNote: (note: { leadId: LeadId; text: string }) => call(NoteSchema, "add_note", note),
	updateNote: (note: { id: NoteId; text: string }) => call(NoteSchema, "update_note", note),
	removeNote: (id: NoteId) => call(z.boolean(), "remove_note", { id }),
	chats: () => call(z.array(ChatSchema), "chats"),
	startChat: () => call(ChatSchema, "start_chat"),
	chat: (id: ChatId) => call(ChatViewSchema.nullable(), "chat", { id }),
	// What changed in a chat since the window last read it: its last message, and its tool calls
	// still running, as `since` names them; null for a chat deleted meanwhile.
	chatChanges: (id: ChatId, since: ChatSince) =>
		call(ChatChangesSchema.nullable(), "chat_changes", { id, since }),
	// The agent's answer arrives later, with the `monitor-changed` event.
	// With `proposalId`, the message carries that proposal and the agent is given all of it; with
	// `attachments`, the ideas and posts its text references, each read and kept with it as it
	// stands now, which the agent is given; with `images` (shrunk by the composer), the agent sees
	// them and is told their ids.
	sendMessage: (message: {
		chatId: string;
		text: string;
		proposalId: string | null;
		attachments: AttachmentRef[];
		images: MessageImage[];
		// The files sent with it, any but images, in the order its text names them (`file:0`).
		files: FileToSend[];
	}) => call(MessageSchema, "send_message", message),
	// An image sent with a message, by the id its message lists, for the chat to show.
	messageImage: (id: string) => call(MessageImageSchema, "message_image", { id }),
	// Opens a file sent with a message of the chat in the system's own app for it.
	openMessageFile: (file: { chatId: ChatId; fileId: string }) =>
		call(z.null(), "open_message_file", file),
	deleteChat: (id: ChatId) => call(z.boolean(), "delete_chat", { id }),
	// What "@" offers in the message box for what was typed after it: what holds its words, of
	// `kind` only, a page from `from`, or of every kind for null, as one page
	// (src-tauri/src/state/references.rs).
	searchReferences: (search: { query: string; kind: ReferableKind | null; from: string | null }) =>
		call(ReferencePageSchema, "search_references", search),
	// The account with Xsocial's server (src-tauri/src/account.rs). Each but `account` asks the
	// server, so fails while it can't be reached. Passwords and codes go from here to the server and
	// are never kept; the session stays on the native side.
	// Where this device stands; never fails for the server being out of reach (`unreachable`).
	account: () => call(AccountStandingSchema, "account"),
	// Whether this device's data has still to move to the cloud, and where its backup is.
	backup: () => call(BackupSchema, "backup"),
	// Starts the backup, or resumes it, and returns at once; it reports through `backup`.
	backUp: () => call(z.null(), "back_up"),
	signIn: (credentials: { email: string; password: string }) =>
		call(SignedSchema, "sign_in", credentials),
	// What an invitation code is for, before it is used: whom, and which org.
	lookUpInvitation: (code: string) => call(InvitedSchema, "look_up_invitation", { code }),
	// Accepts an invitation code with a password, signed in: creates the account it is made out
	// to, or signs in to it; an org's code also makes the user a member of it, worked in.
	acceptInvitation: (invitation: { code: string; password: string }) =>
		call(SignedSchema, "accept_invitation", invitation),
	// Signs this device out even when the server can't be reached.
	signOut: () => call(z.null(), "sign_out"),
	// Works in another of the user's orgs, on this device.
	switchOrg: (org: OrgId) => call(SignedSchema, "switch_org", { org }),
	// The user becomes its admin, and works in it.
	createOrg: (name: string) => call(SignedSchema, "create_org", { name }),
	// With an org's invitation code; the user works in it.
	joinOrg: (code: string) => call(SignedSchema, "join_org", { code }),
	orgMembers: (org: OrgId) => call(z.array(MemberSchema), "org_members", { org }),
	// Admins only; refused when it would leave the org without an admin.
	setMemberRole: (change: { org: OrgId; user: string; role: OrgRole }) =>
		call(z.null(), "set_member_role", change),
	// Removes a member (admins only), or leaves the org when `user` is the user; refused when it
	// would leave the org without an admin.
	removeMember: (member: { org: OrgId; user: string }) => call(z.null(), "remove_member", member),
	// Admins only. The code it answers is shown this once, for the admin to pass on.
	invite: (invitation: { org: OrgId; email: string; role: OrgRole }) =>
		call(MadeSchema, "invite", invitation),
	orgInvitations: (org: OrgId) => call(z.array(InvitationSchema), "org_invitations", { org }),
	revokeInvitation: (invitation: { org: OrgId; id: InvitationId }) =>
		call(z.null(), "revoke_invitation", invitation),
	sessions: () => call(z.array(SessionSchema), "sessions"),
	// Signs that device out.
	endSession: (id: SessionId) => call(z.null(), "end_session", { id }),
	// Signs every other device out.
	changePassword: (change: { current: string; password: string }) =>
		call(z.null(), "change_password", change),
	// Changes the user's details, each left out kept: `{ name: "Jane Doe" }`.
	updateAccount: (change: { name?: string }) => call(UserSchema, "update_account", { change }),
	// Opens the system's picker and makes the image chosen the user's picture, cropped square;
	// null when cancelled.
	pickPicture: () => call(UserSchema.nullable(), "pick_picture"),
};

// The address of the picture of a member of the org this device works in, set at `pictureAt`:
// `xsocial://localhost/pictures/u-1?v=1767225600000` (`http://xsocial.localhost/…` on Windows),
// whose bytes never change, so the webview keeps them; null when they have none. The id goes
// after `convertFileSrc`'s address, as it would encode the `/` before it (`pictures%2Fu-1`); an
// id is letters, digits and `-` only, which need no encoding.
export function pictureOf(user: { id: string; pictureAt: number | null }): string | null {
	if (user.pictureAt === null) return null;
	return `${convertFileSrc("pictures", "xsocial")}/${user.id}?v=${user.pictureAt}`;
}

/**
 * Shows the failure of a button's command as a toast ("add your Apify API token in Settings
 * first"), once it settles; true when it worked, so the caller can move on (close a form, clear a
 * field), false once the toast said why it didn't.
 *
 *   const saved = await toastFailure(api.updateNote({ id, text }));
 *   if (!saved) setText(text);
 */
export async function toastFailure(command: Promise<unknown>): Promise<boolean> {
	const result = await safe(command);
	const error = result.error();
	if (error) toast(error.message);
	return error === undefined;
}
