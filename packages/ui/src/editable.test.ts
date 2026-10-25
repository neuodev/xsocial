import { describe, expect, it } from "vitest";

import { endless } from "@/editable";

describe("endless", () => {
	it("keeps a one-line field on one line, whatever is pasted", () => {
		expect(endless("New\nIdea", true)).toBe("New Idea");
		expect(endless("New\r\nIdea", true)).toBe("New Idea");
	});

	it("keeps the lines of a field of many", () => {
		expect(endless("New\nIdea", false)).toBe("New\nIdea");
	});
});
