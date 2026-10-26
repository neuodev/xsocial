import { describe, expect, it } from "vitest";

import { EngagementSchema } from "@/app/engagements";
import { REACTIONS } from "@/app/enums";
import { ProposalCardSchema } from "@/app/proposals";
import { ResponseSchema } from "@/app/responses";
import { ActivityCardSchema, ScheduleCardSchema, ScheduleSchema } from "@/app/schedules";

// A proposal for a lead's post with the post it answers, as the app answers it to the window and
// through MCP (src-tauri/src/state.rs, `ProposalCard`).
const card = {
	proposal: {
		id: "p",
		activityId: "a",
		kind: "comment",
		status: "written",
		choices: [{ id: "c", position: 1, text: "Well said", reason: "Agrees", pick: true }],
		suggestion: { reaction: "insightful", action: "comment", reason: "Asks a question" },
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
		importance: "low",
		tags: ["Job post"],
		engagement: {
			reactions: 3,
			comments: 1,
			shares: 0,
			kinds: [{ reaction: "like", count: 3 }],
			countedAt: 1,
		},
		createdAt: 1,
		settledAt: null,
		snoozedUntil: null,
		archivedAt: null,
		proposalId: "p",
		proposalStatus: "written",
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

	it("refuses a status other than where writing it stands", () => {
		const queued = { ...card, proposal: { ...card.proposal, status: "queued" } };
		expect(ProposalCardSchema.safeParse(queued).success).toBe(false);
	});

	it("knows LinkedIn's six reactions", () => {
		expect(REACTIONS).toHaveLength(6);
	});
});

// A like the Chrome extension saw, as list_engagements answers it (src-tauri/src/models/
// engagements.rs, `Engagement`).
const like = {
	id: "e",
	activityId: "a",
	part: "reaction",
	reaction: "like",
	linkedinUrn: null,
	source: "extension",
	madeAt: 5,
	undoneAt: null,
	createdAt: 6,
};

describe("EngagementSchema", () => {
	const { reaction: _, ...bare } = like;

	it("reads each part with what it carries", () => {
		const repost = { ...bare, part: "repost", linkedinUrn: "urn:li:share:7", source: "schedule" };
		const comment = { ...bare, part: "comment", text: "Well said!", source: "manual" };

		expect(EngagementSchema.parse(like)).toEqual(like);
		expect(EngagementSchema.parse(repost)).toEqual(repost);
		expect(EngagementSchema.parse(comment)).toEqual(comment);
	});

	it("refuses a part missing what it carries, or with a field another part has", () => {
		expect(EngagementSchema.safeParse(bare).success).toBe(false);
		expect(EngagementSchema.safeParse({ ...like, text: "Hi" }).success).toBe(false);
	});

	it("refuses a source the app does not name", () => {
		expect(EngagementSchema.safeParse({ ...like, source: "zapier" }).success).toBe(false);
	});
});

// The lead's reply to the user's comment, as list_responses and review answer it
// (src-tauri/src/models/responses.rs, `Response`).
const reply = {
	id: "r",
	engagementId: "e",
	part: "reply",
	text: "Thanks!",
	urn: "urn:li:comment:(ugcPost:7516,7517)",
	by: { name: "Jane Doe", url: "https://www.linkedin.com/in/jane-doe" },
	byLead: true,
	madeAt: 7,
	createdAt: 8,
};

describe("ResponseSchema", () => {
	const { text: _, urn: __, ...bare } = reply;

	it("reads a reply, a reaction, and a reaction LinkedIn did not name", () => {
		const reaction = { ...bare, part: "reaction", reaction: "celebrate" };
		const unnamed = { ...bare, part: "reaction", reaction: null, by: { name: "Sam", url: null } };

		expect(ResponseSchema.parse(reply)).toEqual(reply);
		expect(ResponseSchema.parse(reaction)).toEqual(reaction);
		expect(ResponseSchema.parse(unnamed)).toEqual(unnamed);
	});

	it("refuses a reply without its text, or a reaction the app does not name", () => {
		expect(ResponseSchema.safeParse(bare).success).toBe(false);
		expect(ResponseSchema.safeParse({ ...bare, part: "reaction", reaction: "wow" }).success).toBe(
			false,
		);
	});
});

// The comment approved for the card's proposal, Publora having refused it, as list_schedules and
// review answer it (src-tauri/src/models/schedules.rs, `Schedule`).
const failed = {
	id: "s",
	proposalId: "p",
	part: "comment",
	text: "Well said",
	dueAt: 10,
	status: "failed",
	engagementId: null,
	error: "Publora is down",
	createdAt: 1,
	updatedAt: 11,
};

describe("ScheduleSchema", () => {
	it("reads a schedule with what it sends", () => {
		expect(ScheduleSchema.parse(failed)).toEqual(failed);
	});

	it("refuses a status the app does not name, or a comment without its text", () => {
		const { text: _, ...bare } = failed;
		expect(ScheduleSchema.safeParse({ ...failed, status: "queued" }).success).toBe(false);
		expect(ScheduleSchema.safeParse(bare).success).toBe(false);
	});
});

describe("ActivityCardSchema and ScheduleCardSchema", () => {
	it("read an activity with its proposal, schedules, engagements and responses, and a schedule with its activity", () => {
		const review = {
			activity: card.activity,
			proposal: card.proposal,
			schedules: [failed],
			engagements: [like],
			responses: [reply],
		};
		const scheduled = { schedule: failed, activity: card.activity };

		expect(ActivityCardSchema.parse(review)).toEqual(review);
		expect(ScheduleCardSchema.parse(scheduled)).toEqual(scheduled);
	});
});
