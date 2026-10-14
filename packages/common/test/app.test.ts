import { describe, expect, it } from "vitest";

import { REACTIONS } from "@/app/enums";
import { ProposalCardSchema } from "@/app/proposals";

// A proposal for a lead's post with the post it answers, as the app answers it to the window and
// through MCP (src-tauri/src/state.rs, `ProposalCard`).
const card = {
	proposal: {
		id: "p",
		activityId: "a",
		kind: "comment",
		status: "proposed",
		choices: [{ id: "c", position: 1, text: "Well said", reason: "Agrees", pick: true }],
		suggestion: { reaction: "insightful", action: "comment", reason: "Asks a question" },
		plannedReaction: "insightful",
		plannedRepost: false,
		reactionDueAt: null,
		repostDueAt: null,
		text: null,
		scheduledAt: null,
		publishedAt: null,
		linkedinUrn: null,
		commentedBy: null,
		reaction: "like",
		reactedAt: 5,
		reactedBy: "user",
		repostedAt: null,
		repostedBy: null,
		error: null,
		createdAt: 1,
		updatedAt: 5,
	},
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
		engagement: {
			reactions: 3,
			comments: 1,
			shares: 0,
			kinds: [{ reaction: "like", count: 3 }],
			countedAt: 1,
		},
		createdAt: 1,
		seenAt: null,
		proposalId: "p",
		proposalStatus: "proposed",
	},
};

describe("ProposalCardSchema", () => {
	it("reads a proposal with the activity it answers", () => {
		expect(ProposalCardSchema.parse(card)).toEqual(card);
	});

	it("refuses a field it does not know, so a rename on the native side fails loudly", () => {
		const renamed = { ...card, proposal: { ...card.proposal, reactedVia: "user" } };
		expect(ProposalCardSchema.safeParse(renamed).success).toBe(false);
	});

	it("refuses a maker other than the app or the user", () => {
		const unknown = { ...card, proposal: { ...card.proposal, reactedBy: "zapier" } };
		expect(ProposalCardSchema.safeParse(unknown).success).toBe(false);
	});

	it("knows LinkedIn's six reactions", () => {
		expect(REACTIONS).toHaveLength(6);
	});
});
