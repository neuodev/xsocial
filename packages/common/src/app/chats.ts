import { z } from "zod";

import { ChatIdSchema, ProposalIdSchema } from "@/ids";

// Chats with the Xsocial agent as the desktop app answers them, to the window (its commands) and
// to the extension's panel (its MCP chat tools) alike; mirrors src-tauri/src/models/chats.rs and
// messages.rs.

// A conversation with the Xsocial agent.
export const ChatSchema = z.strictObject({
	id: ChatIdSchema,
	// The start of its first message; null until the user writes in it.
	title: z.string().nullable(),
	createdAt: z.int(),
	updatedAt: z.int(),
});

export type Chat = z.infer<typeof ChatSchema>;

// Something a message references, as it stood when sent (`Attachment` in
// packages/core/src/messages.rs): an idea's text and tags, or a publication's status, text,
// channels, time, first comment, files and tags. A snapshot: it shows as sent, whatever came of
// it since. Its `id` is the original's, which the agent acts on.
// What a message references besides ideas and posts: a lead, a file of the library, a channel,
// a member, a setting, the strategy (whole, a section or a field).
export const SNAPSHOT_KINDS = [
	"lead",
	"asset",
	"channel",
	"member",
	"setting",
	"strategy",
] as const;

// Everything a message can reference, by kind.
export const REFERABLE_KINDS = ["idea", "publication", ...SNAPSHOT_KINDS] as const;
export type ReferableKind = (typeof REFERABLE_KINDS)[number];

export const AttachmentSchema = z.discriminatedUnion("kind", [
	z.strictObject({
		kind: z.literal("idea"),
		id: z.string(),
		body: z.string(),
		tags: z.array(z.string()),
		takenAt: z.int(),
	}),
	z.strictObject({
		kind: z.literal("publication"),
		id: z.string(),
		status: z.enum([
			"draft",
			"scheduled",
			"pending",
			"processing",
			"published",
			"partially-published",
			"failed",
		]),
		content: z.string(),
		channels: z.array(z.string()),
		scheduledAt: z.int().nullable(),
		firstComment: z.string().nullable(),
		files: z.array(z.string()),
		tags: z.array(z.string()),
		takenAt: z.int(),
	}),
	// Anything else, by its kind (`Snapshot` in packages/core/src/messages.rs): what its chip
	// says, and what it held then, as JSON.
	//   { kind: "strategy", id: "voice.tone", title: "Voice › Tone", data: […], takenAt: … }
	z.strictObject({
		kind: z.enum(SNAPSHOT_KINDS),
		id: z.string(),
		title: z.string(),
		data: z.json(),
		takenAt: z.int(),
	}),
]);

export type Attachment = z.infer<typeof AttachmentSchema>;

// Something a message can reference, as "@" finds it (`Found` in
// src-tauri/src/state/references.rs): an idea, a post, a lead, …, what its chip says as `title`,
// and a line saying more as `detail` (an idea's tags, a post's status).
export const ReferableSchema = z.strictObject({
	kind: z.enum(REFERABLE_KINDS),
	id: z.string(),
	title: z.string(),
	detail: z.string().nullable(),
});

export type Referable = z.infer<typeof ReferableSchema>;

// A page of what "@" found (`ReferencePage` in src-tauri/src/state/references.rs), and where the
// next starts, to ask for it from; null after the last, and searching every kind (one page).
//   { found: [{ kind: "lead", id: "l1", … }], next: "l11" }
export const ReferencePageSchema = z.strictObject({
	found: z.array(ReferableSchema),
	next: z.string().nullable(),
});

export type ReferencePage = z.infer<typeof ReferencePageSchema>;

export const MessageSchema = z.strictObject({
	id: z.string(),
	chatId: ChatIdSchema,
	// `claude`: the agent's answer; `error`: why it could not answer the message before it;
	// `tool`: a tool it called while answering, whose name is the text; `compaction`: the chat so
	// far compacted (`/compact`), the text its summary, which the agent goes on from.
	role: z.enum(["user", "claude", "error", "tool", "compaction"]),
	text: z.string(),
	// What the agent gave the tool, any JSON; only for a tool. Shown as it is, never interpreted.
	toolInput: z.json().nullable(),
	// Only for a tool.
	toolStatus: z.enum(["running", "done", "failed"]).nullable(),
	// What the tool returned, as text (its JSON, or why it failed); only for a tool once it
	// returned, and null for one recorded before the app kept it.
	toolOutput: z.string().nullable(),
	// The proposal it carries, shown as its card.
	proposalId: ProposalIdSchema.nullable(),
	// The images the user sent with it, in order, without their bytes (read each with
	// `MessageImageSchema`'s command or tool); none for any other message.
	images: z.array(z.strictObject({ id: z.string(), mediaType: z.string() })),
	// The files the user sent with it, in order, without their bytes, which its text names by
	// place (`@[Q3 deck.pdf](file:0)`); none for any other message.
	files: z.array(
		z.strictObject({
			id: z.string(),
			name: z.string(),
			mediaType: z.string(),
			bytes: z.int(),
		}),
	),
	// The page open in Chrome the user sent with it (@page in the extension's panel), by its title
	// and address; null for any other message.
	page: z.strictObject({ title: z.string(), url: z.string() }).nullable(),
	// What it references, each as it stood then (at most 10): on the user's message, the ideas and
	// posts named in its text (`@[Why we hire slowly](idea:i1)`); on a tool call, what the tool
	// made or read (the post it drafted). None for any other.
	attachments: z.array(AttachmentSchema),
	// For a compaction, how many tokens the chat held before it, and its summary after:
	// `{ before: 26666, after: 6760 }`; null for any other message.
	compacted: z.strictObject({ before: z.int(), after: z.int() }).nullable(),
	createdAt: z.int(),
});

export type Message = z.infer<typeof MessageSchema>;

// One image sent with a message, with its bytes in base64; mirrors `MessageImage` in
// src-tauri/src/state.rs. `data:${mediaType};base64,${data}` shows it.
export const MessageImageSchema = z.strictObject({
	mediaType: z.string(),
	data: z.string(),
});

export type MessageImage = z.infer<typeof MessageImageSchema>;

// A chat with its messages, oldest first; mirrors `ChatView` in src-tauri/src/state.rs.
export const ChatViewSchema = z.strictObject({
	chat: ChatSchema,
	messages: z.array(MessageSchema),
	// Claude is answering the last message now.
	answering: z.boolean(),
});

export type ChatView = z.infer<typeof ChatViewSchema>;

/**
 * What a reader of a chat already has, to read only what changed since: the id of the last
 * message it has (null for none, which reads them all), and the ids of its tool calls still
 * running, which a tool's end changes in place. Mirrors `ChatSince` in
 * src-tauri/src/remote/chats.rs.
 */
export type ChatSince = { after: string | null; refresh: string[] };

/**
 * What changed in a chat since a reader last read it: the chat as it stands (its title), the
 * messages after the last it had and those it asked for again, oldest first, to merge into what
 * it has; and whether Claude is answering in it now. Mirrors `ChatChanges` in
 * src-tauri/src/state.rs.
 */
export const ChatChangesSchema = z.strictObject({
	chat: ChatSchema,
	messages: z.array(MessageSchema),
	answering: z.boolean(),
});

export type ChatChanges = z.infer<typeof ChatChangesSchema>;
