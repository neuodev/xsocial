import { describe, expect, it } from "vitest";

import type { Ref } from "@/api";
import { fromOf, hostOf, restOf, titleOf } from "@/components/content/refs/row";

// A ref of `kind`, with `changes`; empty otherwise.
function ref(kind: Ref["kind"], changes: Partial<Ref> = {}): Ref {
	return {
		id: "r",
		kind,
		urn: null,
		url: null,
		assetId: null,
		source: null,
		author: { name: null, url: null, pictureUrl: null, headline: null },
		context: null,
		text: null,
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
		tags: [],
		savedBy: "jane",
		createdAt: 1,
		updatedAt: 1,
		...changes,
	};
}

describe("a ref's row", () => {
	it("titles a post by its author, a link by its title or address, a text by its words", () => {
		const author = { name: "Jane Doe", url: null, pictureUrl: null, headline: null };
		expect(titleOf(ref("linkedin-post", { author }))).toBe("Jane Doe");
		expect(titleOf(ref("linkedin-post"))).toBe("A LinkedIn post");
		expect(titleOf(ref("link", { title: "Hiring at Acme" }))).toBe("Hiring at Acme");
		expect(titleOf(ref("link", { url: "https://acme.com/a" }))).toBe("https://acme.com/a");
		expect(titleOf(ref("text", { text: "Hire slowly." }))).toBe("Hire slowly.");
	});

	it("follows the title with a post's words or a link's description, on one line", () => {
		expect(restOf(ref("linkedin-post", { text: "One thing\n\nI learned" }))).toBe(
			"One thing I learned",
		);
		expect(restOf(ref("text", { text: "Hire slowly." }))).toBe("");
		expect(restOf(ref("link"))).toBe("");
	});

	it("says where a ref is from", () => {
		expect(fromOf(ref("linkedin-post"))).toBe("LinkedIn");
		expect(fromOf(ref("link", { site: "Acme", url: "https://acme.com" }))).toBe("Acme");
		expect(fromOf(ref("link", { url: "https://www.acme.com/a" }))).toBe("acme.com");
		expect(fromOf(ref("text"))).toBe("");
		expect(hostOf("not an address")).toBe("not an address");
	});
});
