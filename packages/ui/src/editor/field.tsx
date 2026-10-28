import Collaboration from "@tiptap/extension-collaboration";
import CollaborationCaret from "@tiptap/extension-collaboration-caret";
import { ListItem } from "@tiptap/extension-list";
import { Placeholder } from "@tiptap/extensions";
import { Markdown } from "@tiptap/markdown";
import {
	type Editor,
	EditorContent,
	Extension,
	type Extensions,
	getSchema,
	useEditor,
} from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { prosemirrorJSONToYXmlFragment } from "@tiptap/y-tiptap";
import { type RefObject, useEffect } from "react";
import type { Awareness } from "y-protocols/awareness";
import type * as Y from "yjs";

import { DrawnCaret } from "@/editor/caret";
import { Directions } from "@/editor/direction";
import { tidy } from "@/editor/editor";
import { lineDoc, lineText, postDoc, postText } from "@/editor/plain";
import { useLatest } from "@/latest";

// A field of text written where it shows, rich as its format allows, for every editor that
// isn't a page's body (editor.tsx): a post, a title, a comment, a strategy's field. It takes
// and gives back its text as it is kept, the format's (plain.ts, markdown), and draws its caret
// (caret.ts) and each line's direction (direction.ts) as the page's editor does.
//
// | format     | what it shows                    | kept as                    | Enter      |
// | ---------- | -------------------------------- | -------------------------- | ---------- |
// | `line`     | one line: a title, a name        | its text                   | submits    |
// | `post`     | lines and lists, a post's        | plain text, "• " for lists | a new line |
// | `markdown` | lines, lists, bold, links, code  | markdown: a comment        | a new line |
//
// ⌘↵ / Ctrl+↵ submits in each; Escape cancels when it can, or goes on to what holds the field.
// A new `value` from elsewhere (the app's refresh, Claude) replaces what shows only while the
// field isn't being typed in: replaced under the caret, the text would move it to its end.
//
// `shared`, the field is a part of an item's shared copy (live/room.ts) that the members with
// it open write at once: what shows is the copy's, never `value` (Yjs merges every keystroke,
// each caret kept), each other member's caret and selection drawn in their avatar's colour with
// their name, and `onChange` still told every change, theirs too, for the item to be saved
// as everyone now sees it. It can't be typed in until the room caught up (`ready`).
//
//   Hiring is a team sport.|      ← this member's caret, the drawn bar
//   Most teams| know it.          ← Omar's, in his colour, "omar" over it
export type Format = "line" | "post" | "markdown";

// Who writes in a shared field, for the others' editors: their member id, the name over their
// caret and its colour (their avatar's, `tintColorOf`).
export type Writer = { member: string; name: string; color: string };

// A field's part of a room's copy: the room's document and awareness, the part's name
// ("content", "firstComment"), whether the room caught up, and who writes here.
export type Shared = {
	doc: Y.Doc;
	awareness: Awareness;
	field: string;
	ready: boolean;
	writer: Writer;
};

type FieldProps = {
	value: string;
	onChange: (value: string) => void;
	// What it is, for screen readers: "The post", "Issue title".
	label: string;
	placeholder?: string;
	format: Format;
	onSubmit?: () => void;
	onCancel?: () => void;
	onFocus?: () => void;
	onBlur?: () => void;
	// Takes the caret as it appears, after its text (a draft's text as its page opens).
	focusOnMount?: boolean;
	// Its type, as GrowingText takes it: "min-h-72 text-body-lg text-ink".
	className?: string;
	// Its part of an item's shared copy, for its members to write at once; none for a field of
	// its own. Made with the field: a field gains or loses it only by being made again.
	shared?: Shared;
};

// What the field calls, as passed last (`useLatest`): the editor is made once.
type Calls = Pick<FieldProps, "onChange" | "onSubmit" | "onCancel" | "onFocus" | "onBlur">;
type Latest = RefObject<Calls>;

export function TextEditor({
	value,
	onChange,
	label,
	placeholder,
	format,
	onSubmit,
	onCancel,
	onFocus,
	onBlur,
	focusOnMount = false,
	className = "text-body-md text-ink",
	shared,
}: FieldProps) {
	const latest = useLatest<Calls>({ onChange, onSubmit, onCancel, onFocus, onBlur });
	// The value as passed last, for the field to catch up with as it is left: one that came
	// while it was typed in was held back (below), and shows once the typing stops.
	const passed = useLatest(value);
	const editor = useEditor(
		{
			extensions: extensionsOf(format, placeholder, latest, shared),
			// A shared field shows its copy's part, whatever it is given.
			...(shared === undefined ? contentOf(format, value) : {}),
			editable: shared === undefined || shared.ready,
			autofocus: focusOnMount ? "end" : false,
			textDirection: "auto",
			editorProps: {
				attributes: {
					class: `text-field text-field-${format} ${className}`,
					role: "textbox",
					"aria-label": label,
					"aria-multiline": format === "line" ? "false" : "true",
				},
				// One line takes a pasted text's lines as one, joined by spaces.
				handlePaste: (view, event) => {
					if (format !== "line" || event.clipboardData === null) return false;
					const text = event.clipboardData.getData("text/plain").replace(/\r?\n/g, " ");
					view.dispatch(view.state.tr.insertText(text));
					return true;
				},
			},
			onUpdate: ({ editor: changed }) => latest.current.onChange(textOf(format, changed)),
			onFocus: () => latest.current.onFocus?.(),
			onBlur: ({ editor: left }) => {
				const behind = shared === undefined && textOf(format, left) !== passed.current;
				if (behind) show(left, format, passed.current);
				latest.current.onBlur?.();
			},
		},
		// Made again for another room's copy (or none): Tiptap binds a copy as it makes an editor.
		[shared?.doc],
	);

	// A field of its own shows a new `value`, unless typed in; a shared one shows its copy.
	useEffect(() => {
		if (editor === null || shared !== undefined || editor.isFocused) return;
		if (textOf(format, editor) === value) return;
		show(editor, format, value);
	}, [editor, format, value, shared]);

	// A shared field is typed in once its room caught up: before, what is written could land
	// ahead of the copy the room is still sending.
	const ready = shared === undefined || shared.ready;
	useEffect(() => {
		if (editor !== null && editor.isEditable !== ready) editor.setEditable(ready);
	}, [editor, ready]);

	return <EditorContent editor={editor} className="relative min-w-0" />;
}

// The editor's starting content for `value` in `format`: markdown read as markdown, the plain
// formats as their documents (plain.ts).
function contentOf(format: Format, value: string) {
	if (format === "markdown") return { content: value, contentType: "markdown" as const };
	if (format === "line") return { content: lineDoc(value) };
	return { content: postDoc(value) };
}

// The text the editor holds, as `format` keeps it.
function textOf(format: Format, editor: Editor): string {
	if (format === "markdown") return tidy(editor.getMarkdown());
	if (format === "line") return lineText(editor.getJSON());
	return postText(editor.getJSON());
}

// Shows `value` in the editor, as if it had always held it: no update is told for it.
function show(editor: Editor, format: Format, value: string) {
	if (format === "markdown") {
		editor.commands.setContent(value, { contentType: "markdown", emitUpdate: false });
		return;
	}
	const doc = format === "line" ? lineDoc(value) : postDoc(value);
	editor.commands.setContent(doc, { emitUpdate: false });
}

// Fills `field`, a part of a room's copy, with `value` in `format`: what the room's keeper does,
// once, as the room starts (live/room.ts, `fill`). A comment's markdown isn't shared (yet).
//
//   fillShared(doc, "content", "post", "Hi\n• a") → content: a paragraph "Hi", a list of "a"
export function fillShared(doc: Y.Doc, field: string, format: "line" | "post", value: string) {
	const content = format === "line" ? lineDoc(value) : postDoc(value);
	prosemirrorJSONToYXmlFragment(schemaOf(format), content, doc.getXmlFragment(field));
}

// Replaces what `field` holds with `value`, as one change of the copy: what an outside edit
// (Claude's update of the item) becomes in the room, the keeper's to make. The members' carets
// stay at their places, as near as the new text allows.
export function replaceShared(doc: Y.Doc, field: string, format: "line" | "post", value: string) {
	doc.transact(() => {
		const part = doc.getXmlFragment(field);
		part.delete(0, part.length);
		fillShared(doc, field, format, value);
	});
}

// A format's blocks, as its editor has them, for `fillShared`.
function schemaOf(format: Format) {
	return getSchema(extensionsOf(format, undefined, { current: { onChange: () => {} } }));
}

// The blocks and marks each format offers, with the field's keys, placeholder (when it has
// one), caret and directions, and when shared, its copy and the others' carets. A post offers
// only what plain text carries (lines, lists, links seen as links); a line, paragraphs only,
// which Enter never splits (it submits) and a paste joins (`handlePaste`), so it is one.
function extensionsOf(
	format: Format,
	placeholder: string | undefined,
	latest: Latest,
	shared?: Shared,
): Extensions {
	const shown = placeholder === undefined ? [] : [Placeholder.configure({ placeholder })];
	const common = [...shown, Directions, DrawnCaret, keysOf(format, latest), ...sharing(shared)];
	// A shared field's undo is Yjs's, which undoes this member's edits only, not the others'.
	const undo = shared === undefined ? {} : { undoRedo: false as const };
	if (format === "markdown") {
		return [
			StarterKit.configure({
				link: { openOnClick: false, autolink: true },
				trailingNode: false,
				...undo,
			}),
			Markdown,
			...common,
		];
	}
	if (format === "line") return [StarterKit.configure({ ...NOTHING, ...undo }), ...common];
	return [
		StarterKit.configure({
			...NOTHING,
			bulletList: {},
			orderedList: {},
			listKeymap: {},
			link: { openOnClick: false, autolink: true },
			...undo,
		}),
		FLAT_ITEM,
		...common,
	];
}

// StarterKit with every block and mark off but paragraphs and text, and undo: what each plain
// format turns back on. No line break (Shift+Enter starts a line, as Enter does), and no empty
// line kept after a list at the end (it would be kept as a trailing "\n").
const NOTHING = {
	blockquote: false,
	bold: false,
	bulletList: false,
	code: false,
	codeBlock: false,
	dropcursor: false,
	gapcursor: false,
	hardBreak: false,
	heading: false,
	horizontalRule: false,
	italic: false,
	link: false,
	listItem: false,
	listKeymap: false,
	orderedList: false,
	strike: false,
	trailingNode: false,
	underline: false,
} as const;

// A shared field's extensions: its part of the room's copy, and the other members' carets and
// selections from the room's awareness, this member's own put there as `writer` (with their
// member id, for the room to forget them as they leave). None for a field of its own.
function sharing(shared: Shared | undefined): Extensions {
	if (shared === undefined) return [];
	return [
		Collaboration.configure({ fragment: shared.doc.getXmlFragment(shared.field) }),
		CollaborationCaret.configure({
			provider: { awareness: shared.awareness },
			user: shared.writer,
			render: caretOf,
			selectionRender: (user: Record<string, unknown>) => ({
				class: "remote-selection",
				style: `--remote: ${colorOf(user)}`,
			}),
		}),
	];
}

// Another member's caret: a bar in their colour, taking no width (so the text never moves for
// it), their name over it. styles.css, `.remote-caret`.
function caretOf(user: Record<string, unknown>): HTMLElement {
	const caret = document.createElement("span");
	caret.className = "remote-caret";
	caret.style.setProperty("--remote", colorOf(user));
	if (typeof user.name !== "string") return caret;
	const name = document.createElement("span");
	name.className = "remote-caret-name";
	name.textContent = user.name;
	caret.append(name);
	return caret;
}

// A member's colour, as their awareness carries it (`Writer`); the ink for one that carries none.
function colorOf(user: Record<string, unknown>): string {
	if (typeof user.color === "string") return user.color;
	return "var(--color-ink)";
}

// A post's list item: one line, never a list within it, which plain text couldn't keep.
const FLAT_ITEM = ListItem.extend({ content: "paragraph" });

// The field's keys: ⌘↵ submits; Enter submits one line, and starts a new line in the others;
// Escape cancels, or goes on to what holds the field when it can't.
function keysOf(format: Format, latest: Latest) {
	return Extension.create({
		name: "fieldKeys",
		addKeyboardShortcuts() {
			const submit = () => {
				latest.current.onSubmit?.();
				return true;
			};
			return {
				"Mod-Enter": submit,
				Enter: () => (format === "line" ? submit() : false),
				Escape: () => {
					const cancel = latest.current.onCancel;
					if (cancel === undefined) return false;
					cancel();
					return true;
				},
			};
		},
	});
}
