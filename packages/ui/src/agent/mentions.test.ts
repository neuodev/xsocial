import { describe, expect, it } from "vitest";

import { cut, typing } from "@/agent/mentions";

// The caret is where "|" is; it is taken out of the text.
function at(written: string) {
	return { text: written.replace("|", ""), caret: written.indexOf("|") };
}

describe("typing", () => {
	it.each([
		["Read @pa|", { start: 5, query: "pa" }],
		["Read @|", { start: 5, query: "" }],
		["@p|", { start: 0, query: "p" }],
		["Line\n@p|", { start: 5, query: "p" }],
		["Read @pa| later", { start: 5, query: "pa" }],
		["Read @page |", null],
		["jane@pa|", null],
		["Read|", null],
	])("finds the mention being typed in %j", (written, expected) => {
		const { text, caret } = at(written);
		expect(typing(text, caret)).toEqual(expected);
	});
});

describe("cut", () => {
	it.each([
		["Read @pa| now", { text: "Read now", caret: 5 }],
		["@pa|", { text: "", caret: 0 }],
		["Read @pa|", { text: "Read ", caret: 5 }],
		["@pa| now", { text: " now", caret: 0 }],
	])("takes the mention being typed out of %j", (written, expected) => {
		const { text, caret } = at(written);
		const typed = typing(text, caret);
		if (typed === null) throw new Error(`no mention typed in ${written}`);
		expect(cut({ text, at: typed, caret })).toEqual(expected);
	});
});
