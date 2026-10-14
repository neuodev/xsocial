import type { Choice, Proposal } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { steps } from "@/panel/proposals/steps";

const choice: Choice = { id: "c", position: 1, text: "Well said", reason: "Agrees", pick: true };

// A post in review that will get a like and a comment, nothing made yet.
const post: Proposal = {
	id: "p",
	activityId: "a",
	kind: "comment",
	status: "proposed",
	choices: [choice],
	suggestion: { reaction: "like", action: "comment", reason: "Asks a question" },
	plannedReaction: "like",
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

describe("steps", () => {
	it("asks to react, then comment, on a post with choices", () => {
		expect(steps(post)).toEqual([
			{ kind: "react", reaction: "like", done: false },
			{ kind: "comment", choices: [choice], done: false },
		]);
	});

	it("asks to repost a post planned to be, and marks what is made done", () => {
		const reposted = {
			...post,
			choices: [],
			plannedReaction: "celebrate",
			plannedRepost: true,
			reaction: "celebrate",
			reactedAt: 5,
			reactedBy: "user",
		} satisfies Proposal;
		expect(steps(reposted)).toEqual([
			{ kind: "react", reaction: "celebrate", done: true },
			{ kind: "repost", done: false },
		]);
	});

	it("falls back to the suggested reaction when nothing is planned", () => {
		expect(steps({ ...post, plannedReaction: null }).at(0)).toEqual({
			kind: "react",
			reaction: "like",
			done: false,
		});
	});

	it("asks only to comment on a post written before suggestions", () => {
		expect(steps({ ...post, plannedReaction: null, suggestion: null })).toEqual([
			{ kind: "comment", choices: [choice], done: false },
		]);
	});

	it("asks only to reply to a lead's comment", () => {
		const reply = {
			...post,
			kind: "reply",
			suggestion: null,
			plannedReaction: null,
		} satisfies Proposal;
		expect(steps({ ...reply, publishedAt: 9, text: "Thanks", commentedBy: "user" })).toEqual([
			{ kind: "reply", choices: [choice], done: true },
		]);
	});
});
