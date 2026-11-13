import { describe, expect, it } from "vitest";

import type { Proposal } from "@/app/proposals";
import { type Draft, engageOf, isEmpty, partsOf, suggested } from "@/engage";
import { ActivityIdSchema, ProposalIdSchema } from "@/ids";

// A post Xsocial suggests reacting to with Insightful and commenting on, its pick "Agreed.".
const post: Proposal = {
	id: ProposalIdSchema.parse("p"),
	activityId: ActivityIdSchema.parse("a"),
	kind: "comment",
	status: "written",
	choices: [
		{ id: "c1", position: 1, text: "Agreed.", reason: "Short.", pick: true },
		{ id: "c2", position: 2, text: "Well put.", reason: "Warm.", pick: false },
	],
	suggestion: { reaction: "insightful", action: "comment", reason: "Asks a question." },
	error: null,
	createdAt: 1,
	updatedAt: 1,
};

describe("suggested", () => {
	it("starts a post from the suggested reaction and Xsocial's pick", () => {
		expect(suggested(post)).toEqual({ reaction: "insightful", repost: false, comment: "Agreed." });
	});

	it("starts a post Xsocial suggests reposting with the repost and no comment", () => {
		const repost: Proposal = {
			...post,
			choices: [],
			suggestion: { reaction: "like", action: "repost", reason: "Useful." },
		};
		expect(suggested(repost)).toEqual({ reaction: "like", repost: true, comment: "" });
	});

	it("starts a reply from Xsocial's pick alone", () => {
		const reply: Proposal = { ...post, kind: "reply", suggestion: null };
		expect(suggested(reply)).toEqual({ reaction: null, repost: false, comment: "Agreed." });
	});

	it("starts a post written before suggestions from its pick alone", () => {
		const older: Proposal = { ...post, suggestion: null };
		expect(suggested(older)).toEqual({ reaction: null, repost: false, comment: "Agreed." });
	});

	it("starts with no comment when Xsocial picked none", () => {
		const unpicked: Proposal = { ...post, kind: "reply", choices: [] };
		expect(suggested(unpicked)).toEqual({ reaction: null, repost: false, comment: "" });
	});
});

describe("engageOf and isEmpty", () => {
	it("sends no comment for an editor left blank", () => {
		const draft: Draft = { reaction: "like", repost: false, comment: "  " };
		expect(engageOf(draft)).toEqual({ reaction: "like", repost: false, comment: null });
		expect(isEmpty(draft)).toBe(false);
	});

	it("sends the comment as written", () => {
		const draft: Draft = { reaction: null, repost: false, comment: "Thanks!" };
		expect(engageOf(draft)).toEqual({ reaction: null, repost: false, comment: "Thanks!" });
	});

	it("is empty with no reaction, no repost and no words", () => {
		expect(isEmpty({ reaction: null, repost: false, comment: " " })).toBe(true);
	});
});

describe("partsOf", () => {
	it("lists the reaction, the repost, then the comment trimmed, as the app schedules them", () => {
		expect(partsOf({ reaction: "like", repost: true, comment: " Nice! " })).toEqual([
			{ part: "reaction", reaction: "like" },
			{ part: "repost" },
			{ part: "comment", text: "Nice!" },
		]);
	});

	it("lists a reply's comment alone", () => {
		expect(partsOf({ reaction: null, repost: false, comment: "Hi" })).toEqual([
			{ part: "comment", text: "Hi" },
		]);
	});

	it("lists nothing for nothing to send, or a comment of only spaces", () => {
		expect(partsOf({ reaction: null, repost: false, comment: null })).toEqual([]);
		expect(partsOf({ reaction: null, repost: false, comment: "  " })).toEqual([]);
	});
});
