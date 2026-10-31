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
import { type RefObject, useEffect, useRef } from "react";
import type * as Y from "yjs";

import { DrawnCaret } from "@/editor/caret";
import { Directions } from "@/editor/direction";
import { tidy } from "@/editor/editor";
import { Fences } from "@/editor/fences";
import { lineDoc, lineText, postDoc, postText } from "@/editor/plain";
import { fillWith, replaceWith, type Shared, sharing } from "@/editor/shared";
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
// `follows`, a plain field takes a new `value` in while typed in too, around the caret: only the
// span that changed is written, as one step the caret maps through, and its own edits coming
// back are known and left (`isEcho`). For a field of a document many members write at once (a
// strategy's, live/tree.ts): another member's letters show as they type, and the next keystroke
// here carries them on, never writing over them.
//
//   Payroll| for SMEs        ← this member typing at the caret
//   Fast Payroll| for SMEs   ← "Fast " typed by another, the caret still after "Payroll"
//
// `shared`, the field is a part of an item's shared copy (shared.ts) that the members with it
// open write at once: what shows is the copy's, never `value`, each other member's caret drawn,
// and `onChange` still told every change, theirs too, for the item to be saved as everyone now
// sees it. It can't be typed in until the room caught up (`ready`).
export type Format = "line" | "post" | "markdown";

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
	// Takes a new `value` in while typed in, around the caret (a plain format's only).
	follows?: boolean;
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
	follows = false,
}: FieldProps) {
	const latest = useLatest<Calls>({ onChange, onSubmit, onCancel, onFocus, onBlur });
	// The texts it told last, newest at the end, for its own edits coming back as `value` to be
	// known (`isEcho`): a value can come back a keystroke late, so the last few, not the last.
	const told = useRef<string[]>([]);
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
			// Every change told, but another's taken in (`followed`), which came from the value.
			onUpdate: ({ editor: changed, transaction }) => {
				if (transaction.getMeta(FOLLOWED) === true) return;
				const text = textOf(format, changed);
				told.current = [...told.current, text].slice(-TOLD_KEPT);
				latest.current.onChange(text);
			},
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

	// A field of its own shows a new `value`, unless typed in, when it takes it in around the
	// caret if it `follows` and the value isn't its own edit back; a shared one shows its copy.
	// Emptied by its screen (`isCleared`: a comment sent with ⌘↵), it shows so even typed in.
	useEffect(() => {
		if (editor === null || shared !== undefined) return;
		if (textOf(format, editor) === value) return;
		if (!editor.isFocused || isCleared(told.current, value)) return show(editor, format, value);
		if (follows && format !== "markdown" && !isEcho(told.current, value)) {
			followed(editor, format, value);
		}
	}, [editor, format, value, shared, follows]);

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

// How many of its last texts a field keeps, to know its own edits coming back.
const TOLD_KEPT = 8;

// A step's mark, for its update not to be told: another's edit taken in (`followed`).
const FOLLOWED = "followed";

// Whether `value` is the field's own edit coming back: one of the texts it told last, or blank
// when it told a blank one (a blank text is kept as none, coming back "").
//
// | told              | value       | echo |
// | ----------------- | ----------- | ---- |
// | ["Pay", "Payr"]   | "Pay"       | yes: a keystroke late |
// | ["  "]            | ""          | yes  |
// | ["Payroll"]       | "Fast Payroll" | no: another's |
export function isEcho(told: readonly string[], value: string): boolean {
	if (told.includes(value)) return true;
	const last = told.at(-1);
	return value.trim() === "" && last !== undefined && last.trim() === "";
}

// Whether `value` empties the field from its screen, not its own edit back: a text sent (a
// comment's box, ⌘↵ pressed in it) is cleared while the field still has the caret.
//
// | told              | value | cleared |
// | ----------------- | ----- | ------- |
// | ["Fixed", "Fixed."] | ""  | yes: sent |
// | ["Fixed", ""]     | ""    | no: typed away |
// | ["Fixed"]         | "Fix" | no: not empty |
export function isCleared(told: readonly string[], value: string): boolean {
	return value === "" && !isEcho(told, value);
}

// Takes `value` into a plain field being typed in: only the span between what stayed at its
// start and its end is replaced, as one step, so the caret before it stays and one after it
// moves with the text (ProseMirror maps it through the step). Not told as a change (`FOLLOWED`):
// it came from the value. Kept out of undo, which undoes this member's own typing.
function followed(editor: Editor, format: "line" | "post", value: string) {
	const { state } = editor;
	const next = state.schema.nodeFromJSON(plainDoc(format, value));
	const start = state.doc.content.findDiffStart(next.content);
	const ends = state.doc.content.findDiffEnd(next.content);
	if (start === null || ends === null) return;
	// Where the two ends overlap (a letter repeated: "aa" → "aaa"), the end is moved past the
	// start, as ProseMirror's own diff does.
	const overlap = Math.max(0, start - Math.min(ends.a, ends.b));
	const tr = state.tr.replace(start, ends.a + overlap, next.slice(start, ends.b + overlap));
	editor.view.dispatch(tr.setMeta(FOLLOWED, true).setMeta("addToHistory", false));
}

// Fills `field`, a part of a room's copy, with `value` in `format`: what the room's keeper does,
// once, as the room starts (live/room.ts, `fill`). A comment's markdown isn't shared (yet).
//
//   fillShared(doc, "content", "post", "Hi\n• a") → content: a paragraph "Hi", a list of "a"
export function fillShared(doc: Y.Doc, field: string, format: "line" | "post", value: string) {
	fillWith(doc, field, schemaOf(format), plainDoc(format, value));
}

// Replaces what `field` holds with `value`, as one change of the copy (shared.ts, `replaceWith`).
export function replaceShared(doc: Y.Doc, field: string, format: "line" | "post", value: string) {
	replaceWith(doc, field, schemaOf(format), plainDoc(format, value));
}

// A plain format's document for `value` (plain.ts).
function plainDoc(format: "line" | "post", value: string) {
	if (format === "line") return lineDoc(value);
	return postDoc(value);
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
			Fences,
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
