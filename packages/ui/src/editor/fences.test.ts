// @vitest-environment happy-dom
import { Markdown } from "@tiptap/markdown";
import { Editor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { afterEach, describe, expect, it } from "vitest";

import { Fences, fenceOf } from "@/editor/fences";

// An editor as a comment's field has it, with fences read. Input rules are off, so text comes in
// as WebKit's composing brings it: none of Tiptap's own rules ever sees it.
let editor: Editor | null = null;
function field(): Editor {
	editor = new Editor({
		element: document.body.appendChild(document.createElement("div")),
		extensions: [StarterKit.configure({ trailingNode: false }), Markdown, Fences],
		enableInputRules: false,
	});
	return editor;
}
afterEach(() => editor?.destroy());

// Types `text` at the caret, a character at a time.
function type(on: Editor, text: string) {
	for (const char of text) on.commands.insertContent(char);
}

// The blocks, by type, language and text: "codeBlock ts: const a = 1;", "paragraph: ".
function blocks(on: Editor): string[] {
	const doc = on.getJSON();
	return (doc.content ?? []).map((block) => {
		const text = (block.content ?? []).map((child) => child.text ?? "\n").join("");
		const language = block.attrs?.language ?? "";
		return `${block.type}${language === "" ? "" : ` ${language}`}: ${text}`;
	});
}

describe("fenceOf", () => {
	it("reads three backticks and a language, or none", () => {
		expect(fenceOf("```ts")).toEqual({ language: "ts" });
		expect(fenceOf("```c++")).toEqual({ language: "c++" });
		expect(fenceOf("```")).toEqual({ language: null });
		for (const line of ["``` ts", "```ts x", "``ts", "a```"]) expect(fenceOf(line)).toBeNull();
	});
});

describe("Fences", () => {
	it("opens a code block on Enter after a fence, the caret in it", () => {
		const on = field();
		type(on, "```ts");
		on.commands.splitBlock();
		type(on, "const a = 1;");

		expect(blocks(on)).toEqual(["codeBlock ts: const a = 1;"]);
	});

	it("opens one on a line break too", () => {
		const on = field();
		type(on, "```");
		on.commands.setHardBreak();

		expect(blocks(on)).toEqual(["codeBlock: "]);
	});

	it("makes the lines between a fence and its closing one a code block", () => {
		const on = field();
		// Lines already written plain, as the field took them while WebKit composed.
		on.commands.setContent({
			type: "doc",
			content: ["Look:", "```ts", "const a = 1;", "return a;", "``"].map((text) => ({
				type: "paragraph",
				content: [{ type: "text", text }],
			})),
		});
		on.commands.focus("end");
		type(on, "`");
		type(on, "Then");

		expect(blocks(on)).toEqual([
			"paragraph: Look:",
			"codeBlock ts: const a = 1;\nreturn a;",
			"paragraph: Then",
		]);
	});

	it("leaves a fence alone with nothing after it, and backticks that aren't one", () => {
		const on = field();
		type(on, "```ts");
		expect(blocks(on)).toEqual(["paragraph: ```ts"]);

		on.commands.clearContent();
		type(on, "use ``` to fence code");
		expect(blocks(on)).toEqual(["paragraph: use ``` to fence code"]);
	});
});
