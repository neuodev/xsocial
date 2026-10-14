import { describe, expect, it } from "vitest";

import type { Proposal } from "@/api";
import { type Draft, engageOf, isEmpty, suggested } from "@/components/feed/engage";

// A post Xsocial suggests reacting to with Insightful and commenting on, its pick "Agreed.".
const post: Proposal = {
	id: "p",
	activityId: "a",
	kind: "comment",
	status: "proposed",
	choices: [
		{ id: "c1", position: 1, text: "Agreed.", reason: "Short.", pick: true },
		{ id: "c2", position: 2, text: "Well put.", reason: "Warm.", pick: false },
	],
	suggestion: { reaction: "insightful", action: "comment", reason: "Asks a question." },
	plannedReaction: "insightful",
	plannedRepost: false,
	reactionDueAt: null,
	repostDueAt: null,
	text: null,
	scheduledAt: null,
	publishedAt: null,
	linkedinUrn: null,
	commentedBy: null,
	reaction: null,
	reactedAt: null,
	reactedBy: null,
	repostedAt: null,
	repostedBy: null,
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
});

describe("engageOf and isEmpty", () => {
	it("sends no comment for an editor left blank", () => {
		const draft: Draft = { reaction: "like", repost: false, comment: "  " };
		expect(engageOf(draft)).toEqual({ reaction: "like", repost: false, comment: null });
		expect(isEmpty(draft)).toBe(false);
	});

	it("is empty with no reaction, no repost and no words", () => {
		expect(isEmpty({ reaction: null, repost: false, comment: " " })).toBe(true);
	});
});
