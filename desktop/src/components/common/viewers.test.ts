import { describe, expect, it, vi } from "vitest";

vi.mock("@/live/presence", () => ({ useViewers: () => [] }));

import { sentenceOf } from "@/components/common/viewers";

describe("sentenceOf", () => {
	it("names one, two, then three and how many more", () => {
		expect(sentenceOf(["Jane"])).toBe("Jane has it open");
		expect(sentenceOf(["Jane", "Omar"])).toBe("Jane and Omar have it open");
		expect(sentenceOf(["Jane", "Omar", "Sara"])).toBe("Jane, Omar and Sara have it open");
		expect(sentenceOf(["Jane", "Omar", "Sara", "Li", "Ana"])).toBe(
			"Jane, Omar, Sara and 2 more have it open",
		);
	});
});
