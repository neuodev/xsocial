import { describe, expect, it } from "vitest";

import { directionOf } from "@/markdown";

describe("a text's direction", () => {
	it("goes by its first letter", () => {
		expect(directionOf('تبدأ بتحية: "How are you"')).toBe("rtl");
		expect(directionOf('"How are you" تبدأ')).toBe("ltr");
		expect(directionOf("שלום")).toBe("rtl");
	});

	it("skips digits and marks before it", () => {
		expect(directionOf("1. «السلام»")).toBe("rtl");
		expect(directionOf("— **Hello**")).toBe("ltr");
	});

	it("leaves a text with no letter to the browser", () => {
		expect(directionOf("1, 2, 3")).toBe("auto");
		expect(directionOf("")).toBe("auto");
	});
});
