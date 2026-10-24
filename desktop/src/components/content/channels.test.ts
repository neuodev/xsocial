import { describe, expect, it } from "vitest";

import type { Channel, Platform } from "@/api";
import { byPlatform } from "@/components/content/channels";

// A channel of `platform`, by its id; empty otherwise.
function channel(platform: Platform, platformId: string): Channel {
	return {
		platform,
		platformId,
		displayName: null,
		username: null,
		profileImageUrl: null,
		profileUrl: null,
		connectionStatus: "active",
	};
}

describe("byPlatform", () => {
	it("groups the channels by platform, in the order each platform first came", () => {
		const groups = byPlatform([
			channel("linkedin", "jane"),
			channel("twitter", "jane-x"),
			channel("linkedin", "acme"),
		]);
		expect(
			groups.map((group) => [group.platform, group.channels.map((each) => each.platformId)]),
		).toEqual([
			["linkedin", ["jane", "acme"]],
			["twitter", ["jane-x"]],
		]);
		expect(byPlatform([])).toEqual([]);
	});
});
