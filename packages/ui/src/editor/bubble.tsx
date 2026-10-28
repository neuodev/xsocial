import { NodeSelection } from "@tiptap/pm/state";
import { type Editor, posToDOMRect, useEditorState } from "@tiptap/react";
import { BubbleMenu } from "@tiptap/react/menus";
import { cx } from "class-variance-authority";
import {
	Bold,
	Code,
	Heading1,
	Heading2,
	Heading3,
	Italic,
	Link,
	type LucideIcon,
	Strikethrough,
	TextQuote,
} from "lucide-react";
import { useState } from "react";

import { sourceOf, useQuoting } from "@/agent/quote";

// The toolbar over selected text, Notion-style: bold, italic, strike, code and link, then the
// headings, each lit while the selection has it, a press toggling it, then in the window, Quote
// to the agent. Link opens a field for the address in its place (Enter sets it, an empty one
// takes it off, Escape goes back).
//
//   ┌───────────────────────────────────────────┐
//   │ B  I  S  <>  🔗 │ H1  H2  H3 │ ❝          │
//   └───────────────────────────────────────────┘
//      the selected words
//
// Not over a block selected whole (an image), nor in a code block, where none of it applies.
// Put inside the editor, as the slash menu is, so a press on it counts as inside a side peek.
export function Bubble({ editor }: { editor: Editor }) {
	const [linking, setLinking] = useState(false);
	return (
		<BubbleMenu
			editor={editor}
			getReferencedVirtualElement={() => ({
				getBoundingClientRect: () => selectionBox(editor),
				// Floating UI places by the anchor's line boxes too (Tiptap's own anchor gives both).
				getClientRects: () => [selectionBox(editor)],
			})}
			// Placed as the element is positioned, `absolute` in the editor's box (Tiptap's React
			// menu makes it so): with `fixed`, Floating UI measured against the editor's box and
			// Tiptap applied it to the window's, the toolbar off by the editor's place in the
			// window, over the sidebar (measured in WebKit). It moves with the text as the screen
			// scrolls.
			options={{
				placement: "top",
				offset: 8,
				strategy: "absolute",
				onHide: () => setLinking(false),
			}}
			shouldShow={({ editor: shown, state, element, view }) => {
				const { selection } = state;
				if (!shown.isEditable || selection.empty) return false;
				if (selection instanceof NodeSelection || shown.isActive("codeBlock")) return false;
				return view.hasFocus() || element.contains(document.activeElement);
			}}
			className="z-[70]"
		>
			<Bar editor={editor} linking={linking} onLinking={setLinking} />
		</BubbleMenu>
	);
}

// What the toolbar stands over: the selection's box as the browser draws it. Tiptap's own (from
// the selection's two ends) has no width when the selection runs on to the start of the next
// block, a line triple-clicked into the next list item (measured in WebKit: 0 wide at the
// line's left edge, where the browser's is 416 wide), which left the toolbar at the editor's
// left edge, over the sidebar. Tiptap's is kept for a selection the browser gives no box.
function selectionBox(editor: Editor): DOMRect {
	const selection = editor.view.dom.ownerDocument.getSelection();
	if (selection !== null && selection.rangeCount > 0) {
		const box = selection.getRangeAt(0).getBoundingClientRect();
		if (box.width > 0 && box.height > 0) return box;
	}
	const { from, to } = editor.state.selection;
	return posToDOMRect(editor.view, from, to);
}

function Bar({
	editor,
	linking,
	onLinking,
}: {
	editor: Editor;
	linking: boolean;
	onLinking: (linking: boolean) => void;
}) {
	if (linking) return <LinkField editor={editor} onDone={() => onLinking(false)} />;
	return <Marks editor={editor} onLink={() => onLinking(true)} />;
}

const bar =
	"flex items-center gap-0.5 rounded-md border border-hairline bg-canvas-elevated p-1 text-ink shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)]";

// What the selection has, read again as it changes, to light each button.
function useMarks(editor: Editor) {
	return useEditorState({
		editor,
		selector: ({ editor: read }) => ({
			bold: read.isActive("bold"),
			italic: read.isActive("italic"),
			strike: read.isActive("strike"),
			code: read.isActive("code"),
			link: read.isActive("link"),
			h1: read.isActive("heading", { level: 1 }),
			h2: read.isActive("heading", { level: 2 }),
			h3: read.isActive("heading", { level: 3 }),
		}),
	});
}

function Marks({ editor, onLink }: { editor: Editor; onLink: () => void }) {
	const marks = useMarks(editor);
	const chain = () => editor.chain().focus();
	return (
		<div className={bar}>
			<Tool label="Bold" icon={Bold} on={marks.bold} onPress={() => chain().toggleBold().run()} />
			<Tool
				label="Italic"
				icon={Italic}
				on={marks.italic}
				onPress={() => chain().toggleItalic().run()}
			/>
			<Tool
				label="Strikethrough"
				icon={Strikethrough}
				on={marks.strike}
				onPress={() => chain().toggleStrike().run()}
			/>
			<Tool label="Code" icon={Code} on={marks.code} onPress={() => chain().toggleCode().run()} />
			<Tool label="Link" icon={Link} on={marks.link} onPress={onLink} />
			<span aria-hidden="true" className="mx-1 h-5 w-px bg-hairline" />
			<Tool
				label="Heading 1"
				icon={Heading1}
				on={marks.h1}
				onPress={() => chain().toggleHeading({ level: 1 }).run()}
			/>
			<Tool
				label="Heading 2"
				icon={Heading2}
				on={marks.h2}
				onPress={() => chain().toggleHeading({ level: 2 }).run()}
			/>
			<Tool
				label="Heading 3"
				icon={Heading3}
				on={marks.h3}
				onPress={() => chain().toggleHeading({ level: 3 }).run()}
			/>
			<QuoteTool editor={editor} />
		</div>
	);
}

// Quote to the agent, after a hairline: the selected text, its blocks on lines of their own,
// with where the editor is (agent/quote.ts), as the window's floating bar quotes text. Only
// where the window quotes (`useQuoting`). Where the editor is, is read as it is pressed: on the
// toolbar's first render the editor isn't in the page yet, so it has no place to read.
function QuoteTool({ editor }: { editor: Editor }) {
	const quote = useQuoting();
	if (quote === null) return null;
	const send = () => {
		const source = sourceOf(editor.view.dom);
		const { from, to } = editor.state.selection;
		const text = editor.state.doc.textBetween(from, to, "\n");
		if (source === null || text.trim() === "") return;
		quote({ text, source });
	};
	return (
		<>
			<span aria-hidden="true" className="mx-1 h-5 w-px bg-hairline" />
			<Tool label="Quote to the agent" icon={TextQuote} on={false} onPress={send} />
		</>
	);
}

// One of the toolbar's buttons. A press keeps the selection (it would move focus to the button
// otherwise, and the toolbar would go).
function Tool({
	label,
	icon: Icon,
	on,
	onPress,
}: {
	label: string;
	icon: LucideIcon;
	on: boolean;
	onPress: () => void;
}) {
	return (
		<button
			type="button"
			aria-label={label}
			aria-pressed={on}
			title={label}
			onMouseDown={(event) => event.preventDefault()}
			onClick={onPress}
			className={cx(
				"flex size-7 cursor-pointer items-center justify-center rounded-sm transition-colors hover:bg-hairline-soft",
				on ? "bg-hairline-soft text-ink" : "text-mute",
			)}
		>
			<Icon aria-hidden="true" className="size-4" />
		</button>
	);
}

// The address of the selection's link, in place of the toolbar: what it links to already, if
// it does. Enter sets it ("acme.com" becomes "https://acme.com"), an empty one takes the link
// off; Escape goes back to the toolbar, the link as it was.
//
//   ┌──────────────────────────────────────┐
//   │ https://acme.com/careers          ⏎  │
//   └──────────────────────────────────────┘
function LinkField({ editor, onDone }: { editor: Editor; onDone: () => void }) {
	const [href, setHref] = useState(() => currentHref(editor));
	function save() {
		const address = addressOf(href);
		const chain = editor.chain().focus().extendMarkRange("link");
		if (address === null) chain.unsetLink().run();
		else chain.setLink({ href: address }).run();
		onDone();
	}
	return (
		<form
			className={cx(bar, "w-80 px-2")}
			onSubmit={(event) => {
				event.preventDefault();
				save();
			}}
		>
			<input
				// biome-ignore lint/a11y/noAutofocus: the field opens on asking for it, to type in.
				autoFocus
				aria-label="Link address"
				placeholder="Paste or type a link…"
				value={href}
				onChange={(event) => setHref(event.target.value)}
				onKeyDown={(event) => {
					if (event.key !== "Escape") return;
					event.stopPropagation();
					editor.commands.focus();
					onDone();
				}}
				className="h-7 min-w-0 flex-1 bg-transparent text-body-sm text-ink outline-none placeholder:text-faint"
			/>
		</form>
	);
}

// The address the selection links to already; empty when it doesn't.
function currentHref(editor: Editor): string {
	const href: unknown = editor.getAttributes("link").href;
	if (typeof href !== "string") return "";
	return href;
}

// The address to link to from what was typed: as it is with a scheme (`https:`, `mailto:`),
// a web address without one; null when nothing was typed.
//
// | typed                  | address                 |
// | ---------------------- | ----------------------- |
// | "acme.com/careers"     | https://acme.com/careers |
// | "https://acme.com"     | https://acme.com        |
// | "mailto:jane@acme.com" | mailto:jane@acme.com    |
// | "  "                   | null                    |
export function addressOf(typed: string): string | null {
	const address = typed.trim();
	if (address === "") return null;
	if (/^[a-z][a-z0-9+.-]*:/i.test(address)) return address;
	return `https://${address}`;
}
