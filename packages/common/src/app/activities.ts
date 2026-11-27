import { z } from "zod";

import { IMPORTANCES, KINDS, PROPOSAL_STATUSES, REACTIONS } from "@/app/enums";
import { StageSchema } from "@/app/stages";
import { ActivityIdSchema, LeadIdSchema, ProposalIdSchema } from "@/ids";

// A lead's activity as the desktop app answers it, to the window and through MCP alike; mirrors
// `Activity` in src-tauri/src/models/activities.rs.

// What a comment is on: the post, its text and its author.
const TargetSchema = z.strictObject({
	url: z.string(),
	text: z.string().nullable(),
	author: z.string().nullable(),
	authorPicture: z.string().nullable(),
	// The author's LinkedIn page, a person's or a company's.
	authorUrl: z.string().nullable(),
});

export type Target = z.infer<typeof TargetSchema>;

// What a post shows besides its text, read from its Apify item; mirrors `Media` in
// src-tauri/src/media.rs. Its pictures in order (`photo`s, a `video`'s cover, a document's
// `page`s), and the card of what it links to: an article, a job or the document itself. Every
// picture link is LinkedIn's, signed: one that expired is left out on the native side.
const MediaSchema = z.strictObject({
	images: z.array(
		z.strictObject({
			kind: z.enum(["photo", "video", "page"]),
			url: z.string(),
			width: z.int().nullable(),
			height: z.int().nullable(),
		}),
	),
	card: z
		.strictObject({
			kind: z.enum(["article", "job", "document"]),
			title: z.string(),
			// The site ("youtube.com"), or for a job who hires and where.
			subtitle: z.string().nullable(),
			// Where it opens; null for a document, which opens on the post.
			url: z.string().nullable(),
			// An article's preview, a job's company logo.
			image: z.string().nullable(),
		})
		.nullable(),
});

export type Media = z.infer<typeof MediaSchema>;
export type MediaImage = Media["images"][number];
export type MediaCard = NonNullable<Media["card"]>;

export const ActivitySchema = z.strictObject({
	id: ActivityIdSchema,
	leadId: LeadIdSchema,
	leadName: z.string().nullable(),
	leadUrl: z.string(),
	leadPicture: z.string().nullable(),
	// The lead's stage (docs/warm.md), shown as its coloured icon beside their name; null until
	// first decided.
	leadStage: StageSchema.nullable(),
	// The names of the org's lead tags on the lead, in the order the tags were added: who the
	// lead is ("Decision maker"), beside the activity's own `tags`; [] for an untagged lead.
	leadTags: z.array(z.string()),
	kind: z.enum(KINDS),
	url: z.string(),
	text: z.string().nullable(),
	occurredAt: z.int().nullable(),
	target: TargetSchema.nullable(),
	// What the post shows besides its text: the lead's own post's, or for a comment or a repost,
	// the post it is on (its target).
	media: MediaSchema,
	// What a post is about, in one or two Arabic sentences, written with its proposal; null for a
	// comment, and until the proposal is written.
	summary: z.string().nullable(),
	// How much it matters to the user, ranked with its proposal; null until the proposal is
	// written, and for one written before importance existed.
	importance: z.enum(IMPORTANCES).nullable(),
	// The names of the user's tags Claude attached to it with its proposal, in the order the user
	// added them: ["Job post"], or [] when none fits.
	tags: z.array(z.string()),
	// How a post is doing (for a repost, the original's), as a run last counted it: its reactions
	// in all, comments and reposts, and its reactions by kind, the most given first. Null for a
	// comment, and for a post collected without counts.
	engagement: z
		.strictObject({
			reactions: z.int(),
			comments: z.int(),
			shares: z.int(),
			kinds: z.array(z.strictObject({ reaction: z.enum(REACTIONS), count: z.int() })),
			countedAt: z.int(),
		})
		.nullable(),
	createdAt: z.int(),
	// When the user settled it, having engaged with it or chosen not to; null while it waits in
	// their review.
	settledAt: z.int().nullable(),
	// Until when the user snoozed it out of their review, in milliseconds: back in it on its own
	// then. Null for one never snoozed, or woken since.
	snoozedUntil: z.int().nullable(),
	// When the user archived it out of their review, onto To review's Archived tab; null for one
	// in it.
	archivedAt: z.int().nullable(),
	// The proposal answering it, and where it stands; both null when it has none.
	proposalId: ProposalIdSchema.nullable(),
	proposalStatus: z.enum(PROPOSAL_STATUSES).nullable(),
});

export type Activity = z.infer<typeof ActivitySchema>;
// A post's reaction, comment and share counts. Not to be confused with an `Engagement`
// (engagements.ts), one thing done on LinkedIn.
export type EngagementCounts = NonNullable<Activity["engagement"]>;
