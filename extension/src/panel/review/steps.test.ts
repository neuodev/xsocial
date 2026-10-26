import type { ActivityCard, Choice, Engagement, Proposal } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { steps } from "@/panel/review/steps";

const choice: Choice = { id: "c", position: 1, text: "Well said", reason: "Agrees", pick: true };

// A post Xsocial suggests reacting to with Like and commenting on.
const post: Proposal = {
	id: "p",
	activityId: "a",
	kind: "comment",
	status: "written",
	choices: [choice],
	suggestion: { reaction: "like", action: "comment", reason: "Asks a question" },
	error: null,
	createdAt: 1,
	updatedAt: 1,
};

const like: Engagement = {
	id: "e1",
	activityId: "a",
	part: "reaction",
	reaction: "like",
	linkedinUrn: null,
	source: "extension",
	madeAt: 5,
	undoneAt: null,
	createdAt: 5,
};

const comment: Engagement = {
	id: "e2",
	activityId: "a",
	part: "comment",
	text: "Thanks!",
	linkedinUrn: null,
	source: "extension",
	madeAt: 6,
	undoneAt: null,
	createdAt: 6,
};

// The card of a lead's post with `proposal` and `engagements`, nothing scheduled.
function card(proposal: Proposal | null, engagements: Engagement[] = []): ActivityCard {
	return {
		activity: {
			id: "a",
			leadId: "l",
			leadName: "Jane Doe",
			leadUrl: "https://www.linkedin.com/in/jane-doe",
			leadPicture: null,
			kind: "post",
			url: "https://www.linkedin.com/feed/update/urn:li:activity:1",
			text: "We're hiring!",
			occurredAt: 1,
			target: null,
			media: { images: [], card: null },
			summary: null,
			importance: null,
			tags: [],
			engagement: null,
			createdAt: 1,
			settledAt: null,
			snoozedUntil: null,
			archivedAt: null,
			proposalId: proposal?.id ?? null,
			proposalStatus: proposal?.status ?? null,
		},
		proposal,
		schedules: [],
		engagements,
		responses: [],
	};
}

describe("steps", () => {
	it("asks to react, then comment, on a post with choices", () => {
		expect(steps(card(post))).toEqual([
			{ kind: "react", reaction: "like", done: false },
			{ kind: "comment", choices: [choice], done: false },
		]);
	});

	it("asks to repost a post Xsocial suggests reposting, and marks done any reaction given", () => {
		const repost: Proposal = {
			...post,
			choices: [],
			suggestion: { reaction: "celebrate", action: "repost", reason: "Useful" },
		};
		expect(steps(card(repost, [like]))).toEqual([
			{ kind: "react", reaction: "celebrate", done: true },
			{ kind: "repost", done: false },
		]);
	});

	it("leaves the reaction to do once it was taken back", () => {
		expect(steps(card(post, [{ ...like, undoneAt: 9 }])).at(0)).toEqual({
			kind: "react",
			reaction: "like",
			done: false,
		});
	});

	it("asks only to comment on a post written before suggestions", () => {
		expect(steps(card({ ...post, suggestion: null }, [comment]))).toEqual([
			{ kind: "comment", choices: [choice], done: true },
		]);
	});

	it("asks only to reply to a lead's comment", () => {
		const reply: Proposal = { ...post, kind: "reply", suggestion: null };
		expect(steps(card(reply, [comment]))).toEqual([
			{ kind: "reply", choices: [choice], done: true },
		]);
	});

	it("asks nothing while Claude has proposed nothing, or is still writing", () => {
		expect(steps(card(null))).toEqual([]);
		expect(steps(card({ ...post, status: "writing", choices: [] }))).toEqual([]);
	});
});
