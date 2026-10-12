import { describe, expect, it } from "vitest";

import { share } from "@/components/feed/engagement";

describe("share", () => {
	it("rounds a kind's share of all reactions to a whole percent", () => {
		expect(share(256, 370)).toBe("69%");
		expect(share(370, 370)).toBe("100%");
	});

	it("shows a share under 1% as <1%, not 0%", () => {
		expect(share(1, 370)).toBe("<1%");
	});

	it("shows nothing without reactions to share", () => {
		expect(share(3, 0)).toBe("");
	});
});
