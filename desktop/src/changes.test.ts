import { describe, expect, it } from "vitest";

import { concerns } from "@/changes";

describe("concerns", () => {
	it("reloads a loader for a topic it shows", () => {
		expect(concerns(["tags"], ["leads", "tags"])).toBe(true);
		expect(concerns(["chats", "tags"], ["leads", "tags"])).toBe(true);
	});

	it("leaves a loader alone for topics it doesn't show", () => {
		expect(concerns(["chats"], ["leads", "tags"])).toBe(false);
		expect(concerns(["chats", "ideas"], ["members"])).toBe(false);
		expect(concerns(["tags"], [])).toBe(false);
	});

	it("reloads every loader on everything", () => {
		expect(concerns(["everything"], ["members"])).toBe(true);
		expect(concerns(["everything"], [])).toBe(true);
	});

	it("reloads on what it can't read: an unknown topic, none, not a list", () => {
		expect(concerns(["zebras"], ["chats"])).toBe(true);
		expect(concerns([], ["chats"])).toBe(true);
		expect(concerns("chats", ["ideas"])).toBe(true);
		expect(concerns(null, ["ideas"])).toBe(true);
	});
});
