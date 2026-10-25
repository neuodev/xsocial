import { describe, expect, it } from "vitest";

import { tidy } from "@/editor/editor";

describe("tidy", () => {
	it("drops the lines Tiptap writes as &nbsp; for blank lines", () => {
		expect(tidy("Hi\n\n&nbsp;\n\nthere")).toBe("Hi\n\nthere");
		expect(tidy("Hi\n\n \n\nthere")).toBe("Hi\n\nthere");
		expect(tidy("I hope you are well\n\n&nbsp;")).toBe("I hope you are well");
	});

	it("keeps one blank line between blocks, and trims the end", () => {
		expect(tidy("Hi\n\n\n\nthere\n\n")).toBe("Hi\n\nthere");
		expect(tidy("# Title\n\n- one\n- two")).toBe("# Title\n\n- one\n- two");
	});

	it("keeps an &nbsp; written inside a line", () => {
		expect(tidy("a&nbsp;b")).toBe("a&nbsp;b");
	});
});
