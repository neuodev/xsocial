import { describe, expect, it } from "vitest";

import { ChatViewSchema } from "@/app/chats";

// A chat with the agent as the app answers it to the window and through MCP (src-tauri/src/state.rs,
// `ChatView`): the user's question with a screenshot and the page open in Chrome, a tool the agent
// called, and its answer.
const view = {
	chat: { id: "c", title: "Which leads posted today?", createdAt: 1, updatedAt: 3 },
	messages: [
		{
			id: "m1",
			chatId: "c",
			role: "user",
			text: "Which leads posted today?",
			toolInput: null,
			toolStatus: null,
			toolOutput: null,
			proposalId: null,
			images: [{ id: "i1", mediaType: "image/png" }],
			page: { title: "Jane Doe | LinkedIn", url: "https://www.linkedin.com/in/jane-doe/" },
			createdAt: 1,
		},
		{
			id: "m2",
			chatId: "c",
			role: "tool",
			text: "get_activity",
			toolInput: { since: 0, kinds: ["post"] },
			toolStatus: "done",
			toolOutput: '{"activities":[]}',
			proposalId: null,
			images: [],
			page: null,
			createdAt: 2,
		},
		{
			id: "m3",
			chatId: "c",
			role: "claude",
			text: "None of your leads posted today.",
			toolInput: null,
			toolStatus: null,
			toolOutput: null,
			proposalId: null,
			images: [],
			page: null,
			createdAt: 3,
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
