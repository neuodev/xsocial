import { getSchema } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { describe, expect, it } from "vitest";

import { lineDoc, lineText, postDoc, postText } from "@/editor/plain";

// The blocks a rich field holds, as field.tsx has them: a document `postDoc` makes must be one
// the editor takes.
const schema = getSchema([StarterKit]);

// `text` through the editor and back, the document checked against the editor's blocks.
function throughPost(text: string): string {
	const doc = postDoc(text);
	schema.nodeFromJSON(doc).check();
	return postText(doc);
}

describe("post", () => {
	it("keeps lines and empty lines as they are", () => {
		expect(throughPost("Hiring is a team sport.\n\nMost teams know it.")).toBe(
			"Hiring is a team sport.\n\nMost teams know it.",
		);
		expect(throughPost("")).toBe("");
	});

	it("makes the lines starting with a bullet one list, kept with •", () => {
		const doc = postDoc("Why:\n• one bad hire costs a year\n- the team sees it first");
		expect(doc.content?.map((block) => block.type)).toEqual(["paragraph", "bulletList"]);
		expect(postText(doc)).toBe("Why:\n• one bad hire costs a year\n• the team sees it first");
	});

	it("numbers a list from its first item's number", () => {
		expect(throughPost("3. listen\n9) decide")).toBe("3. listen\n4. decide");
	});

	it("makes a bullet list and a numbered one two lists", () => {
		const doc = postDoc("• a\n1. b");
		expect(doc.content?.map((block) => block.type)).toEqual(["bulletList", "orderedList"]);
	});

	it("leaves a line that only looks like an item a line", () => {
		expect(postDoc("•a").content?.map((block) => block.type)).toEqual(["paragraph"]);
		expect(postDoc("2024 was good").content?.map((block) => block.type)).toEqual(["paragraph"]);
	});

	it("keeps Arabic lines and lists as they are", () => {
		expect(throughPost("لماذا نوظف ببطء\n• الخبرة\n• الفريق")).toBe(
			"لماذا نوظف ببطء\n• الخبرة\n• الفريق",
		);
	});

	it("writes a line break inside a line as a new line", () => {
		const doc = {
			type: "doc",
			content: [
				{
					type: "paragraph",
					content: [
						{ type: "text", text: "a" },
						{ type: "hardBreak" },
						{ type: "text", text: "b" },
					],
				},
			],
		};
		expect(postText(doc)).toBe("a\nb");
	});
});

describe("line", () => {
	it("keeps one line, a pasted line break a space", () => {
		const doc = lineDoc("Why we\nhire slowly");
		schema.nodeFromJSON(doc).check();
		expect(lineText(doc)).toBe("Why we hire slowly");
	});

	it("keeps an empty line empty", () => {
		expect(lineText(lineDoc(""))).toBe("");
	});
});
