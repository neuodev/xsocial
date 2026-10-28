import type { JSONContent } from "@tiptap/react";

// Plain text as a rich field shows it, and back (field.tsx): what is kept stays the plain text
// it always was, which the API, the platforms and Claude read as is. Two formats:
//
// - `line`: one line, a title or a name. A line break pasted in becomes a space.
// - `post`: lines, some of them lists, as a post goes out to LinkedIn and X, which take plain
//   text only: a list's items are lines starting "• " or "1. ", which show as a list here.
//
//   Hiring is a team sport.            "Hiring is a team sport.\n
//                                       \n
//     • one bad hire costs a year       • one bad hire costs a year\n
//     • the team sees it first          • the team sees it first"
//
// Only what plain text can carry is a format of its own: lines and lists. Bold or a heading,
// which the platforms would show as asterisks or not at all, aren't offered (field.tsx).

// A line that is a list's item: "• text" (as kept), "- text" or "* text" (as typed or pasted);
// "1. text" or "1) text", its number kept for the list's first.
const BULLET = /^[•*-] (.*)$/;
const NUMBERED = /^(\d+)[.)] (.*)$/;

// The editor's document of `text` in `line`: one paragraph, its line breaks spaces.
//
// | text            | paragraph's text |
// | --------------- | ---------------- |
// | "Why we hire"   | "Why we hire"    |
// | "Why\nwe hire"  | "Why we hire"    |
// | ""              | (empty)          |
export function lineDoc(text: string): JSONContent {
	return { type: "doc", content: [paragraph(text.replace(/\r?\n/g, " "))] };
}

// The text of a `line` document: its words, a break in it a space.
export function lineText(doc: JSONContent): string {
	return blocksOf(doc)
		.map((block) => inlineText(block).replace(/\n/g, " "))
		.join(" ");
}

// The editor's document of `text` in `post`: a paragraph per line (an empty one per empty line),
// the lines that are a list's items together as one list.
//
// | text                         | blocks                                       |
// | ---------------------------- | -------------------------------------------- |
// | "Hi\n\nthere"                | paragraph "Hi", empty paragraph, "there"     |
// | "Hi\n• a\n• b"               | paragraph "Hi", a bullet list of "a", "b"    |
// | "3. a\n4. b"                 | a list numbered from 3, of "a", "b"          |
// | "- a"                        | a bullet list of "a"                         |
export function postDoc(text: string): JSONContent {
	const blocks: JSONContent[] = [];
	for (const line of text.split(/\r?\n/)) {
		const item = itemOf(line);
		if (item === null) {
			blocks.push(paragraph(line));
		} else {
			addItem(blocks, item);
		}
	}
	return { type: "doc", content: blocks };
}

// A line read as a list's item: its list (a bullet list, or a numbered one with the number it
// says), and its text; null for a line that is no item.
//
// | line        | item                          |
// | ----------- | ----------------------------- |
// | "• a"       | bullet, "a"                   |
// | "3) a"      | numbered from 3, "a"          |
// | "•a"        | null (no space after the dot) |
type Item = { list: JSONContent; text: string };
function itemOf(line: string): Item | null {
	const bullet = line.match(BULLET)?.at(1);
	if (bullet !== undefined) return { list: { type: "bulletList" }, text: bullet };
	const numbered = line.match(NUMBERED);
	const number = numbered?.at(1);
	const text = numbered?.at(2);
	if (number === undefined || text === undefined) return null;
	return { list: { type: "orderedList", attrs: { start: Number(number) } }, text };
}

// The text of a `post` document: a line per paragraph, a line per item, "• " before a bullet
// list's and the number before a numbered list's, counted from its first.
//
// | blocks                                   | text                    |
// | ---------------------------------------- | ----------------------- |
// | paragraph "Hi", empty paragraph, "there" | "Hi\n\nthere"           |
// | a list numbered from 3, of "a", "b"      | "3. a\n4. b"            |
// | paragraph "a", a break, "b"              | "a\nb"                  |
export function postText(doc: JSONContent): string {
	return blocksOf(doc)
		.flatMap((block) => {
			if (block.type === "bulletList") return itemsOf(block).map((item) => `• ${item}`);
			if (block.type === "orderedList") {
				const start = startOf(block);
				return itemsOf(block).map((item, at) => `${start + at}. ${item}`);
			}
			return [inlineText(block)];
		})
		.join("\n");
}

// Puts `item` at the end of `blocks`: into the list that ends them when it is of the item's
// kind, or into a new one. "• a" then "• b" make one list; "• a" then "1. b", two.
function addItem(blocks: JSONContent[], { list, text }: Item) {
	const node: JSONContent = { type: "listItem", content: [paragraph(text)] };
	const last = blocks.at(-1);
	if (last !== undefined && last.type === list.type) {
		last.content = [...childrenOf(last), node];
		return;
	}
	blocks.push({ ...list, content: [node] });
}

// A paragraph of `text`; an empty one holds nothing (the editor takes no empty text).
function paragraph(text: string): JSONContent {
	if (text === "") return { type: "paragraph" };
	return { type: "paragraph", content: [{ type: "text", text }] };
}

// A node's children: none when it has no `content`, as Tiptap's JSON leaves it out then.
function childrenOf(node: JSONContent): JSONContent[] {
	return node.content ?? [];
}

// The blocks of a document.
function blocksOf(doc: JSONContent): JSONContent[] {
	return childrenOf(doc);
}

// The items of a list, each as its line's text.
function itemsOf(list: JSONContent): string[] {
	return childrenOf(list).map((item) => childrenOf(item).map(inlineText).join(" "));
}

// The number a numbered list starts at: 1 unless it says.
function startOf(list: JSONContent): number {
	const start = list.attrs?.start;
	return typeof start === "number" ? start : 1;
}

// A block's text: its words, a line break in it a "\n"; an inline node of no text (none the
// fields offer yet) adds nothing.
function inlineText(block: JSONContent): string {
	return childrenOf(block)
		.flatMap((node) => {
			if (node.type === "hardBreak") return ["\n"];
			if (node.text === undefined) return [];
			return [node.text];
		})
		.join("");
}
