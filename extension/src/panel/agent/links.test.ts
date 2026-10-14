import { describe, expect, it } from "vitest";

import { isWebPage } from "@/panel/agent/links";

describe("isWebPage", () => {
	it.each([
		["https://www.linkedin.com/in/jane-doe", true],
		["http://example.com", true],
		["javascript:alert(1)", false],
		["file:///etc/passwd", false],
		["/in/jane-doe", false],
	])("reads %s as a web page: %s", (url, expected) => {
		expect(isWebPage(url)).toBe(expected);
	});
});
