import { describe, expect, it } from "vitest";

import { ChatViewSchema } from "@/app/chats";

// What every message has, none of it set: a message of the user's with no tool, nothing sent
// with it, nothing referenced, no compaction.
const plain = {
	chatId: "c",
	toolInput: null,
	toolStatus: null,
	toolOutput: null,
	proposalId: null,
	images: [],
	files: [],
	page: null,
	attachments: [],
	compacted: null,
};

// A chat with the agent as the app answers it to the window and through MCP (src-tauri/src/state.rs,
// `ChatView`): the user's question with a screenshot and the page open in Chrome, a tool the agent
// called, its answer, then the chat compacted to a summary.
const view = {
	chat: { id: "c", title: "Which leads posted today?", createdAt: 1, updatedAt: 5 },
	messages: [
		{
			...plain,
			id: "m1",
			role: "user",
			text: "Which leads posted today?",
			images: [{ id: "i1", mediaType: "image/png" }],
			page: { title: "Jane Doe | LinkedIn", url: "https://www.linkedin.com/in/jane-doe/" },
			createdAt: 1,
		},
		{
			...plain,
			id: "m2",
			role: "tool",
			text: "get_activity",
			toolInput: { since: 0, kinds: ["post"] },
			toolStatus: "done",
			toolOutput: '{"activities":[]}',
			createdAt: 2,
		},
		{
			...plain,
			id: "m3",
			role: "claude",
			text: "None of your leads posted today.",
			createdAt: 3,
		},
		{ ...plain, id: "m4", role: "user", text: "/compact", createdAt: 4 },
		{
			...plain,
			id: "m5",
			role: "compaction",
			text: "1. Primary request: which leads posted today. None did.",
			compacted: { before: 26666, after: 6760 },
			createdAt: 5,
		},
	],
	answering: false,
};

describe("ChatViewSchema", () => {
	it("reads a chat with its messages", () => {
		expect(ChatViewSchema.parse(view)).toEqual(view);
	});

	it("reads a new chat, untitled until the user writes in it", () => {
		const fresh = { chat: { ...view.chat, title: null }, messages: [], answering: false };
		expect(ChatViewSchema.parse(fresh)).toEqual(fresh);
	});

	it("refuses a role it does not know, so a rename on the native side fails loudly", () => {
		const renamed = { ...view, messages: [{ ...view.messages.at(0), role: "assistant" }] };
		expect(ChatViewSchema.safeParse(renamed).success).toBe(false);
	});
});
