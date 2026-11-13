import { AssetIdSchema, RefIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Ref, RefFile } from "@/api";
import { removing } from "@/components/content/refs/peek";
import { altOf, fromOf, hostOf, restOf, titleOf } from "@/components/content/refs/row";

// A ref of `kind`, with `changes`; empty otherwise.
function ref(kind: Ref["kind"], changes: Partial<Ref> = {}): Ref {
	return {
		id: RefIdSchema.parse("r"),
		kind,
		urn: null,
		url: null,
		assetId: null,
		file: null,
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
		savedBy: UserIdSchema.parse("jane"),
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

	it("titles a file by what the user said it is, else its name, and says where it comes from", () => {
		const deck: RefFile = { name: "deck.pdf", kind: "file", mime: "application/pdf", bytes: 9 };
		const assetId = AssetIdSchema.parse("a");
		const file = (changes: Partial<Ref>) => ref("file", { assetId, file: deck, ...changes });
		expect(titleOf(file({ title: "Acme's hiring deck" }))).toBe("Acme's hiring deck");
		expect(titleOf(file({}))).toBe("deck.pdf");
		expect(titleOf(ref("file"))).toBe("A file");
		expect(restOf(file({}))).toBe("");
		const both = { source: "Stripe's blog", url: "https://stripe.com/pricing" };
		expect(fromOf(file(both))).toBe("Stripe's blog");
		expect(fromOf(file({ url: "https://www.stripe.com/pricing" }))).toBe("stripe.com");
		expect(fromOf(file({}))).toBe("");
	});

	it("describes an image by what the user said it is and where it comes from", () => {
		const title = "Stripe's pricing page";
		const source = "Stripe's blog";
		expect(altOf(ref("file", { title, source }))).toBe("Stripe's pricing page, from Stripe's blog");
		expect(altOf(ref("file", { title }))).toBe("Stripe's pricing page");
		expect(altOf(ref("file", { source }))).toBe("An image from Stripe's blog");
		expect(altOf(ref("file"))).toBe("An image");
	});

	it("says what removing a ref forgets, and what it leaves", () => {
		expect(removing(ref("link"))).toContain("the page it kept");
		expect(removing(ref("file"))).toContain("The file stays in your library.");
		expect(removing(ref("text"))).toBe(
			"Xsocial forgets it, its note and tags, for everyone in your org.",
		);
	});
});
