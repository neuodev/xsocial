import { describe, expect, it } from "vitest";

import {
	addToQueue,
	isRepeat,
	MAX_QUEUED,
	type QueuedVisit,
	REDIRECT_MS,
	RELOAD_MS,
	reduceToPage,
} from "@/visits";

/** 10:00:00 on some day, in milliseconds. */
const TEN_AM_MS = 1_795_348_800_000;
const SECOND_MS = 1000;

/** Builds a visit of Sara's profile, the member's own, with `id`. */
function queueVisit(id: string): QueuedVisit {
	return {
		id,
		url: "https://www.linkedin.com/in/sara-ali/",
		source: "own",
		origin: null,
		visitedAt: TEN_AM_MS,
	};
}

describe("reduceToPage", () => {
	it.each([
		["https://www.LinkedIn.com/in/sara-ali/?utm=x#about", "www.linkedin.com/in/sara-ali"],
		["https://www.linkedin.com/in/sara-ali", "www.linkedin.com/in/sara-ali"],
		["https://www.linkedin.com/feed/", "www.linkedin.com/feed"],
		["not an address", "not an address"],
	])("%s → %s", (url, page) => {
		expect(reduceToPage(url)).toBe(page);
	});
});

describe("isRepeat", () => {
	const saras = { address: "www.linkedin.com/in/sara-ali", at: TEN_AM_MS };

	it("counts the first load of a tab", () => {
		expect(isRepeat(undefined, saras.address, TEN_AM_MS)).toBe(false);
	});

	it("takes another address within REDIRECT_MS for LinkedIn redirecting", () => {
		expect(
			isRepeat(saras, "www.linkedin.com/feed/update/urn:li:activity:7", TEN_AM_MS + SECOND_MS),
		).toBe(true);
		expect(isRepeat(saras, "www.linkedin.com/in/mo-salah", TEN_AM_MS + REDIRECT_MS)).toBe(false);
	});

	it("takes the same address within RELOAD_MS for the page loading again", () => {
		expect(isRepeat(saras, saras.address, TEN_AM_MS + 20 * SECOND_MS)).toBe(true);
		expect(isRepeat(saras, saras.address, TEN_AM_MS + RELOAD_MS)).toBe(false);
	});
});

describe("addToQueue", () => {
	it("adds a visit at the end", () => {
		expect(addToQueue([queueVisit("v1")], queueVisit("v2")).map((visit) => visit.id)).toEqual([
			"v1",
			"v2",
		]);
	});

	it("keeps at most MAX_QUEUED, dropping the oldest", () => {
		const fullQueue = Array.from({ length: MAX_QUEUED }, (_, index) => queueVisit(`v${index}`));

		const queue = addToQueue(fullQueue, queueVisit("newest"));

		expect(queue).toHaveLength(MAX_QUEUED);
		expect(queue.at(0)?.id).toBe("v1");
		expect(queue.at(-1)?.id).toBe("newest");
	});
});
