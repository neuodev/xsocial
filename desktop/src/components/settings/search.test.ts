import { describe, expect, it } from "vitest";

import { matches } from "@/components/settings/search";

const budget = ["Apify budget", "Each run asks Apify once per source…", "Collect comments"];

describe("matches", () => {
	it("keeps every card while nothing is typed", () => {
		expect(matches("", budget)).toBe(true);
		expect(matches("   ", budget)).toBe(true);
	});

	it("finds every word typed, in any order and case", () => {
		expect(matches("apify", budget)).toBe(true);
		expect(matches("BUDGET apify", budget)).toBe(true);
		expect(matches("collect comm", budget)).toBe(true);
	});

	it("hides a card missing any word typed", () => {
		expect(matches("apify theme", budget)).toBe(false);
	});
});
