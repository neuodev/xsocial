import { z } from "zod";

import {
	ActivityIdSchema,
	AssetIdSchema,
	ContentTagIdSchema,
	RefIdSchema,
	UserIdSchema,
} from "@/ids";

// What a post shows besides its text, as the page showed it, by its kind; mirrors `Media` in
// packages/core/src/refs.rs (not an activity's `Media`, read from Apify in another shape).
// LinkedIn's image links stop working after a few weeks, so a ref keeps each picture's copy in
// the org's library (`assetId`), shown in its place; null for one not copied.
//
//   { kind: "image", url: "https://media.licdn.com/…", alt: "graphical user interface",
//     assetId: "0192f3a1-…" }
//   { kind: "video", coverUrl: "https://media.licdn.com/…", assetId: null }
//   { kind: "document", title: "Swipe" }
export const RefMediaSchema = z.discriminatedUnion("kind", [
	z.strictObject({
		kind: z.literal("image"),
		url: z.string(),
		alt: z.string().nullable(),
		assetId: z.string().nullable(),
	}),
	z.strictObject({
		kind: z.literal("video"),
		coverUrl: z.string().nullable(),
		assetId: z.string().nullable(),
	}),
	z.strictObject({ kind: z.literal("document"), title: z.string().nullable() }),
]);
export type RefMedia = z.infer<typeof RefMediaSchema>;

// A LinkedIn post as a page shows it, to save as a ref; mirrors `Post` in
// packages/core/src/refs.rs. Counts are null where the page showed none (LinkedIn hides a
// zero); `posted` is about when, as precise as the page said it ("2d": a day).
//
//   { urn: "urn:li:activity:7517177661505503232",
//     url: "https://www.linkedin.com/feed/update/urn:li:activity:7517177661505503232/",
//     author: { name: "Recruitera", url: "…", pictureUrl: "…", headline: "5,818 followers" },
//     context: null, text: "So, have you checked us out yet? 👀\n\n…",
//     media: [{ kind: "image", url: "…", alt: "graphical user interface, application" }],
//     counts: { reactions: 6, comments: null, reposts: 1 },
//     posted: { at: 1792071206994, precision: 86400000 },
//     pageUrl: "https://www.linkedin.com/company/recruitera-ai/posts/" }
export const PostSchema = z.strictObject({
	urn: z.string(),
	url: z.string(),
	author: z.strictObject({
		name: z.string().nullable(),
		// Their profile or company page.
		url: z.string().nullable(),
		pictureUrl: z.string().nullable(),
		// The line under their name: a person's headline, a company's followers.
		headline: z.string().nullable(),
	}),
	// Why the page showed it, as the line above it says: "Recruitera reposted this".
	context: z.string().nullable(),
	text: z.string().nullable(),
	media: z.array(RefMediaSchema),
	counts: z.strictObject({
		reactions: z.int().nullable(),
		comments: z.int().nullable(),
		reposts: z.int().nullable(),
	}),
	posted: z.strictObject({ at: z.int(), precision: z.int() }).nullable(),
	// The page it was saved from.
	pageUrl: z.string(),
});
export type Post = z.infer<typeof PostSchema>;

// What a ref is: anyone's LinkedIn post, a web page, a quote or a thought, or a file of the
// library of any kind (a screenshot of a post, a video, a PDF).
export const REF_KINDS = ["linkedin-post", "link", "text", "file"] as const;
export type RefKind = (typeof REF_KINDS)[number];

// A file ref's file, as the library holds it (`RefFile` in packages/core/src/refs.rs): its name,
// what it is by its type (an image, a video, any other file), its type, and its size in bytes.
//
//   { name: "pricing.png", kind: "image", mime: "image/png", bytes: 48213 }
export const RefFileSchema = z.strictObject({
	name: z.string(),
	kind: z.enum(["image", "video", "file"]),
	mime: z.string(),
	bytes: z.int(),
});
export type RefFile = z.infer<typeof RefFileSchema>;

// One of the org's content tags, on its ideas, refs and assets (`ContentTag` in
// packages/core/src/ideas.rs).
export const ContentTagSchema = z.strictObject({
	id: ContentTagIdSchema,
	name: z.string(),
	createdAt: z.int(),
});
export type ContentTag = z.infer<typeof ContentTagSchema>;

// What the org saved to learn from for its own posts, of any kind; mirrors `Ref` in
// packages/core/src/refs.rs, which the window, the extension's panel and Claude all read. What
// only a post has is empty for a link or a text, and what only a link has, for the others:
//
//   a post's:  { kind: "linkedin-post", urn: "urn:li:activity:…", url: "…", author: { … },
//                context: "Jane Doe commented on this", text: "…", media: […], counts: { … },
//                posted: { … }, pageUrl: "…" (where the extension saved it), activityId: "…"
//                (the lead's activity it was saved from), … }
//   a link's:  { kind: "link", url: "https://acme.com/hiring", text: "How we hire" (its
//                description), title: "Hiring at Acme", site: "Acme", imageUrl: "…",
//                pageLength: 12400 (characters of its page kept, to read again), … }
//   a text's:  { kind: "text", text: "Hire slowly, fire fast.", url: null (or its source), … }
//   a file's:  { kind: "file", assetId: "…" (in the library), file: { name: "pricing.png",
//                kind: "image", … }, title: "Stripe's pricing page", url:
//                "https://stripe.com/pricing" (an address it goes with), source: "Stripe's blog"
//                (where it comes from), these three as the user says them }
//
// and each: its note (why it was saved, what to take from it), its tags, who saved it first,
// and when it was saved and last brought up to date.
export const RefSchema = z.strictObject({
	id: RefIdSchema,
	kind: z.enum(REF_KINDS),
	urn: z.string().nullable(),
	url: z.string().nullable(),
	assetId: AssetIdSchema.nullable(),
	file: RefFileSchema.nullable(),
	source: z.string().nullable(),
	author: PostSchema.shape.author,
	context: z.string().nullable(),
	text: z.string().nullable(),
	media: z.array(RefMediaSchema),
	counts: PostSchema.shape.counts,
	posted: PostSchema.shape.posted,
	title: z.string().nullable(),
	site: z.string().nullable(),
	imageUrl: z.string().nullable(),
	pageLength: z.int().nullable(),
	pageUrl: z.string().nullable(),
	activityId: ActivityIdSchema.nullable(),
	note: z.string().nullable(),
	tags: z.array(ContentTagSchema),
	savedBy: UserIdSchema,
	createdAt: z.int(),
	updatedAt: z.int(),
});
export type Ref = z.infer<typeof RefSchema>;
