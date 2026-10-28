import { TaskItem, TaskList } from "@tiptap/extension-list";
import { getSchema } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { describe, expect, it } from "vitest";

import { directions } from "@/editor/direction";

// The editor's blocks, as editor.tsx has them.
const schema = getSchema([StarterKit, TaskList, TaskItem.configure({ nested: true })]);

// A paragraph of `text`, as the editor holds a line.
function line(text: string) {
	return { type: "paragraph", content: [{ type: "text", text }] };
}

// A list of items, each a line, and below it, when given, a list of its own.
function list(type: string, items: (string | [string, object])[]) {
	return {
		type,
		content: items.map((item) => {
			if (typeof item === "string") return { type: "listItem", content: [line(item)] };
			const [text, nested] = item;
			return { type: "listItem", content: [line(text), nested] };
		}),
	};
}

// The directions placed in a text of these blocks, in order, without their positions.
function placed(...blocks: object[]) {
	const doc = schema.nodeFromJSON({ type: "doc", content: blocks });
	return directions(doc).map(({ dir }) => dir);
}

describe("directions", () => {
	it("sets an Arabic list and all its items right to left, by its first letter", () => {
		expect(placed(list("bulletList", ["الخبرة", "the role"]))).toEqual(["rtl", "rtl", "rtl"]);
		expect(placed(list("orderedList", ["the role", "الخبرة"]))).toEqual(["ltr", "ltr", "ltr"]);
	});

	it("sets a list under an item by its own first letter", () => {
		const nested = list("bulletList", ["the role"]);
		expect(placed(list("bulletList", [["مفيش score:", nested]]))).toEqual([
			"rtl",
			"rtl",
			"ltr",
			"ltr",
		]);
	});

	it("sets a quote by its first letter, past the marks before it", () => {
		expect(placed({ type: "blockquote", content: [line("«السلام»")] })).toEqual(["rtl"]);
	});

	it("leaves a list with no letter to the browser", () => {
		expect(placed(list("bulletList", ["1, 2, 3"]))).toEqual(["auto", "auto"]);
	});

	it("leaves paragraphs and headings with a letter to the browser", () => {
		const heading = {
			type: "heading",
			attrs: { level: 1 },
			content: [{ type: "text", text: "Hi" }],
		};
		expect(placed(line("مرحبا"), heading)).toEqual([]);
	});

	it("sets an empty line between Arabic lines right to left, as the line before it", () => {
		expect(placed(line("مرحبا"), { type: "paragraph" }, line("أهلا"))).toEqual(["rtl"]);
		expect(placed(line("مرحبا"), { type: "heading", attrs: { level: 1 } })).toEqual(["rtl"]);
	});

	it("sets a line with no letter by the one after it when none comes before", () => {
		expect(placed({ type: "paragraph" }, line("Hi"), line("مرحبا"))).toEqual(["ltr"]);
		expect(placed(line("Hi"), line("12"), { type: "paragraph" })).toEqual(["ltr", "ltr"]);
	});

	it("leaves a text with no letter at all to the browser", () => {
		expect(placed({ type: "paragraph" }, line("12"))).toEqual([]);
	});

	it("sets an empty line inside an Arabic list by the line before it", () => {
		const items = { type: "listItem", content: [line("الخبرة"), { type: "paragraph" }] };
		expect(placed({ type: "bulletList", content: [items] })).toEqual(["rtl", "rtl", "rtl"]);
	});

	it("places each block where it starts and ends in the text", () => {
		const doc = schema.nodeFromJSON({ type: "doc", content: [list("bulletList", ["ab"])] });
		// <ul>0 <li>1 <p>2 "ab" </p>6 </li>7 </ul>8: the list 0–8, its item 1–7.
		expect(directions(doc)).toEqual([
			{ from: 0, to: 8, dir: "ltr" },
			{ from: 1, to: 7, dir: "ltr" },
		]);
	});
});
