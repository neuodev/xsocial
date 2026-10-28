import { describe, expect, it } from "vitest";

import { onRetry, retryFailed } from "@/retry";

describe("retryFailed", () => {
	it("asks every load listening, once each press", () => {
		const asked: string[] = [];
		const stopIssues = onRetry(() => asked.push("issues"));
		const stopTags = onRetry(() => asked.push("tags"));

		retryFailed();

		expect(asked).toEqual(["issues", "tags"]);
		stopIssues();
		stopTags();
	});

	it("leaves out a load that stopped listening (its screen closed)", () => {
		const asked: string[] = [];
		const stop = onRetry(() => asked.push("issues"));
		stop();

		retryFailed();

		expect(asked).toEqual([]);
	});

	it("asks each load listening as the press came, even one that stops as it is asked", () => {
		const asked: string[] = [];
		const stopFirst = onRetry(() => {
			asked.push("first");
			stopFirst();
		});
		const stopSecond = onRetry(() => asked.push("second"));

		retryFailed();
		retryFailed();

		expect(asked).toEqual(["first", "second", "second"]);
		stopSecond();
	});
});
