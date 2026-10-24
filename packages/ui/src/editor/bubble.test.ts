import { describe, expect, it } from "vitest";

import { addressOf } from "@/editor/bubble";

describe("addressOf", () => {
	it("makes a web address of one typed without a scheme", () => {
		expect(addressOf("acme.com/careers")).toBe("https://acme.com/careers");
		expect(addressOf("  acme.com  ")).toBe("https://acme.com");
	});

	it("keeps an address with its scheme as it is", () => {
		expect(addressOf("https://acme.com")).toBe("https://acme.com");
		expect(addressOf("mailto:jane@acme.com")).toBe("mailto:jane@acme.com");
	});

	it("takes nothing typed as no link", () => {
		expect(addressOf("")).toBeNull();
		expect(addressOf("   ")).toBeNull();
	});
});
