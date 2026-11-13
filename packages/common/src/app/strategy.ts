import { z } from "zod";

import { RefIdSchema } from "@/ids";

// The org's strategy and each member's (docs/strategy.md), as the app answers them: each schema
// mirrors its struct in packages/core/src/strategy/, whose serde writes every field, a missing
// value as null and an empty list as []. Saved whole, from the window's form, in the same shape.

// What a pillar is for; why a member posts; what a pillar's posts are made of.
export const PURPOSES = ["awareness", "trust", "demand", "hiring", "community"] as const;
export const AIMS = ["thought-leadership", "hiring", "sales", "community"] as const;
export const FORMATS = ["text", "image", "video", "document"] as const;

// How many emoji, where a post's link goes, whose English spelling.
export const EMOJIS = ["never", "mirror", "sparing", "free"] as const;
export const LINKS = ["in-post", "first-comment", "never"] as const;
export const SPELLINGS = ["us", "uk"] as const;

// What is being written, which a brief is cut to.
export const TASKS = ["org-post", "member-post", "comment", "reply"] as const;

export type Purpose = (typeof PURPOSES)[number];
export type Aim = (typeof AIMS)[number];
export type Format = (typeof FORMATS)[number];
export type Emoji = (typeof EMOJIS)[number];
export type Links = (typeof LINKS)[number];
export type Spelling = (typeof SPELLINGS)[number];
export type Task = (typeof TASKS)[number];

// A theme the org, or a member, posts about: `{ id: "fear", name: "Payroll without fear",
// share: 40, … }`.
export const PillarSchema = z.strictObject({
	id: z.string(),
	name: z.string(),
	about: z.string().nullable(),
	audienceIds: z.array(z.string()),
	goal: z.enum(PURPOSES).nullable(),
	// Its target share of posts, in %.
	share: z.int().nullable(),
	topics: z.array(z.string()),
	formats: z.array(z.enum(FORMATS)),
});
export type Pillar = z.infer<typeof PillarSchema>;

// The tone on four scales, each −2 to +2 toward its first word: serious (−: funny), formal
// (−: casual), respectful (−: irreverent), matter-of-fact (−: enthusiastic); null when not set.
export const ToneSchema = z.strictObject({
	serious: z.int().nullable(),
	formal: z.int().nullable(),
	respectful: z.int().nullable(),
	matterOfFact: z.int().nullable(),
});
export type Tone = z.infer<typeof ToneSchema>;

// A trait as what it is and is not, shown on a sentence: `{ is: "plain-spoken", isNot: "blunt",
// example: "The fine is EGP 10,000. Here's how to avoid it." }`.
export const TraitSchema = z.strictObject({
	is: z.string(),
	isNot: z.string().nullable(),
	example: z.string().nullable(),
});
export type Trait = z.infer<typeof TraitSchema>;

export const SituationSchema = z.strictObject({ when: z.string(), how: z.string() });
export type Situation = z.infer<typeof SituationSchema>;

export const VoiceSchema = z.strictObject({
	traits: z.array(TraitSchema),
	tone: ToneSchema,
	situations: z.array(SituationSchema),
});
export type Voice = z.infer<typeof VoiceSchema>;

export const LanguageSchema = z.strictObject({ code: z.string(), notes: z.string().nullable() });
export type Language = z.infer<typeof LanguageSchema>;

// A term to use and those it replaces: `{ term: "customers", insteadOf: ["users"] }`.
export const PreferenceSchema = z.strictObject({
	term: z.string(),
	insteadOf: z.array(z.string()),
});
export type Preference = z.infer<typeof PreferenceSchema>;

// The words and form of what is written; each setting null while not set.
export const StyleSchema = z.strictObject({
	languages: z.array(LanguageSchema),
	prefer: z.array(PreferenceSchema),
	avoid: z.array(z.string()),
	emoji: z.enum(EMOJIS).nullable(),
	hashtags: z.int().nullable(),
	ownHashtags: z.array(z.string()),
	links: z.enum(LINKS).nullable(),
	mentions: z.boolean().nullable(),
	length: z.strictObject({ comment: z.int().nullable(), post: z.int().nullable() }),
	spelling: z.enum(SPELLINGS).nullable(),
	formatting: z.string().nullable(),
});
export type Style = z.infer<typeof StyleSchema>;

// A post done right or wrong: a ref or a text, and why.
export const ExampleSchema = z.strictObject({
	refId: RefIdSchema.nullable(),
	text: z.string().nullable(),
	verdict: z.enum(["good", "bad"]),
	pillarId: z.string().nullable(),
	why: z.string(),
});
export type Example = z.infer<typeof ExampleSchema>;

export const AudienceSchema = z.strictObject({
	id: z.string(),
	name: z.string(),
	roles: z.array(z.string()),
	goals: z.array(z.string()),
	pains: z.array(z.string()),
	objections: z.array(z.string()),
	primary: z.boolean(),
});
export type Audience = z.infer<typeof AudienceSchema>;

export const PositioningSchema = z.strictObject({
	oneLiner: z.string().nullable(),
	category: z.string().nullable(),
	alternatives: z.array(z.strictObject({ name: z.string(), why: z.string().nullable() })),
	differentiators: z.array(z.strictObject({ attribute: z.string(), value: z.string() })),
});
export type Positioning = z.infer<typeof PositioningSchema>;

// A fact about the org a writer may state: `{ claim: "1,200 companies run payroll on Ledgerly",
// asOf: "2026-10", … }`.
export const ProofSchema = z.strictObject({
	claim: z.string(),
	evidence: z.string().nullable(),
	source: z.string().nullable(),
	asOf: z.string().nullable(),
});
export type Proof = z.infer<typeof ProofSchema>;

export const MessagingSchema = z.strictObject({
	valueProposition: z.string().nullable(),
	messages: z.array(z.strictObject({ text: z.string(), proof: z.array(ProofSchema) })),
});
export type Messaging = z.infer<typeof MessagingSchema>;

export const GoalSchema = z.strictObject({ what: z.string(), measure: z.string().nullable() });
export type Goal = z.infer<typeof GoalSchema>;

export const ChannelNoteSchema = z.strictObject({
	channel: z.string(),
	cadence: z.string().nullable(),
	notes: z.string().nullable(),
});
export type ChannelNote = z.infer<typeof ChannelNoteSchema>;

// The org's strategy, which its admins save and every member reads.
export const StrategySchema = z.strictObject({
	positioning: PositioningSchema,
	audiences: z.array(AudienceSchema),
	messaging: MessagingSchema,
	pillars: z.array(PillarSchema),
	voice: VoiceSchema,
	style: StyleSchema,
	examples: z.array(ExampleSchema),
	goals: z.array(GoalSchema),
	channels: z.array(ChannelNoteSchema),
	designSystem: z.array(z.string()),
});
export type Strategy = z.infer<typeof StrategySchema>;

export const FactSchema = z.strictObject({ text: z.string(), source: z.string().nullable() });
export type Fact = z.infer<typeof FactSchema>;

// One of the org's pillars a member speaks to, with their share of it.
export const PickSchema = z.strictObject({ id: z.string(), share: z.int().nullable() });
export type Pick = z.infer<typeof PickSchema>;

// A member's own strategy, on top of the org's, which they save and every member reads.
export const MemberStrategySchema = z.strictObject({
	role: z.string().nullable(),
	expertise: z.array(z.string()),
	facts: z.array(FactSchema),
	goals: z.array(z.enum(AIMS)),
	orgPillars: z.array(PickSchema),
	pillars: z.array(PillarSchema),
	voice: VoiceSchema,
	style: StyleSchema,
	examples: z.array(ExampleSchema),
	instructions: z.string().nullable(),
});
export type MemberStrategy = z.infer<typeof MemberStrategySchema>;

// A version of a strategy: its number, from 1, and who saved it, when.
export const VersionSchema = z.strictObject({
	id: z.string(),
	number: z.int(),
	savedBy: z.string(),
	savedAt: z.int(),
});
export type Version = z.infer<typeof VersionSchema>;

// A strategy and the version it is; `version` null until its first save.
export function versionedSchema<T extends z.ZodType>(strategy: T) {
	return z.strictObject({ strategy, version: VersionSchema.nullable() });
}

// A page of a strategy's versions, the latest first.
export function historySchema<T extends z.ZodType>(strategy: T) {
	return z.strictObject({
		versions: z.array(versionedSchema(strategy)),
		next: z.string().nullable(),
	});
}

// What is being edited of a strategy, saved as it is typed until it is published as its next
// version: the version it was started from (null for one never published), and who saved it
// last, when. Not held to the strategy's limits.
export function draftSchema<T extends z.ZodType>(strategy: T) {
	return z.strictObject({
		strategy,
		basedOn: z.string().nullable(),
		updatedBy: z.string(),
		updatedAt: z.int(),
	});
}

export const StrategyDraftSchema = draftSchema(StrategySchema);
export type StrategyDraft = z.infer<typeof StrategyDraftSchema>;
export const MemberStrategyDraftSchema = draftSchema(MemberStrategySchema);
export type MemberStrategyDraft = z.infer<typeof MemberStrategyDraftSchema>;

export const VersionedStrategySchema = versionedSchema(StrategySchema);
export type VersionedStrategy = z.infer<typeof VersionedStrategySchema>;
export const VersionedMemberStrategySchema = versionedSchema(MemberStrategySchema);
export type VersionedMemberStrategy = z.infer<typeof VersionedMemberStrategySchema>;

// What one writing task reads: the org's strategy and the member's merged, cut to the task.
export const BriefSchema = z.strictObject({
	task: z.enum(TASKS),
	positioning: PositioningSchema,
	audiences: z.array(AudienceSchema),
	messaging: MessagingSchema,
	pillars: z.array(PillarSchema),
	voice: VoiceSchema,
	style: StyleSchema,
	examples: z.array(ExampleSchema),
	goals: z.array(GoalSchema),
	channels: z.array(ChannelNoteSchema),
	designSystem: z.array(z.string()),
	author: z
		.strictObject({
			role: z.string().nullable(),
			expertise: z.array(z.string()),
			facts: z.array(FactSchema),
			goals: z.array(z.enum(AIMS)),
			instructions: z.string().nullable(),
		})
		.nullable(),
});
export type Brief = z.infer<typeof BriefSchema>;

// What a text misses of its brief, and where, in characters.
export const FindingSchema = z.strictObject({
	kind: z.enum([
		"avoided-word",
		"preferred-term",
		"too-long",
		"too-many-hashtags",
		"emoji",
		"link",
		"mention",
	]),
	says: z.string(),
	span: z.strictObject({ from: z.int(), to: z.int() }).nullable(),
});
export type Finding = z.infer<typeof FindingSchema>;
