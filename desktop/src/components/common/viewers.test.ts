import { describe, expect, it, vi } from "vitest";

vi.mock("@/live/presence", () => ({ useViewers: () => [] }));

import { sentenceOf } from "@/components/common/viewers";

const by = (...names: string[]) => names.map((name) => ({ email: `${name}@acme.dev` }));

describe("sentenceOf", () => {
	it("names one, two, then three and how many more", () => {
		expect(sentenceOf(by("jane"))).toBe("jane has it open");
		expect(sentenceOf(by("jane", "omar"))).toBe("jane and omar have it open");
		expect(sentenceOf(by("jane", "omar", "sara"))).toBe("jane, omar and sara have it open");
		expect(sentenceOf(by("jane", "omar", "sara", "li", "ana"))).toBe(
			"jane, omar, sara and 2 more have it open",
		);
	});
});
