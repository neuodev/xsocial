import { describe, expect, it } from "vitest";

import { fitted, isImage } from "@/agent/images";

describe("fitted", () => {
	it("keeps an image within the longest side as it is, and scales down a larger one", () => {
		expect(fitted(800, 600)).toEqual({ width: 800, height: 600 });
		expect(fitted(4032, 3024)).toEqual({ width: 1568, height: 1176 });
		expect(fitted(1000, 4000)).toEqual({ width: 392, height: 1568 });
		expect(fitted(5000, 1, 1568)).toEqual({ width: 1568, height: 1 });
	});
});

describe("isImage", () => {
	it("takes images, by their type", () => {
		expect(isImage({ type: "image/png" })).toBe(true);
		expect(isImage({ type: "image/heic" })).toBe(true);
		expect(isImage({ type: "application/pdf" })).toBe(false);
	});
});
