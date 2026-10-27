import { describe, expect, it } from "vitest";

import { ALL_BUT_EVERYTHING, skipped } from "@/changes";

describe("skipped", () => {
	it("leaves a change alone when it names only topics the loader doesn't show", () => {
		expect(skipped(["chats"], ["chats", "ideas"])).toBe(true);
		expect(skipped(["ideas", "chats"], ["chats", "ideas"])).toBe(true);
	});

	it("loads again when one topic named is shown", () => {
		expect(skipped(["chats", "activities"], ["chats", "ideas"])).toBe(false);
		expect(skipped(["activities"], [])).toBe(false);
	});

	it("loads again on everything, even skipping every other topic", () => {
		expect(skipped(["everything"], ALL_BUT_EVERYTHING)).toBe(false);
		expect(skipped(["everything"], ["everything"])).toBe(false);
		expect(skipped(["chats"], ALL_BUT_EVERYTHING)).toBe(true);
	});

	it("loads again on what it can't read: an unknown topic, none, not a list", () => {
		expect(skipped(["zebras"], ["chats"])).toBe(false);
		expect(skipped([], ["chats"])).toBe(false);
		expect(skipped("chats", ["chats"])).toBe(false);
		expect(skipped(null, ["chats"])).toBe(false);
	});
});
