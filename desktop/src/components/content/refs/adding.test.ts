import { describe, expect, it } from "vitest";

import { adding } from "@/components/content/refs/adding";

describe("adding", () => {
	it("saves a web address alone as a link", () => {
		expect(adding("https://acme.com/hiring")?.links).toEqual([
			{ url: "https://acme.com/hiring", note: null },
		]);
		expect(adding(" acme.com/hiring?ref=x ")?.links).toEqual([
			{ url: "acme.com/hiring?ref=x", note: null },
		]);
		expect(adding("blog.acme.co.uk")?.texts).toEqual([]);
	});

	it("saves anything else as a text", () => {
		expect(adding("Hire slowly, fire fast.")?.texts).toEqual([
			{ text: "Hire slowly, fire fast.", url: null, note: null },
		]);
		expect(adding("Read acme.com/hiring")?.links).toEqual([]);
		expect(adding("v1.2")?.links).toEqual([]);
		expect(adding("Line one\nline two")?.texts.at(0)?.text).toBe("Line one\nline two");
	});

	it("saves nothing for nothing typed", () => {
		expect(adding("   ")).toBeNull();
	});
});
