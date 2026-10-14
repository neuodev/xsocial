import { z } from "zod";

// Chats with the Xsocial agent as the desktop app answers them, to the window (its commands) and
// to the extension's panel (its MCP chat tools) alike; mirrors src-tauri/src/models/chats.rs and
// messages.rs.

// A conversation with the Xsocial agent.
export const ChatSchema = z.strictObject({
	id: z.string(),
	// The start of its first message; null until the user writes in it.
	title: z.string().nullable(),
	createdAt: z.int(),
	updatedAt: z.int(),
});

export type Chat = z.infer<typeof ChatSchema>;

export const MessageSchema = z.strictObject({
	id: z.string(),
	chatId: z.string(),
	// `claude`: the agent's answer; `error`: why it could not answer the message before it;
	// `tool`: a tool it called while answering, whose name is the text.
	role: z.enum(["user", "claude", "error", "tool"]),
	text: z.string(),
	// What the agent gave the tool, any JSON; only for a tool. Shown as it is, never interpreted.
	toolInput: z.json().nullable(),
	// Only for a tool.
	toolStatus: z.enum(["running", "done", "failed"]).nullable(),
	// What the tool returned, as text (its JSON, or why it failed); only for a tool once it
	// returned, and null for one recorded before the app kept it.
	toolOutput: z.string().nullable(),
	// The proposal it carries, shown as its card.
	proposalId: z.string().nullable(),
	createdAt: z.int(),
});

export type Message = z.infer<typeof MessageSchema>;

// A chat with its messages, oldest first; mirrors `ChatView` in src-tauri/src/state.rs.
export const ChatViewSchema = z.strictObject({
	chat: ChatSchema,
	messages: z.array(MessageSchema),
	// Claude is answering the last message now.
	answering: z.boolean(),
});

export type ChatView = z.infer<typeof ChatViewSchema>;
