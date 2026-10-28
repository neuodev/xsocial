import { describe, expect, it, vi } from "vitest";

vi.mock("@/api", () => ({ api: {} }));
vi.mock("@/live/wire", () => ({ hearPresence: () => () => {} }));

import { othersOn } from "@/live/presence";

// A member with an item open.
const on = (member: string, id: string) => ({
	member,
	email: `${member}@acme.dev`,
	item: { kind: "issue" as const, id },
});
const ISSUE = { kind: "issue" as const, id: "i1" };

describe("othersOn", () => {
	it("names the other members with the item open, leaving out the one signed in", () => {
		const members = [on("jane", "i1"), on("omar", "i1"), on("sara", "i2")];
		expect(othersOn(members, ISSUE, "jane")).toEqual([on("omar", "i1")]);
	});

	it("names a member in two windows on it once", () => {
		expect(othersOn([on("omar", "i1"), on("omar", "i1")], ISSUE, "jane")).toEqual([
			on("omar", "i1"),
		]);
	});

	it("leaves out an item of another kind with the same id", () => {
		const idea = {
			member: "omar",
			email: "omar@acme.dev",
			item: { kind: "idea" as const, id: "i1" },
		};
		expect(othersOn([idea], ISSUE, "jane")).toEqual([]);
	});

	it("names everyone while who is signed in isn't known yet", () => {
		expect(othersOn([on("jane", "i1")], ISSUE, null)).toEqual([on("jane", "i1")]);
	});
});
