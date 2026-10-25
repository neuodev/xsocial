import type { Chat } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { byDay } from "@/agent/days";

// A chat last written in at `at`.
function chat(id: string, at: Date): Chat {
	return { id, title: id, createdAt: at.getTime(), updatedAt: at.getTime() };
}

describe("byDay", () => {
	// Sat 24 Oct 2026, 18:00, in the computer's time zone.
	const now = new Date(2026, 9, 24, 18).getTime();

	it("groups the chats by day, in the order given, naming today and yesterday", () => {
		const chats = [
			chat("a", new Date(2026, 9, 24, 17, 58)),
			chat("b", new Date(2026, 9, 24, 9)),
			chat("c", new Date(2026, 9, 23, 13)),
			chat("d", new Date(2026, 9, 20, 9)),
		];
		// An older day as the user's locale writes it: "Tue, Oct 20" in English.
		const older = new Intl.DateTimeFormat(undefined, {
			weekday: "short",
			month: "short",
			day: "numeric",
		}).format(new Date(2026, 9, 20, 9));

		const days = byDay(chats, now);

		expect(days.map((day) => [day.label, day.chats.map((each) => each.id)])).toEqual([
			["Today", ["a", "b"]],
			["Yesterday", ["c"]],
			[older, ["d"]],
		]);
	});

	it("names yesterday just past midnight", () => {
		const justAfter = new Date(2026, 9, 24, 0, 5).getTime();

		const days = byDay([chat("a", new Date(2026, 9, 23, 23, 50))], justAfter);

		expect(days.map((day) => day.label)).toEqual(["Yesterday"]);
	});

	it("has no days for no chats", () => {
		expect(byDay([], now)).toEqual([]);
	});
});
