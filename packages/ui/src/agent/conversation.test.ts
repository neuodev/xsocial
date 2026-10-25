import type { Message } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { carriedBy, startWith, takenOf } from "@/agent/conversation";
import type { AgentSource } from "@/agent/source";

// A source whose chat "c1" starts, and whose first message is kept or refused by `refuse`,
// writing down each call it is asked to make.
function sourceOf(refuse: boolean): { source: AgentSource; calls: string[] } {
	const calls: string[] = [];
	const message: Message = {
		id: "m1",
		chatId: "c1",
		role: "user",
		text: "Who is this?",
		proposalId: null,
		page: null,
		images: [],
		files: [],
		attachments: [],
		toolInput: null,
		toolStatus: null,
		toolOutput: null,
		createdAt: 0,
	};
	const source: AgentSource = {
		chats: async () => [],
		startChat: async () => {
			calls.push("startChat");
			return { id: "c1", title: null, createdAt: 0, updatedAt: 0 };
		},
		chat: async () => null,
		sendMessage: async ({ chatId }) => {
			calls.push(`sendMessage ${chatId}`);
			if (refuse) throw new Error("The API could not be reached.");
			return message;
		},
		messageImage: async () => ({ mediaType: "image/png", data: "" }),
		deleteChat: async (id) => {
			calls.push(`deleteChat ${id}`);
			return true;
		},
		searchReferences: async () => ({ found: [], next: null }),
		openLink: async () => undefined,
		openFile: async () => undefined,
		onChange: () => () => undefined,
		report: () => undefined,
		Proposal: () => null,
		ChatActions: () => null,
		open: null,
		useMentions: () => [],
	};
	return { source, calls };
}

describe("startWith", () => {
	const first = {
		text: "Who is this?",
		proposalId: null,
		attachments: [],
		mentions: [],
		images: [],
		files: [],
	};

	it("starts the chat with its first message", async () => {
		const { source, calls } = sourceOf(false);

		expect(await startWith(source, first)).toBe("c1");
		expect(calls).toEqual(["startChat", "sendMessage c1"]);
	});

	it("deletes the chat again when its first message is refused, saying why", async () => {
		const { source, calls } = sourceOf(true);

		await expect(startWith(source, first)).rejects.toThrow("The API could not be reached.");
		expect(calls).toEqual(["startChat", "sendMessage c1", "deleteChat c1"]);
	});
});

describe("carriedBy", () => {
	it("sends the ideas and posts a message references, and its mentions", () => {
		expect(carriedBy("@[A](idea:i1) on @[Jane Doe | LinkedIn](page:page)")).toEqual({
			attachments: [{ kind: "idea", id: "i1" }],
			mentions: ["page"],
		});
		expect(carriedBy("Hi")).toEqual({ attachments: [], mentions: [] });
	});
});

// A file of `name` and `type`, as the system hands it.
function file(name: string, type: string): File {
	return new File(["x"], name, { type });
}

describe("takenOf", () => {
	it("takes the images that fit, in order, and says why each other is left out", () => {
		const some = takenOf([file("a.png", "image/png"), file("b.pdf", "application/pdf")], 10);
		expect(some.taken.map((each) => each.name)).toEqual(["a.png"]);
		expect(some.refused).toEqual(["b.pdf isn't an image: only images go with a message."]);

		const many = takenOf(
			[file("a.png", "image/png"), file("c.png", "image/png"), file("d.png", "image/png")],
			2,
		);
		expect(many.taken.map((each) => each.name)).toEqual(["a.png", "c.png"]);
		expect(many.refused).toEqual(["A message carries at most 10 images; the rest were left out."]);
		expect(takenOf([file("a.png", "image/png")], 0).taken).toEqual([]);
	});
});
