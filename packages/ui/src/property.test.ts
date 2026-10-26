import { describe, expect, it } from "vitest";

import { creatable } from "@/property";

const bug = { value: "b", label: "Bug" };

describe("creatable", () => {
	it("offers what is typed, trimmed, when no choice is named so", () => {
		expect(creatable([bug], " Design ", true)).toBe("Design");
	});

	it("offers nothing a choice is named, whatever its case", () => {
		expect(creatable([bug], "bug", true)).toBeNull();
	});

	it("offers nothing blank, or when creating isn't offered", () => {
		expect(creatable([bug], "  ", true)).toBeNull();
		expect(creatable([bug], "Design", false)).toBeNull();
	});
});
