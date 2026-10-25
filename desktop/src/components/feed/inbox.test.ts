import { describe, expect, it } from "vitest";

import { wordsOf } from "@/components/feed/inbox";

// The post a comment or repost is on, with its words.
function on(text: string | null) {
	return {
		url: "https://www.linkedin.com/feed/update/urn:li:activity:1",
		text,
		author: null,
		authorPicture: null,
		authorUrl: null,
	};
}

describe("wordsOf", () => {
	it("shows the lead's words on one line", () => {
		expect(wordsOf({ text: "Agree.\n\nSo true", target: null })).toBe("Agree. So true");
	});

	it("shows the post's words when the lead wrote none", () => {
		expect(wordsOf({ text: null, target: on("Big news") })).toBe("Big news");
		expect(wordsOf({ text: null, target: on(null) })).toBe("");
		expect(wordsOf({ text: null, target: null })).toBe("");
	});
});
