import { yXmlFragmentToProsemirrorJSON } from "@tiptap/y-tiptap";
import { describe, expect, it } from "vitest";
import * as Y from "yjs";

import { fillPage, pageMarkdown, replacePage, tidy } from "@/editor/editor";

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

// The blocks of `field` in `doc`, by type and text: `heading Why`, `bulletList one`.
function blocksOf(doc: Y.Doc, field: string): string[] {
	const json = yXmlFragmentToProsemirrorJSON(doc.getXmlFragment(field));
	const content: { type: string; content?: unknown[] }[] = json.content ?? [];
	return content.map((block) => `${block.type} ${textIn(block)}`.trim());
}

// The text inside a block, its children's run together.
function textIn(node: unknown): string {
	if (typeof node !== "object" || node === null) return "";
	if ("text" in node && typeof node.text === "string") return node.text;
	if (!("content" in node) || !Array.isArray(node.content)) return "";
	return node.content.map(textIn).join("");
}

describe("fillPage", () => {
	it("fills a page's part of the copy with the markdown's blocks", () => {
		const doc = new Y.Doc();

		fillPage(doc, "body", "# Why\n\nWe hire **slowly**.\n\n- one\n- two\n\n- [ ] call Jane");

		expect(blocksOf(doc, "body")).toEqual([
			"heading Why",
			"paragraph We hire slowly.",
			"bulletList onetwo",
			"taskList call Jane",
		]);
	});

	it("keeps a library's file as its own block", () => {
		const doc = new Y.Doc();

		fillPage(doc, "body", "Look:\n\n![team.png](asset:0192f3a1)");

		expect(blocksOf(doc, "body")).toEqual(["paragraph Look:", "asset"]);
	});
});

describe("pageMarkdown", () => {
	it("writes markdown as a page writes it back", () => {
		expect(pageMarkdown("* one\n* two")).toBe("- one\n- two");
		expect(pageMarkdown("Hi\n\n\n\nyou")).toBe("Hi\n\nyou");
	});

	it("leaves what a page wrote as it is", () => {
		const written = "# Why\n\nWe hire **slowly**.\n\n- one\n\n- [ ] call Jane";
		expect(pageMarkdown(pageMarkdown(written))).toBe(pageMarkdown(written));
	});

	// Read with one space too many before its code (patches/@tiptap__extension-list…), each
	// save read back grew it by one, the keeper taking it for an outside edit every time.
	it("keeps a code block inside a numbered item as it is", () => {
		const written = pageMarkdown(
			'1. It imports it today:\n\n   ```ts\n   import { A } from "@x/db";\n   ```\n2. Then',
		);
		expect(written).toContain('\n   import { A } from "@x/db";\n');
		expect(pageMarkdown(written)).toBe(written);
	});
});

describe("replacePage", () => {
	it("puts the new markdown in place of the old, as one change", () => {
		const doc = new Y.Doc();
		fillPage(doc, "body", "Old text");
		let changes = 0;
		doc.on("update", () => {
			changes += 1;
		});

		replacePage(doc, "body", "New text\n\n- a");

		expect(blocksOf(doc, "body")).toEqual(["paragraph New text", "bulletList a"]);
		expect(changes).toBe(1);
	});
});
