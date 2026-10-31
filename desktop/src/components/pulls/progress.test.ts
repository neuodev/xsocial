import { describe, expect, it } from "vitest";

import { progressLine } from "@/components/pulls/progress";

describe("progressLine", () => {
	const progress = { diff: "d1", step: "Ordering the files", read: 23, patches: 57 };

	it("says the step, then the patches read", () => {
		expect(progressLine(progress)).toBe("Ordering the files · read 23 of 57");
	});

	it("says the step alone before any patch is read, and Preparing before any step", () => {
		expect(progressLine({ ...progress, read: 0 })).toBe("Ordering the files");
		expect(progressLine({ ...progress, step: "", read: 0 })).toBe("Preparing");
	});
});
