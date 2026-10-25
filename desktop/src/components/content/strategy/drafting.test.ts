import { describe, expect, it } from "vitest";

import { startOf } from "@/components/content/strategy/drafting";

describe("the strategy's draft", () => {
	it("starts the form from a draft of the version published, and of none before the first", () => {
		const draft = { strategy: "edited", basedOn: "v3" };

		expect(startOf(draft, { id: "v3" })).toBe("edited");
		expect(startOf({ strategy: "edited", basedOn: null }, null)).toBe("edited");
		expect(startOf(null, { id: "v3" })).toBeNull();
	});

	it("sets aside a draft of an older version, as one just published is", () => {
		expect(startOf({ strategy: "edited", basedOn: "v3" }, { id: "v4" })).toBeNull();
	});
});
