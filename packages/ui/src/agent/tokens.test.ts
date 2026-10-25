import { describe, expect, it } from "vitest";

import { tokensOf } from "@/agent/tokens";

describe("tokensOf", () => {
	it("says a count in thousands past 999, to one decimal, dropped when 0", () => {
		expect(tokensOf(950)).toBe("950");
		expect(tokensOf(6760)).toBe("6.8k");
		expect(tokensOf(26666)).toBe("26.7k");
		expect(tokensOf(12000)).toBe("12k");
		expect(tokensOf(1250000)).toBe("1.3m");
	});
});
