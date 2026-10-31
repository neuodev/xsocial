import { TaskItem, TaskList } from "@tiptap/extension-list";
import { Placeholder } from "@tiptap/extensions";
import { Markdown } from "@tiptap/markdown";
import type { Schema } from "@tiptap/pm/model";
import { Editor, EditorContent, type Extensions, type JSONContent, useEditor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { type MouseEvent, type ReactNode, useEffect, useState } from "react";
import type * as Y from "yjs";

import { AssetBlock, embed, InlineImage } from "@/editor/asset";
import { Bubble } from "@/editor/bubble";
import { DrawnCaret } from "@/editor/caret";
import { Directions } from "@/editor/direction";
import type { Library } from "@/editor/embed";
import { Fences } from "@/editor/fences";
import { Picker } from "@/editor/picker";
import { fillWith, replaceWith, type Shared, sharing } from "@/editor/shared";
import { type Browse, SlashMenu } from "@/editor/slash";
import { LibraryContext } from "@/editor/view";
import { useLatest } from "@/latest";

// A rich, Notion-style editor for text kept as markdown, such as an idea: what is written shows
// as it will read (headings, lists, to-dos, quotes, code, bold, links, images, videos, files),
// and it is typed the way markdown is: "# " starts a heading, "- " a list, "[] " a to-do, "> " a
// quote, "```" a code block, `**bold**` and `_italic_` as they close; pasted markdown comes in
// formatted. Besides:
//
// - "/" opens the blocks to turn a line into (slash.tsx), the library's images, videos and
//   files among them, picked from its picker (picker.tsx) or uploaded from the computer;
// - selecting words shows a toolbar over them (bubble.tsx): bold, italic, strike, code, link,
//   headings;
// - a file pasted or dropped in goes to the library and shows where it landed (asset.ts), an
//   image, a playable video or a file's card, dragged elsewhere as one piece;
// - its caret is drawn, a Zed-like bar (caret.ts), not the browser's.
//
//   Why we hire slowly            ← a heading, typed "# Why we hire slowly"
//   • one bad hire costs a year   ← a list, typed "- one bad hire…"
//   ┌─────────────────────────┐
//   │ (the team's photo)      │   ← kept as ![team.png](asset:0192f3a1-…)
//   └─────────────────────────┘
//
// It reads and gives back markdown, so what is stored stays plain text any tool can read (an
// asset as `![name](asset:<id>)`, embed.ts). Tiptap (ProseMirror) runs it.
//
// `onChange` hears the markdown after each change. A new `value` from elsewhere (the app's
// refresh, Claude) replaces what shows, unless the editor is being typed in, so a save coming
// back never moves the caret. `library` is the org's, as the app reaches it, the same for the
// editor's life; with none (null), neither "/" nor a paste offers files, and embeds of the
// library show as they are named.
//
// `shared`, the page is a part of an item's shared copy (shared.ts) that the members with it
// open write at once: what shows is the copy's, never `value` (fill it with `fillPage`), each
// other member's caret drawn, and `onChange` still told every change, theirs too, for the item
// to be saved as everyone now sees it. It can't be typed in until the room caught up.
export function MarkdownEditor({
	value,
	onChange,
	label,
	placeholder,
	library,
	shared,
}: {
	value: string;
	onChange: (markdown: string) => void;
	// What it is, for screen readers: "The idea".
	label: string;
	placeholder?: string;
	library: Library | null;
	// Its part of an item's shared copy; none for a page of its own. Made with the editor: it
	// gains or loses one only by being made again.
	shared?: Shared;
}) {
	// The library's picker, while "/" has it open, and where what is picked goes. Its setter
	// stays the same function for the editor's life, as the slash menu, made once, needs.
	const [browsing, setBrowsing] = useState<Browse | null>(null);
	const latest = useLatest(onChange);
	const editor = useEditor(
		{
			extensions: [
				...pageBlocks(library, shared !== undefined),
				Placeholder.configure({ placeholder }),
				SlashMenu.configure({ browse: library === null ? null : setBrowsing }),
				Directions,
				DrawnCaret,
				...sharing(shared),
			],
			// A shared page shows its copy's part, whatever it is given.
			...(shared === undefined ? { content: value, contentType: "markdown" as const } : {}),
			editable: shared === undefined || shared.ready,
			// Each block (a paragraph, a heading) reads in its own direction, by its first letter: an
			// Arabic line right to left, an English one under it left to right. One direction for
			// the whole text would set every line by the first one's. Lists and quotes, which the
			// browser can't guess, are set by `Directions` (direction.ts).
			textDirection: "auto",
			editorProps: {
				attributes: { class: "markdown-editor", "aria-label": label },
			},
			onUpdate: ({ editor: changed }) => latest.current(tidy(changed.getMarkdown())),
		},
		// Made again for another room's copy (or none): Tiptap binds a copy as it makes an editor.
		[shared?.doc],
	);

	// A page of its own shows a new `value`, unless typed in; a shared one shows its copy.
	useEffect(() => {
		if (editor === null || shared !== undefined || editor.isFocused) return;
		if (tidy(editor.getMarkdown()) === value) return;
		editor.commands.setContent(value, { contentType: "markdown", emitUpdate: false });
	}, [editor, value, shared]);

	// A shared page is typed in once its room caught up: before, what is written could land
	// ahead of the copy the room is still sending.
	const ready = shared === undefined || shared.ready;
	useEffect(() => {
		if (editor !== null && editor.isEditable !== ready) editor.setEditable(ready);
	}, [editor, ready]);

	return (
		<LibraryContext value={library}>
			<Page editor={editor}>
				<EditorContent editor={editor} className="relative" />
				<Toolbar editor={editor} />
			</Page>
			<Browsing
				editor={editor}
				library={library}
				browsing={browsing}
				onClose={() => setBrowsing(null)}
			/>
		</LibraryContext>
	);
}

// The blocks and marks a page has, and how it reads and writes markdown: the editor's own, and
// what a page's part of a room's copy is filled with (`fillPage`), so the copy holds only blocks
// the editor knows. A link opens nothing on a click, which would take the window away from the
// app; where a dragged block or file will land shows as a line in the links' blue. A shared
// page's undo is Yjs's, which undoes this member's edits only, not the others'.
function pageBlocks(library: Library | null, shared: boolean): Extensions {
	return [
		StarterKit.configure({
			link: { openOnClick: false, autolink: true, defaultProtocol: "https" },
			dropcursor: { color: "var(--color-link)", width: 2 },
			...(shared ? { undoRedo: false as const } : {}),
		}),
		Markdown,
		Fences,
		TaskList,
		TaskItem.configure({ nested: true }),
		AssetBlock.configure({ library }),
		InlineImage,
	];
}

// Fills `field`, a page's part of a room's copy, with `markdown`: what the room's keeper does,
// once, as the room starts (live/room.ts, `fill`).
//
//   fillPage(doc, "body", "# Why\n- one") → body: a heading "Why", a list of "one"
export function fillPage(doc: Y.Doc, field: string, markdown: string) {
	const { schema, content } = pageDoc(markdown);
	fillWith(doc, field, schema, content);
}

// Replaces what `field` holds with `markdown`, as one change of the copy: what an outside edit
// (Claude's update of the item) becomes in the room (shared.ts, `replaceWith`).
export function replacePage(doc: Y.Doc, field: string, markdown: string) {
	const { schema, content } = pageDoc(markdown);
	replaceWith(doc, field, schema, content);
}

// `markdown` as a page writes it back: what its editor's `onChange` would say of it, for an item
// as saved to be told apart from what a page holds by what it says, not how it is written.
//
// | markdown        | as a page writes it |
// | --------------- | ------------------- |
// | "* one\n* two"  | "- one\n- two"      |
// | "Hi\n\n\n\nyou" | "Hi\n\nyou"         |
export function pageMarkdown(markdown: string): string {
	return read(markdown, (reader) => tidy(reader.getMarkdown()));
}

// `markdown` as a page's document, and the page's schema.
function pageDoc(markdown: string): { schema: Schema; content: JSONContent } {
	return read(markdown, (reader) => ({ schema: reader.schema, content: reader.getJSON() }));
}

// What `take` reads of `markdown` in an editor made for it alone, never shown, which the
// markdown reader needs (each block reads and writes its own markdown).
function read<T>(markdown: string, take: (reader: Editor) => T): T {
	const reader = new Editor({
		extensions: pageBlocks(null, true),
		content: markdown,
		contentType: "markdown",
	});
	const taken = take(reader);
	reader.destroy();
	return taken;
}

// The library's picker, while "/" has it open: what is picked is embedded where the slash was.
function Browsing({
	editor,
	library,
	browsing,
	onClose,
}: {
	editor: ReturnType<typeof useEditor>;
	library: Library | null;
	browsing: Browse | null;
	onClose: () => void;
}) {
	if (editor === null || library === null || browsing === null) return null;
	const { at } = browsing;
	return (
		<Picker
			library={library}
			kind={browsing.kind}
			anchor={() => lineAt(editor, at)}
			onPick={(embeds) => {
				embed({ editor, embeds, at, to: at });
				onClose();
			}}
			onClose={() => {
				editor.commands.focus(at);
				onClose();
			}}
		/>
	);
}

// The box of the line at `at` on the screen, as wide as the text, for the picker to open under.
function lineAt(editor: NonNullable<ReturnType<typeof useEditor>>, at: number): DOMRect {
	const caret = editor.view.coordsAtPos(Math.min(at, editor.state.doc.content.size));
	const text = editor.view.dom.getBoundingClientRect();
	return new DOMRect(text.left, caret.top, text.width, caret.bottom - caret.top);
}

// The editor's page: as tall as what holds it (a side peek's body, a flex column), so the empty
// space under the text is the editor's too. A press there puts the caret at the end, as Notion
// does; after a block that holds no text (an image, a divider), on the empty line kept after it
// (StarterKit's TrailingNode). A press on the text, or on the toolbar over it, is the editor's own.
function Page({ editor, children }: { editor: ReturnType<typeof useEditor>; children: ReactNode }) {
	function focusEnd(event: MouseEvent<HTMLDivElement>) {
		if (editor === null) return;
		const { target } = event;
		if (target !== event.currentTarget && target !== editor.view.dom.parentElement) return;
		event.preventDefault();
		editor.commands.focus("end");
	}
	return (
		// biome-ignore lint/a11y/noStaticElementInteractions: a mouse shortcut to the text's end; the keyboard is in the text already.
		<div onMouseDown={focusEnd} className="flex flex-1 cursor-text flex-col">
			{children}
		</div>
	);
}

// The toolbar over a selection, once the editor is there.
function Toolbar({ editor }: { editor: ReturnType<typeof useEditor> }) {
	if (editor === null) return null;
	return <Bubble editor={editor} />;
}

// Markdown as the editor's writer gives it, made plain to keep: Tiptap writes a blank line
// kept on purpose (a second empty paragraph in a row) as the HTML entity `&nbsp;`, which would
// show as is wherever the text is read (a card, Claude). Such lines go, blank lines in a row
// become one, as markdown reads them anyway, and the end is trimmed.
//
// | markdown                          | tidy                      |
// | --------------------------------- | ------------------------- |
// | "Hi\n\n&nbsp;\n\nthere"           | "Hi\n\nthere"             |
// | "Hi\n\n\n\nthere\n\n"             | "Hi\n\nthere"             |
// | "a&nbsp;b"                        | "a&nbsp;b"                |
export function tidy(markdown: string): string {
	return markdown
		.split("\n")
		.filter((line) => !/^\s*(&nbsp;| )\s*$/.test(line))
		.join("\n")
		.replace(/\n{3,}/g, "\n\n")
		.trim();
}
