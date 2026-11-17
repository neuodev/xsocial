import type { ChatView, Message } from "@xsocial/common";
import { ChatIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { merged, sinceOf } from "@/agent/opened";

const CHAT_ID = ChatIdSchema.parse("c1");

/** A message of the chat: `id`, saying `text`, a tool call when given its status. */
function message(id: string, toolStatus: Message["toolStatus"] = null): Message {
	return {
		id,
		chatId: CHAT_ID,
		role: toolStatus === null ? "user" : "tool",
		text: id,
		toolInput: toolStatus === null ? null : {},
		toolStatus,
		toolOutput: null,
		proposalId: null,
		images: [],
		files: [],
		page: null,
		attachments: [],
		compacted: null,
		createdAt: 1,
	};
}

/** The chat holding `messages`, untitled until its first message titles it. */
function viewOf(messages: Message[], title: string | null = null): ChatView {
	return {
		chat: { id: CHAT_ID, title, createdAt: 1, updatedAt: 1 },
		messages,
		answering: true,
	};
}

describe("sinceOf", () => {
	it("names the last message read and the tool calls still running", () => {
		const view = viewOf([message("m1"), message("t2", "running"), message("t3", "done")]);

		expect(sinceOf(view)).toEqual({ after: "t3", refresh: ["t2"] });
	});

	it("names nothing for a chat with no messages, which reads them all", () => {
		expect(sinceOf(viewOf([]))).toEqual({ after: null, refresh: [] });
	});
});

describe("merged", () => {
	it("reads each changed message again in its place, and adds the new after", () => {
		const had = viewOf([message("m1"), message("t2", "running")]);

		const view = merged(had, {
			chat: { ...had.chat, title: "m1" },
			messages: [message("t2", "done"), message("m3")],
			answering: false,
		});

		expect(view.messages.map((shown) => `${shown.id} ${shown.toolStatus}`)).toEqual([
			"m1 null",
			"t2 done",
			"m3 null",
		]);
		expect(view.chat.title).toBe("m1");
		expect(view.answering).toBe(false);
	});

	it("keeps the chat as it was when nothing changed", () => {
		const had = viewOf([message("m1")], "m1");

		const view = merged(had, { chat: had.chat, messages: [], answering: true });

		expect(view).toEqual(had);
	});
});
