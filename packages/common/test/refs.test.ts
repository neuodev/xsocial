import { describe, expect, it } from "vitest";

import { RefSchema } from "@/app/refs";

// What every ref has besides what its kind does, as the API writes it (packages/core/src/refs.rs).
const common = {
	assetId: null,
	file: null,
	source: null,
	author: { name: null, url: null, pictureUrl: null, headline: null },
	context: null,
	media: [],
	counts: { reactions: null, comments: null, reposts: null },
	posted: null,
	title: null,
	site: null,
	imageUrl: null,
	pageLength: null,
	pageUrl: null,
	activityId: null,
	note: null,
	tags: [{ id: "t", name: "Hiring", createdAt: 1 }],
	savedBy: "jane",
	createdAt: 1,
	updatedAt: 2,
};

describe("RefSchema", () => {
	it("reads a post saved from a lead's activity", () => {
		const post = {
			...common,
			id: "r1",
			kind: "linkedin-post",
			urn: "urn:li:activity:7517177661505503232",
			url: "https://www.linkedin.com/feed/update/urn:li:activity:7517177661505503232/",
			author: { name: "Jane Doe", url: null, pictureUrl: null, headline: "Recruiter" },
			context: "Jane Doe commented on this",
			text: "So, have you checked us out yet?",
			media: [{ kind: "image", url: "https://media.licdn.com/a", alt: null, assetId: null }],
			counts: { reactions: 6, comments: null, reposts: 1 },
			posted: { at: 1_792_000_000_000, precision: 1000 },
			activityId: "a",
			note: "Jane Doe commented: Great point.",
		};
		expect(RefSchema.parse(post)).toEqual(post);
	});

	it("reads a link with its page kept, and a text", () => {
		const link = {
			...common,
			id: "r2",
			kind: "link",
			urn: null,
			url: "https://acme.com/hiring",
			text: "How we hire",
			title: "Hiring at Acme",
			site: "Acme",
			imageUrl: "https://acme.com/team.png",
			pageLength: 12_400,
		};
		const text = { ...common, id: "r3", kind: "text", urn: null, url: null, text: "Hire slowly." };
		expect(RefSchema.parse(link)).toEqual(link);
		expect(RefSchema.parse(text)).toEqual(text);
	});

	it("refuses a kind it doesn't know", () => {
		const odd = { ...common, id: "r4", kind: "video", urn: null, url: null, text: null };
		expect(RefSchema.safeParse(odd).success).toBe(false);
	});
});
