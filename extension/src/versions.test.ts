import { describe, expect, it } from "vitest";

import { isNewer, updateAdvice } from "@/versions";

describe("isNewer", () => {
	it.each([
		["0.10.0", "0.9.0", true],
		["1.3.0", "1.2.0", true],
		["1.2.0", "1.3.0", false],
		["1.2.0", "1.2.0", false],
		["1.0", "1.0.0", false],
		["1.0.1", "1.0", true],
	])("%s newer than %s → %s", (a, b, expected) => {
		expect(isNewer(a, b)).toBe(expected);
	});
});

describe("updateAdvice", () => {
	it("asks for the app's copy when the extension is older", () => {
		const advice = updateAdvice({ bundled: "0.3.0", installed: "0.2.0", current: false });
		expect(advice).toContain("version 0.2.0");
		expect(advice).toContain("works with version 0.3.0");
		expect(advice).toContain("Download extension");
	});

	it("asks to update the app when the extension is newer", () => {
		const advice = updateAdvice({ bundled: "0.2.0", installed: "0.3.0", current: false });
		expect(advice).toContain("Update the Xsocial app");
	});

	it("asks to update the app when it bundles no extension", () => {
		const advice = updateAdvice({ bundled: null, installed: "0.2.0", current: false });
		expect(advice).toContain("Update the Xsocial app");
	});
});
