import type { Node as Block, Schema } from "@tiptap/pm/model";
import {
	type EditorState,
	Plugin,
	PluginKey,
	TextSelection,
	type Transaction,
} from "@tiptap/pm/state";
import { Extension } from "@tiptap/react";

// Code written as markdown fences turns into a code block, whatever way its keys came in. Tiptap's
// own rule (```ts then Enter or a space) is skipped by WebKit's composing (a backtick typed
// through a dead key: the field took "```ts" and Enter as plain lines), so this reads the text
// after each change instead, as the field holds it:
//
//   ```ts        Enter               → an empty code block, in TypeScript, the caret in it
//   ```ts⏎const a = 1;⏎```           → a code block holding "const a = 1;", the caret after it
//
// A fence is three backticks and a language, or none: "```", "```ts", "```c++". A line break
// (Shift+Enter) parts lines as Enter does. Only paragraphs are read: in a list or a quote, and in
// a code block, nothing changes.

// What a fence names: its language, or null; none for a line that isn't a fence.
//
//   "```ts" → "ts"; "```" → null; "``` ts", "```ts x", "``ts", "a```" → not a fence
export function fenceOf(line: string): { language: string | null } | null {
	const found = /^```([\w+#.-]*)$/.exec(line);
	if (found === null) return null;
	const language = found[1];
	if (language === undefined || language === "") return { language: null };
	return { language };
}

// A paragraph's lines, parted by its line breaks: "```ts", break, "a" → ["```ts", "a"].
export function linesOf(paragraph: Block): string[] {
	const lines: string[] = [];
	let line = "";
	paragraph.forEach((child) => {
		if (child.type.name !== "hardBreak") {
			line += child.textContent;
			return;
		}
		lines.push(line);
		line = "";
	});
	return [...lines, line];
}

export const Fences = Extension.create({
	name: "fences",

	addProseMirrorPlugins() {
		return [
			new Plugin({
				key: new PluginKey("fences"),
				appendTransaction: (transactions, before, after) => {
					if (!transactions.some((transaction) => transaction.docChanged)) return null;
					return closed(after) ?? opened(before, after);
				},
			}),
		];
	},
});

// The paragraph the caret ends, with where it is: none while text is selected, or the caret is
// elsewhere than a paragraph's end.
function caretParagraph(state: EditorState) {
	const { selection } = state;
	if (!selection.empty) return null;
	const { $from } = selection;
	const paragraph = $from.parent;
	if (paragraph.type.name !== "paragraph" || $from.parentOffset !== paragraph.content.size) {
		return null;
	}
	return { $from, paragraph, holder: $from.node(-1), index: $from.index(-1) };
}

// A fence just closed: the caret's paragraph ends in "```", and a fence opens an earlier line, the
// first of its paragraph, all between in paragraphs. Those lines become one code block, the caret
// in a paragraph after it.
function closed(state: EditorState): Transaction | null {
	const at = caretParagraph(state);
	if (at === null) return null;
	const own = linesOf(at.paragraph);
	if (own.at(-1) !== "```") return null;

	// Back from the caret's paragraph, each earlier one's lines put before, until the first line
	// is a fence: from there to the caret's paragraph's end is the code.
	let lines = own.slice(0, -1);
	for (let index = at.index; index >= 0; index -= 1) {
		const block = at.holder.child(index);
		if (block.type.name !== "paragraph") return null;
		if (index < at.index) lines = [...linesOf(block), ...lines];
		const fence = fenceAt(lines, 0);
		if (fence !== null) {
			const from = at.$from.start(-1) + offsetOf(at.holder, index);
			const code = lines.slice(1).join("\n");
			return coded(state, { from, to: at.$from.after(), fence, code, after: true });
		}
	}
	return null;
}

// The fence `lines`' line `at` is; none past their end, or for a line that isn't one.
function fenceAt(lines: readonly string[], at: number): { language: string | null } | null {
	const line = lines.at(at);
	if (line === undefined) return null;
	return fenceOf(line);
}

// Where the `index`th block of `holder` starts, within it: the sizes of those before it.
function offsetOf(holder: Block, index: number): number {
	let offset = 0;
	for (let at = 0; at < index; at += 1) offset += holder.child(at).nodeSize;
	return offset;
}

// A fence just opened: the caret had ended a paragraph reading "```lang" and now stands in an
// empty line after it (Enter, or a line break). That line and the fence become an empty code
// block, the caret in it.
function opened(before: EditorState, after: EditorState): Transaction | null {
	const was = caretParagraph(before);
	if (was === null) return null;
	const wasLines = linesOf(was.paragraph);
	const fence = fenceAt(wasLines, 0);
	if (fence === null || wasLines.length !== 1) return null;
	const at = caretParagraph(after);
	if (at === null) return null;

	// A line break in the same paragraph: ["```ts", ""].
	const lines = linesOf(at.paragraph);
	if (lines.length === 2 && lines.at(0) === wasLines.at(0) && lines.at(1) === "") {
		return coded(after, {
			from: at.$from.before(),
			to: at.$from.after(),
			fence,
			code: "",
			after: false,
		});
	}
	// Enter: an empty paragraph after one reading the fence.
	if (at.paragraph.content.size !== 0 || at.index === 0) return null;
	const previous = at.holder.child(at.index - 1);
	if (previous.type.name !== "paragraph" || linesOf(previous).join("\n") !== wasLines.at(0)) {
		return null;
	}
	const from = at.$from.before() - previous.nodeSize;
	return coded(after, { from, to: at.$from.after(), fence, code: "", after: false });
}

// `state` with the blocks from `from` to `to` put back as a code block of `fence`'s language
// holding `code`: the caret at its end, or in a paragraph after it (`after`, a fence closed).
// None where the editor has no code blocks.
function coded(
	state: EditorState,
	{
		from,
		to,
		fence,
		code,
		after,
	}: { from: number; to: number; fence: { language: string | null }; code: string; after: boolean },
): Transaction | null {
	const { schema } = state;
	const block = codeBlockOf(schema, fence.language, code);
	if (block === null) return null;
	const paragraph = schema.nodes.paragraph?.create();
	const nodes = after && paragraph !== undefined ? [block, paragraph] : [block];
	const transaction = state.tr.replaceWith(from, to, nodes);
	const caret = after ? from + block.nodeSize + 1 : from + block.nodeSize - 1;
	return transaction.setSelection(TextSelection.create(transaction.doc, caret));
}

// A code block of `language` holding `code`; none where the schema has no code blocks.
function codeBlockOf(schema: Schema, language: string | null, code: string): Block | null {
	const type = schema.nodes.codeBlock;
	if (type === undefined) return null;
	return type.create({ language }, code === "" ? null : schema.text(code));
}
