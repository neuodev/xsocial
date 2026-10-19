import { describe, expect, it } from "vitest";

import { complete, mentioned, mentions, runs, typing, written } from "@/agent/mentions";

describe("mentioned", () => {
	it.each([
		["Who is @page about? Add @page's author", ["page"]],
		["@page and @lead", ["page", "lead"]],
		["see @page.", ["page"]],
		["Read @pages", ["pages"]],
		["write to jane@page.com", []],
		["(@page)", []],
		["@page-two", []],
		["@Page", []],
		["", []],
	])("reads %j as mentioning %j", (text, names) => {
		expect(mentioned(text)).toEqual(names);
	});

	it("tells whether one name is mentioned", () => {
		expect(mentions("Summarise @page", "page")).toBe(true);
		expect(mentions("Summarise the page", "page")).toBe(false);
	});
});

describe("typing", () => {
	// The caret is where "|" is; it is taken out of the text.
	function at(written: string) {
		return typing(written.replace("|", ""), written.indexOf("|"));
	}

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
		expect(at(written)).toEqual(expected);
	});
});

describe("written", () => {
	it("names what the mention refers to, when known", () => {
		expect(written({ name: "page", detail: "Jane Doe | LinkedIn" })).toBe(
			"@page: Jane Doe | LinkedIn",
		);
		expect(written({ name: "page", detail: null })).toBe("@page");
	});

	it("still reads as a mention of its name", () => {
		expect(mentioned(`Who is ${written({ name: "page", detail: "Acme | LinkedIn" })}?`)).toEqual([
			"page",
		]);
	});
});

describe("complete", () => {
	it("writes the mention and one space, and puts the caret after it", () => {
		expect(
			complete({ text: "Read @pa now", at: { start: 5, query: "pa" }, caret: 8, mention: "@page" }),
		).toEqual({ text: "Read @page now", caret: 11 });
		expect(
			complete({
				text: "@",
				at: { start: 0, query: "" },
				caret: 1,
				mention: "@page: Jane Doe | LinkedIn",
			}),
		).toEqual({ text: "@page: Jane Doe | LinkedIn ", caret: 27 });
	});
});

describe("runs", () => {
	it("sets the names offered apart from the text around them", () => {
		expect(runs("Who is @page about?", ["page"])).toEqual([
			{ text: "Who is " },
			{ mention: "page" },
			{ text: " about?" },
		]);
		expect(runs("@page", ["page"])).toEqual([{ mention: "page" }]);
	});

	it("leaves a name not offered as text", () => {
		expect(runs("Ask @lead", ["page"])).toEqual([{ text: "Ask @lead" }]);
		expect(runs("", ["page"])).toEqual([]);
	});
});
