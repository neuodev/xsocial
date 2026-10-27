import type { Node as Block } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import { Extension } from "@tiptap/react";

import { directionOf } from "@/markdown";

// The editor's text direction (`textDirection: "auto"`) gives every block `dir="auto"`, which
// sets a paragraph or a heading by its first letter. A list or a quote holds no words of its own,
// only blocks with a `dir` of their own, which the browser's guess skips, so it reads left to
// right whatever its language: an Arabic list's bullets hung past the text's right edge, its
// items indented on the left. Here each list and quote goes by its first letter instead, and
// each item by its list, as `Markdown` lays them out (markdown.tsx):
//
//   • the experience              (an English list: bullets and indent on the left)
//               الخبرة •           (an Arabic one: bullets and indent on the right)
//                 قربها من الـ role •   (a nested Arabic list, indented further right)
//
// Only how the text shows changes: the markdown kept has no direction in it.
export const Directions = Extension.create({
	name: "directions",

	addProseMirrorPlugins() {
		const key = new PluginKey<DecorationSet>("directions");
		return [
			new Plugin({
				key,
				// Worked out again only when the text changes, not as the caret moves.
				state: {
					init: (_, { doc }) => decorate(doc),
					apply: (transaction, set) => (transaction.docChanged ? decorate(transaction.doc) : set),
				},
				props: { decorations: (state) => key.getState(state) },
			}),
		];
	},
});

// A block's direction, where it starts and ends in the text: what `decorate` marks it with.
export type Placed = { from: number; to: number; dir: "rtl" | "ltr" | "auto" };

// The blocks that hold blocks rather than words, set by their own first letter.
const HOLDERS = new Set(["bulletList", "orderedList", "taskList", "blockquote"]);
// A list's items, set by their list's first letter, so all of a list's bullets sit on one side.
const ITEMS = new Set(["listItem", "taskItem"]);

// Each list, item and quote of the text, with its direction, in order. A list of
// "الخبرة", "the role" is rtl, and both its items with it; a list under an item goes by its own.
//
// | text                                  | placed                                 |
// | ------------------------------------- | -------------------------------------- |
// | `- الخبرة` / `- the role`             | list rtl, item rtl, item rtl           |
// | `- the role` / `- الخبرة`             | list ltr, item ltr, item ltr           |
// | `> «السلام»`                          | quote rtl                              |
// | `- 1, 2, 3`                           | list auto, item auto (no letter)       |
export function directions(doc: Block): Placed[] {
	const placed: Placed[] = [];
	doc.descendants((node, from, parent) => {
		const words = wordsFor(node, parent);
		if (words === null) return;
		placed.push({ from, to: from + node.nodeSize, dir: directionOf(words) });
	});
	return placed;
}

// The words a block's direction is read from: its own for a list or a quote, its list's for an
// item; null for the rest, which keep the browser's guess (`dir="auto"`).
function wordsFor(node: Block, parent: Block | null): string | null {
	const name = node.type.name;
	if (HOLDERS.has(name)) return node.textContent;
	if (ITEMS.has(name) && parent !== null) return parent.textContent;
	return null;
}

// The directions as decorations: each marks its block `data-dir="rtl"` (or ltr, auto), which
// styles.css turns into its `direction`, over the one `dir="auto"` gives it. Not `dir` itself: a
// to-do item draws itself and puts its `dir="auto"` back on every change, over a decoration's.
function decorate(doc: Block): DecorationSet {
	const decorations = directions(doc).map(({ from, to, dir }) =>
		Decoration.node(from, to, { "data-dir": dir }),
	);
	return DecorationSet.create(doc, decorations);
}
