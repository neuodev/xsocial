import { z } from "zod";

// What a post shows besides its text, as the page showed it, by its kind; mirrors `Media` in
// src-tauri/src/models/refs.rs (not an activity's `Media`, read from Apify in another shape).
// LinkedIn's image links stop working after a few weeks, so an old ref's images may no longer
// load.
//
//   { kind: "image", url: "https://media.licdn.com/…", alt: "graphical user interface" }
//   { kind: "video", coverUrl: "https://media.licdn.com/…" }
//   { kind: "document", title: "Swipe" }
export const RefMediaSchema = z.discriminatedUnion("kind", [
	z.strictObject({ kind: z.literal("image"), url: z.string(), alt: z.string().nullable() }),
	z.strictObject({ kind: z.literal("video"), coverUrl: z.string().nullable() }),
	z.strictObject({ kind: z.literal("document"), title: z.string().nullable() }),
]);
export type RefMedia = z.infer<typeof RefMediaSchema>;

// A LinkedIn post as a page shows it, to save as a ref; mirrors `Post` in
// src-tauri/src/models/refs.rs. Counts are null where the page showed none (LinkedIn hides a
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

// A post the user saved as a reference for their own, as the page last showed it, with their
// note on it; mirrors `Ref` in src-tauri/src/models/refs.rs, which the window and the
// extension's panel both read.
export const RefSchema = PostSchema.extend({
	id: z.string(),
	// Why they saved it, what to take from it; null until they write one.
	note: z.string().nullable(),
	// When the user first saved it, and when a page last showed it to them, saved again.
	createdAt: z.int(),
	updatedAt: z.int(),
});
export type Ref = z.infer<typeof RefSchema>;
