import { Type } from "lucide-react";
import { describe, expect, it } from "vitest";

import { type Block, matching, sections } from "@/editor/slash";

// A block for the menu, in its section, found as given; making it does nothing here.
function block(title: string, group: Block["group"], keywords: string[] = []): Block {
	return { title, group, shortcut: null, keywords, icon: Type, make: () => undefined };
}

const BLOCKS = [
	block("Heading 1", "Text", ["h1"]),
	block("Bulleted list", "Lists", ["ul"]),
	block("To-do list", "Lists", ["todo", "task"]),
	block("Divider", "Blocks", ["hr"]),
];

const titles = (blocks: Block[]) => blocks.map((each) => each.title);

describe("matching", () => {
	it("keeps every block while nothing is typed", () => {
		expect(titles(matching(BLOCKS, ""))).toEqual(titles(BLOCKS));
		expect(titles(matching(BLOCKS, "  "))).toEqual(titles(BLOCKS));
	});

	it("finds a block by the start of any word of its title, or a keyword", () => {
		expect(titles(matching(BLOCKS, "h"))).toEqual(["Heading 1", "Divider"]);
		expect(titles(matching(BLOCKS, "list"))).toEqual(["Bulleted list", "To-do list"]);
		expect(titles(matching(BLOCKS, "do"))).toEqual(["To-do list"]);
		expect(titles(matching(BLOCKS, "TASK"))).toEqual(["To-do list"]);
	});

	it("finds none for what no block is called", () => {
		expect(matching(BLOCKS, "table")).toEqual([]);
	});
});

describe("sections", () => {
	it("puts the blocks in their sections, each keeping its place in the whole list", () => {
		const shown = sections(matching(BLOCKS, "h")).map((section) => ({
			group: section.group,
			entries: section.entries.map(({ block: each, at }) => [each.title, at]),
		}));
		expect(shown).toEqual([
			{ group: "Text", entries: [["Heading 1", 0]] },
			{ group: "Blocks", entries: [["Divider", 1]] },
		]);
	});

	it("leaves out a section with no block", () => {
		expect(sections([]).length).toBe(0);
	});
});
