import { describe, expect, it } from "vitest";

import type { Target } from "@/api";
import { postUrl } from "@/components/feed/link";

const ORIGINAL = "https://www.linkedin.com/posts/aboutasha_phi-4";

const target: Target = {
	url: ORIGINAL,
	text: "We just launched Phi-4.",
	author: "Asha Sharma",
	authorPicture: null,
	authorUrl: null,
};

describe("postUrl", () => {
	it("opens a post at its own page", () => {
		const url = "https://www.linkedin.com/posts/jane-doe_hiring-activity-7348743038074089472";
		expect(postUrl({ url, target: null })).toBe(url);
	});

	it("opens a comment at the post it is on, not the feed", () => {
		const url =
			"https://www.linkedin.com/feed/update/urn:li:activity:7348831781036400646?commentUrn=x";
		expect(postUrl({ url, target })).toBe(ORIGINAL);
	});

	it("opens a repost at the original post, not the feed", () => {
		const url = "https://www.linkedin.com/feed/update/urn:li:activity:7348831781036400646";
		expect(postUrl({ url, target })).toBe(ORIGINAL);
	});

	it("opens a group post at its feed link, the only one LinkedIn gives it", () => {
		const url = "https://www.linkedin.com/feed/update/urn:li:groupPost:3732032-7513957631573544960";
		expect(postUrl({ url, target: null })).toBe(url);
	});
});
