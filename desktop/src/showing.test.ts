import type { Attachment } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { pageOf, whereShown } from "@/showing";

type Post = Extract<Attachment, { kind: "publication" }>;

// A post's snapshot, where it stood `status`.
function post(status: Post["status"]): Post {
	return {
		kind: "publication",
		id: "g1",
		status,
		content: "Hiring is a team sport.",
		channels: [],
		scheduledAt: null,
		firstComment: null,
		files: [],
		tags: [],
		takenAt: 1,
	};
}

describe("where a card opens", () => {
	it("opens an idea on the board", () => {
		const idea: Extract<Attachment, { kind: "idea" }> = {
			kind: "idea",
			id: "i1",
			body: "Hi",
			tags: [],
			takenAt: 1,
		};
		expect(pageOf(idea)).toBe("ideas");
	});

	it("opens a post on the page that lists it where it stood", () => {
		expect(pageOf(post("draft"))).toBe("drafts");
		expect(pageOf(post("scheduled"))).toBe("scheduled");
		expect(pageOf(post("processing"))).toBe("scheduled");
		expect(pageOf(post("published"))).toBe("published");
		expect(pageOf(post("failed"))).toBe("published");
	});
});

describe("whereShown", () => {
	it("opens an issue on Work's All issues, a lead on All leads, the rest in Content", () => {
		expect(whereShown("all")).toEqual({ screen: "work", page: "all" });
		expect(whereShown("leads")).toEqual({ screen: "leads", page: "leads" });
		expect(whereShown("drafts")).toEqual({ screen: "content", page: "drafts" });
	});
});
