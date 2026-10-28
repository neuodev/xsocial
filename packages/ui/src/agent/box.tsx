import { Placeholder } from "@tiptap/extensions";
import { PluginKey } from "@tiptap/pm/state";
import {
	type Editor,
	EditorContent,
	Extension,
	Node,
	type NodeViewProps,
	NodeViewWrapper,
	type Range,
	ReactNodeViewRenderer,
	ReactRenderer,
	useEditor,
} from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { Suggestion, type SuggestionProps } from "@tiptap/suggestion";
import { cx } from "class-variance-authority";
import type { LucideIcon } from "lucide-react";
import { useEffect, useRef } from "react";

import { iconOf, QuoteChip, ReferenceChip } from "@/agent/chip";
import {
	type Choice,
	keyOf,
	type Offer,
	type Scope,
	scopeText,
	sectionsOf,
	typedOf,
} from "@/agent/choices";
import { commandChoices, commandText } from "@/agent/commands";
import { type Quote, quoteOfAttrs, takeQuotes } from "@/agent/quote";
import { docOf, type Reference, referenceOf, textOf } from "@/agent/reference";
import { DrawnCaret } from "@/editor/caret";
import { useLatest } from "@/latest";
import { More } from "@/more";
import { Skeleton } from "@/skeleton";

// The text of a message to the agent, as it is written: plain text, its references inline as
// chips (reference.ts), Linear-style. It is Tiptap (ProseMirror) with only paragraphs, line
// breaks and references: no headings, lists or bold, as the agent reads what is written as it is.
//
//   ┌──────────────────────────────────────────────────┐
//   │ [💡 Why we hire slowly] draft a post from this,   │
//   │ in my voice|                                     │
//   └──────────────────────────────────────────────────┘
//
// - Enter or ⌘Enter (Ctrl+Enter elsewhere) sends (`onSubmit`); Shift+Enter starts a new line.
// - "@" at the start of the text or after a space opens a menu of what can be referenced
//   (`find`: the org's ideas, posts, leads, … and the page beside the extension's panel),
//   searched as one types; Enter, Tab or a click puts the one highlighted in as a chip, ↑ ↓
//   move, Escape closes it, leaving what was typed. A chip is one piece: Backspace after it takes
//   it out whole.
// - A kind's name first ("@leads jane", choices.ts) searches in that kind alone, shown at the
//   menu's top; picking a kind from the menu writes its name; Backspace with nothing typed after
//   the name takes the name out, searching everywhere again.
// - "/" at the very start of the message opens the same menu with the commands (commands.ts:
//   "/compact"), narrowed as one types; picking one writes it ("/compact "), Enter then sends it.
// - Pasted files go to `onFiles`, which holds them (the composer: each, images too, a chip in
//   the text, `insertReferences`); dropped ones are left to what holds the box.
//
// The editor, made once, for what holds the box to draw (`MessageText`), to put chips in at the
// caret (`insertReferences`) and to empty once a message is sent (`clearText`). It starts with
// `draft` (its markers drawn as chips), the caret at its end, focused; `onChange` hears the text
// after each change, each chip as its marker. Null on the very first render, before Tiptap has
// made it.
export function useMessageBox({
	draft,
	placeholder,
	find,
	onChange,
	onSubmit,
	onFiles,
}: {
	draft: string;
	placeholder: string;
	find: (query: string) => Promise<Offer>;
	onChange: (text: string) => void;
	onSubmit: () => void;
	onFiles: (files: File[]) => void;
}): Editor | null {
	// The editor is made once; what it calls reads what was passed last.
	const latest = useLatest({ placeholder, find, onChange, onSubmit, onFiles });
	const editor = useEditor({
		extensions: [
			StarterKit.configure(PLAIN),
			Placeholder.configure({ placeholder: () => latest.current.placeholder }),
			ReferenceNode,
			QuoteNode,
			ReferenceMenu.configure({ find: (query) => latest.current.find(query) }),
			CommandMenu,
			SendOnEnter.configure({ onSubmit: () => latest.current.onSubmit() }),
			DrawnCaret,
		],
		content: docOf(draft),
		autofocus: "end",
		editorProps: {
			attributes: {
				class: "message-box",
				dir: "auto",
				role: "textbox",
				"aria-multiline": "true",
				"aria-label": "Message the Xsocial agent",
			},
			handlePaste: (_view, event) => {
				if (event.clipboardData === null) return false;
				const files = Array.from(event.clipboardData.files);
				if (files.length === 0) return false;
				latest.current.onFiles(files);
				return true;
			},
			// Dropped files are the box's round it (conversation.tsx), not the text's.
			handleDrop: (_view, event) => event.dataTransfer?.types.includes("Files") === true,
		},
		onUpdate: ({ editor: changed }) => latest.current.onChange(textOf(changed.getJSON())),
	});

	// Text quoted to the agent from anywhere in the window (quoting.tsx) lands here, at the
	// caret, as its chip: those sent while the box wasn't shown first.
	useEffect(() => {
		if (editor === null) return;
		return takeQuotes((quote) => insertQuote(editor, quote));
	}, [editor]);

	return editor;
}

// Puts `quote` in the text at the caret, as its chip, the caret after it: a quote ends its line
// in the message (reference.ts, `textOf`), so what is typed after it is its own.
//
//   "Why |" + a line of #42 → "Why [❝ Clef takes… · #42 Collect assessments]|"
function insertQuote(editor: Editor, quote: Quote) {
	const attrs = { text: quote.text, ...quote.source };
	editor.chain().focus().insertContent({ type: "quote", attrs }).run();
}

// The text being written, as the box's editor draws it; its caret is placed in this box
// (editor/caret.ts), hence `relative`.
export function MessageText({ editor }: { editor: Editor | null }) {
	return <EditorContent editor={editor} className="relative min-w-0" />;
}

// Puts `references` in the text at the caret, as chips, a space after each, and keeps the caret
// after them: a file attached lands where one is writing.
//
//   "Summarise |" + Q3 deck.pdf → "Summarise [📄 Q3 deck.pdf] |"
export function insertReferences(editor: Editor | null, references: Reference[]) {
	if (editor === null || references.length === 0) return;
	const content = references.flatMap((reference) => [
		{ type: "reference", attrs: { ...reference } },
		{ type: "text", text: " " },
	]);
	editor.chain().focus().insertContent(content).run();
}

// Empties the text once its message is sent, ready for the next.
export function clearText(editor: Editor | null) {
	if (editor === null) return;
	editor.commands.setContent(docOf(""));
}

// Puts `written`, a message that couldn't be sent, back in the box, its chips as they were,
// before whatever was typed since (on a new line), the caret at the end; gives the box's text
// now, for what holds it to keep.
//
//   written "Hi @[A](idea:i1)", nothing typed since → "Hi @[A](idea:i1)"
//   written "Hi @[A](idea:i1)", typed "and more"     → "Hi @[A](idea:i1)\nand more"
export function restoreText(editor: Editor | null, written: string): string {
	if (editor === null) return written;
	const typed = textOf(editor.getJSON());
	const text = joined(written, typed);
	editor.commands.setContent(docOf(text));
	editor.commands.focus("end");
	return text;
}

function joined(written: string, typed: string): string {
	if (typed.trim() === "") return written;
	return `${written}\n${typed}`;
}

// StarterKit with all but plain text turned off: paragraphs, line breaks (Shift+Enter), undo.
const PLAIN = {
	blockquote: false,
	bold: false,
	bulletList: false,
	code: false,
	codeBlock: false,
	dropcursor: false,
	gapcursor: false,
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

// A reference in the text: an inline atom (selected, copied and deleted as one piece), its kind,
// id and title as attributes, drawn as its chip. Copied within the box, it comes back as itself.
const ReferenceNode = Node.create({
	name: "reference",
	group: "inline",
	inline: true,
	atom: true,
	selectable: true,

	addAttributes() {
		return {
			kind: { default: "" },
			id: { default: "" },
			title: { default: "" },
		};
	},

	parseHTML() {
		return [{ tag: "span[data-reference]" }];
	},

	renderHTML({ HTMLAttributes }) {
		return ["span", { ...HTMLAttributes, "data-reference": "" }];
	},

	// Its text when copied out of the box as plain text: its title.
	renderText({ node }) {
		return String(node.attrs.title);
	},

	addNodeView() {
		return ReactNodeViewRenderer(ReferenceView, { as: "span" });
	},
});

// A quote in the text (quote.ts): its text and where it is from, kept as its node's attributes,
// shown as a chip, sent as markdown's quote (`textOf`).
const QuoteNode = Node.create({
	name: "quote",
	group: "inline",
	inline: true,
	atom: true,
	selectable: true,

	addAttributes() {
		return {
			text: { default: "" },
			title: { default: "" },
			kind: { default: null },
			id: { default: null },
		};
	},

	parseHTML() {
		return [{ tag: "span[data-quote]" }];
	},

	renderHTML({ HTMLAttributes }) {
		return ["span", { ...HTMLAttributes, "data-quote": "" }];
	},

	// Its text when copied out of the box as plain text: what it quotes.
	renderText({ node }) {
		return String(node.attrs.text);
	},

	addNodeView() {
		return ReactNodeViewRenderer(QuoteView, { as: "span" });
	},
});

// A quote node as its chip, highlighted while the caret selects it; nothing for one missing what
// it needs (none should be).
function QuoteView({ node, selected }: NodeViewProps) {
	const quote = quoteOfAttrs(node.attrs);
	if (quote === null) return null;
	return (
		<NodeViewWrapper as="span">
			<QuoteChip quote={quote} selected={selected} />
		</NodeViewWrapper>
	);
}

// A reference node as its chip, highlighted while the caret selects it (`selected`: arrowed onto,
// or the first Backspace before it, which the second then takes off); nothing for one missing
// what it needs (none should be).
function ReferenceView({ node, selected }: NodeViewProps) {
	const reference = referenceOf(node.attrs);
	if (reference === null) return null;
	return (
		<NodeViewWrapper as="span">
			<ReferenceChip reference={reference} selected={selected} />
		</NodeViewWrapper>
	);
}

// Which boxes' "@" menu shows something to pick now, so their Enter picks rather than sends.
const CHOOSING = new WeakMap<Editor, boolean>();

// Enter sends, and so does ⌘Enter (Ctrl+Enter elsewhere), as in Slack or Linear, unless the "@"
// menu shows something to pick, which Enter then picks (`ReferenceMenu`); with nothing found,
// Enter still sends. Keys go to the extensions in priority order, the highest first; 1000 puts
// it plainly before Tiptap's own (its core keymap's Enter, which starts a new paragraph, and its
// hard break's ⌘Enter, a line break WebKit draws with a second caret below the first), whatever
// order they are listed in. Shift+Enter is left to Tiptap: a new line.
const SendOnEnter = Extension.create<{ onSubmit: () => void }>({
	name: "sendOnEnter",
	priority: 1000,

	addOptions() {
		return { onSubmit: () => {} };
	},

	addKeyboardShortcuts() {
		const send = () => {
			if (CHOOSING.get(this.editor) === true) return false;
			this.options.onSubmit();
			return true;
		};
		return { Enter: send, "Mod-Enter": send };
	},
});

// What "@" offers for what was typed after it (choices.ts).
type MenuOptions = { find: (query: string) => Promise<Offer> };

// How to ask for what comes after the choices a search gave, by the list it gave (the one the
// suggestion plugin shows): kept beside it, as the plugin keeps only the list.
const MORE = new WeakMap<Choice[], () => Promise<Offer>>();

// The choices a search gave, its way to more kept beside them (`MORE`).
async function offered(find: MenuOptions["find"], query: string): Promise<Choice[]> {
	const offer = await find(query);
	if (offer.more !== null) MORE.set(offer.choices, offer.more);
	return offer.choices;
}

// The "@" menu: what can be referenced for what follows the "@", spaces and all ("@why we
// hire"), asked for once typing pauses (150ms); the one picked goes in as a chip, a space after
// it, in place of the "@" and what was typed. A kind picked to search in (`pick`) is written
// instead, and the menu stays open on it.
//
//   "Draft from @why we|" → menu: Ideas · Why we hire slowly → Enter →
//   "Draft from [💡 Why we hire slowly] |"
//   "@lea|" → menu: Search in · Leads → Enter → "@leads |" → menu: the first leads
const ReferenceMenu = Extension.create<MenuOptions>({
	name: "referenceMenu",
	// Before SendOnEnter, so its Enter picks while the menu shows something.
	priority: 1100,

	addOptions() {
		return { find: async () => ({ choices: [], more: null }) };
	},

	addProseMirrorPlugins() {
		const { find } = this.options;
		return [
			Suggestion<Choice, Choice>({
				pluginKey: new PluginKey("referenceMenu"),
				editor: this.editor,
				char: "@",
				allowSpaces: true,
				debounce: 150,
				// Over the caret, as the box sits at the agent's foot; fixed to the window, so the
				// box's scroller doesn't clip it.
				placement: "top-start",
				floatingUi: { strategy: "fixed" },
				items: ({ query }) => offered(find, query),
				command: ({ editor, range, props: choice }) => pick(editor, range, choice),
				render: renderMenu,
			}),
		];
	},
});

// The "/" menu: the commands whose name starts with what follows the "/" (commands.ts), only at
// the very start of the message, where Claude Code reads a command; the one picked is written
// in place of the "/" and what was typed, the menu then closed on its space.
//
//   "/|" → menu: Commands · Compact the chat → Enter → "/compact |" → Enter sends it
//   "Hi /|" → no menu: a "/" in the text
const CommandMenu = Extension.create({
	name: "commandMenu",
	// Before SendOnEnter, so its Enter picks while the menu shows something.
	priority: 1100,

	addProseMirrorPlugins() {
		return [
			Suggestion<Choice, Choice>({
				pluginKey: new PluginKey("commandMenu"),
				editor: this.editor,
				char: "/",
				startOfLine: true,
				// The message's first character: its first paragraph opens at 0, its text at 1.
				allow: ({ range }) => range.from === 1,
				placement: "top-start",
				floatingUi: { strategy: "fixed" },
				items: ({ query }) => commandChoices(query),
				command: ({ editor, range, props: choice }) => pick(editor, range, choice),
				render: renderMenu,
			}),
		];
	},
});

// Puts the choice picked in place of the "@" or "/" and what was typed (`range`): a reference as
// its chip and a space; a kind to search in as "@", its name and a space, for the menu to go on
// in; a command as "/", its name and a space.
//
//   "@why we" + Why we hire slowly → "[💡 Why we hire slowly] "
//   "@lea" + Leads                 → "@leads "
//   "/comp" + Compact the chat     → "/compact "
function pick(editor: Editor, range: Range, choice: Choice) {
	if (choice.kind === "command") {
		editor.chain().focus().insertContentAt(range, commandText(choice.command)).run();
		return;
	}
	if (choice.kind === "scope") {
		editor
			.chain()
			.focus()
			.insertContentAt(range, `@${scopeText(choice.scope)}`)
			.run();
		return;
	}
	editor
		.chain()
		.focus()
		.insertContentAt(range, [
			{ type: "reference", attrs: { ...choice.reference } },
			{ type: "text", text: " " },
		])
		.run();
}

// Backspace right after a kind's name ("@leads |"), nothing typed after it: takes the name out,
// leaving the "@", to search everywhere again. False for any other Backspace, the text's.
//
//   "@leads |" → "@|"; "@leads j|" → the text's Backspace: "@leads |"
function leaveScope(shown: SuggestionProps<Choice, Choice>): boolean {
	const { scope, words } = typedOf(shown.query);
	if (scope === null || words !== "") return false;
	shown.editor
		.chain()
		.deleteRange({ from: shown.range.from + 1, to: shown.range.to })
		.run();
	return true;
}

// The suggestion plugin's renderer: the menu as a React component inside the editor (so a press
// on it counts as inside whatever holds the box), which one is highlighted kept here, as ↑, ↓
// and the pointer move it; and what is loaded after the first choices as the menu scrolls near
// its end (`loadMore`): what the app finds of every kind, under the kinds shown at once, or,
// searching in one kind, its next pages.
function renderMenu() {
	let renderer: ReactRenderer<unknown, MenuProps> | null = null;
	let unmount: (() => void) | null = null;
	let shown: SuggestionProps<Choice, Choice> | null = null;
	let highlighted = 0;
	// The choices of the pages after the first, and how to ask for the one after them.
	let added: Choice[] = [];
	let more: (() => Promise<Offer>) | null = null;
	let loading = false;

	// Every choice the menu holds: the search's first page, then those loaded after it.
	function all(): Choice[] {
		if (shown === null) return [];
		return [...shown.items, ...added];
	}

	function propsOf(suggested: SuggestionProps<Choice, Choice>): MenuProps {
		return {
			choices: all(),
			scope: typedOf(suggested.query).scope,
			next: nextKey(),
			highlighted,
			onPick: suggested.command,
			onHighlight: (at) => {
				if (at === highlighted) return;
				highlighted = at;
				draw();
			},
			onMore: loadMore,
		};
	}

	// What names the next page while there is one, for `More` to ask for each page once: how
	// many choices come before it ("10", then "20").
	function nextKey(): string | null {
		if (more === null) return null;
		return String(all().length);
	}

	function draw() {
		if (renderer === null || shown === null) return;
		CHOOSING.set(shown.editor, all().length > 0);
		renderer.updateProps(propsOf(shown));
	}

	// What the menu shows now, and whether the box's Enter is the menu's. A new search's choices
	// start afresh: none added, the highlight on the first, and its own way to more.
	function show(props: SuggestionProps<Choice, Choice>) {
		if (shown === null || shown.items !== props.items) {
			added = [];
			more = moreOf(props.items);
			highlighted = 0;
		}
		shown = props;
		CHOOSING.set(props.editor, all().length > 0);
	}

	// The next page, added under what the menu holds; dropped when a new search came meanwhile.
	async function loadMore() {
		const ask = more;
		if (ask === null || loading || shown === null) return;
		const searched = shown.items;
		loading = true;
		const offer = await ask();
		loading = false;
		if (shown === null || shown.items !== searched) return;
		added = [...added, ...offer.choices];
		more = offer.more;
		draw();
	}

	// ↑ and ↓ move round the list; Enter and Tab pick; Escape closes the menu only, not what holds
	// the box (the agent's panel); Backspace right after a kind's name takes it out
	// (`leaveScope`). Any other key is the text's.
	function steer(event: KeyboardEvent): boolean {
		if (shown === null) return false;
		if (event.key === "Escape") {
			event.stopPropagation();
			return true;
		}
		if (event.key === "Backspace") return leaveScope(shown);
		const choices = all();
		const count = choices.length;
		if (count === 0) return false;
		if (event.key === "ArrowDown") highlighted = (highlighted + 1) % count;
		else if (event.key === "ArrowUp") highlighted = (highlighted + count - 1) % count;
		else if (event.key === "Enter" || event.key === "Tab") {
			const choice = choices.at(highlighted);
			if (choice !== undefined) shown.command(choice);
			return true;
		} else return false;
		draw();
		return true;
	}

	return {
		onStart: (props: SuggestionProps<Choice, Choice>) => {
			show(props);
			renderer = new ReactRenderer(ChoiceMenu, {
				editor: props.editor,
				props: propsOf(props),
				className: "z-[70]",
			});
			props.editor.view.dom.parentElement?.append(renderer.element);
			unmount = props.mount(renderer.element);
		},
		onUpdate: (props: SuggestionProps<Choice, Choice>) => {
			show(props);
			draw();
		},
		onKeyDown: ({ event }: { event: KeyboardEvent }) => steer(event),
		onExit: (props: SuggestionProps<Choice, Choice>) => {
			CHOOSING.delete(props.editor);
			unmount?.();
			renderer?.destroy();
			renderer = null;
			unmount = null;
			shown = null;
			added = [];
			more = null;
		},
	};
}

// How to ask for more after the choices a search gave (`MORE`); null when there is no more.
function moreOf(choices: Choice[]): (() => Promise<Offer>) | null {
	const more = MORE.get(choices);
	if (more === undefined) return null;
	return more;
}

type MenuProps = {
	choices: Choice[];
	// The kind searched in alone ("@leads jane"); null searching everywhere.
	scope: Scope | null;
	// What names the next page of that kind while there is one; null after the last.
	next: string | null;
	highlighted: number;
	onPick: (choice: Choice) => void;
	onHighlight: (at: number) => void;
	onMore: () => void;
};

const MENU =
	"flex max-h-80 w-80 flex-col overflow-y-auto rounded-md border border-hairline bg-canvas-elevated p-1 shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.16)]";

// The menu over the caret, Linear-style: its sections (Search in, This tab, Ideas, Posts, …),
// each a quiet heading over its rows; nothing while nothing is found nor on its way. Searching
// everywhere, the kinds show at once, and while what the app finds is on its way, a row's
// skeleton under them, which asks for it as it shows. Searching in one kind, that kind at its
// top instead, and what was found of it under it, or that nothing was; while there is more of
// it, a row's skeleton at the end, which asks for the next page as it scrolls in.
//
//   ┌──────────────────────────────────────┐      ┌──────────────────────────────────────┐
//   │ Ideas                                │      │ [👤 Leads]                           │
//   │ 💡 Why we hire slowly        Hiring  │      │ 👤 Jane Doe       Founder at Acme    │
//   │ Posts                                │      │ 👤 Jane Roe       Head of People     │
//   │ ✎  Hiring is a team sport.   Draft   │      └──────────────────────────────────────┘
//   │ Search in                            │
//   │ 👤 Leads                     @leads  │
//   └──────────────────────────────────────┘
function ChoiceMenu({ choices, scope, next, highlighted, onPick, onHighlight, onMore }: MenuProps) {
	if (scope !== null) {
		return (
			<div role="listbox" aria-label={`Reference: ${scope.section}`} className={MENU}>
				<ScopeLabel scope={scope} />
				<NothingFound choices={choices} />
				<Rows
					choices={choices}
					highlighted={highlighted}
					onPick={onPick}
					onHighlight={onHighlight}
				/>
				<More next={next} onMore={onMore}>
					<RowSkeleton />
				</More>
			</div>
		);
	}
	if (choices.length === 0 && next === null) return null;
	return (
		<div role="listbox" aria-label={labelOf(choices)} className={MENU}>
			{sectionsOf(choices).map((grouped) => (
				<div key={grouped.section} className="flex flex-col">
					<div aria-hidden="true" className="px-2 pt-2 pb-1 text-body-sm text-faint">
						{grouped.section}
					</div>
					{grouped.entries.map(({ choice, at }) => (
						<ChoiceRow
							key={keyOf(choice)}
							choice={choice}
							highlighted={at === highlighted}
							onPick={onPick}
							onHighlight={() => onHighlight(at)}
						/>
					))}
				</div>
			))}
			<More next={next} onMore={onMore}>
				<RowSkeleton />
			</More>
		</div>
	);
}

// What the menu is to a screen reader: the "/" menu's "Command", else the "@" menu's "Reference".
function labelOf(choices: Choice[]): string {
	if (choices.at(0)?.kind === "command") return "Command";
	return "Reference";
}

// The rows of what was found in one kind, under its label, without section headings.
function Rows({
	choices,
	highlighted,
	onPick,
	onHighlight,
}: Pick<MenuProps, "choices" | "highlighted" | "onPick" | "onHighlight">) {
	return choices.map((choice, at) => (
		<ChoiceRow
			key={keyOf(choice)}
			choice={choice}
			highlighted={at === highlighted}
			onPick={onPick}
			onHighlight={() => onHighlight(at)}
		/>
	));
}

// The kind searched in, as a quiet chip at the menu's top: its icon and its name.
function ScopeLabel({ scope }: { scope: Scope }) {
	const Icon = iconOf(scope.kind);
	return (
		<div className="px-1 pt-1 pb-1.5">
			<span className="inline-flex h-6 items-center gap-1.5 rounded-sm bg-hairline-soft px-2 text-body-sm text-ink">
				<Icon aria-hidden="true" className="size-3.5 text-mute" />
				{scope.section}
			</span>
		</div>
	);
}

// A row on its way, in a row's shape: its icon, and its title.
function RowSkeleton() {
	return (
		<div className="flex h-8 items-center gap-2.5 px-2">
			<Skeleton className="size-4 shrink-0" label="Loading more" />
			<Skeleton className="h-3 w-40" />
		</div>
	);
}

// Searching in one kind, that nothing of it holds what was typed.
function NothingFound({ choices }: { choices: Choice[] }) {
	if (choices.length > 0) return null;
	return <div className="px-2 py-1.5 text-body-sm text-faint">Nothing found</div>;
}

// One choice: its kind's icon, its title, and what says more of it at the end (a kind to search
// in: the name that searches in it, "@leads"). Pressing it keeps the caret in the box, so the
// chip lands where the "@" was; the pointer over it highlights it.
function ChoiceRow({
	choice,
	highlighted,
	onPick,
	onHighlight,
}: {
	choice: Choice;
	highlighted: boolean;
	onPick: (choice: Choice) => void;
	onHighlight: () => void;
}) {
	const row = useRef<HTMLButtonElement>(null);
	useEffect(() => {
		if (highlighted) row.current?.scrollIntoView({ block: "nearest" });
	}, [highlighted]);
	const shown = shownOf(choice);
	const Icon = shown.icon;
	return (
		<button
			ref={row}
			type="button"
			role="option"
			aria-selected={highlighted}
			onMouseDown={(event) => event.preventDefault()}
			onMouseMove={onHighlight}
			onClick={() => onPick(choice)}
			className={cx(
				"flex h-8 w-full shrink-0 cursor-pointer items-center gap-2.5 rounded-sm px-2 text-start text-body-md outline-none select-none",
				highlighted ? "bg-hairline-soft text-ink" : "text-ink/85",
			)}
		>
			<Icon
				aria-hidden="true"
				className={cx("size-4 shrink-0", highlighted ? "text-ink" : "text-mute")}
			/>
			<Title title={shown.title} />
			<Detail detail={shown.detail} />
		</button>
	);
}

// What a choice's row shows: its icon, its title, and what says more of it.
//
//   Why we hire slowly (idea, Hiring) → 💡, "Why we hire slowly", "Hiring"
//   Leads to search in               → 👤, "Leads", "@leads"
//   the command compact              → ⇲, "Compact the chat", "/compact"
function shownOf(choice: Choice): { icon: LucideIcon; title: string; detail: string | null } {
	if (choice.kind === "command") {
		return {
			icon: choice.command.icon,
			title: choice.command.title,
			detail: commandText(choice.command).trim(),
		};
	}
	if (choice.kind === "scope") {
		return {
			icon: iconOf(choice.scope.kind),
			title: choice.scope.section,
			detail: `@${scopeText(choice.scope).trim()}`,
		};
	}
	return {
		icon: iconOf(choice.reference.kind),
		title: choice.reference.title,
		detail: choice.detail,
	};
}

// A choice's title, read in its own direction (an Arabic one right to left, `bdi`) but laid at
// the row's left like every other, beside its icon, rather than pushed to the right.
//
//   💡 xhire launch video: "Post today…"
//   💡 السلام عليكم ورحمة الله وبركاته        Art, Music
function Title({ title }: { title: string }) {
	return <bdi className="min-w-0 flex-1 truncate text-left">{title}</bdi>;
}

// What says more of a choice (an idea's tags, a post's status), quiet, at its row's end.
function Detail({ detail }: { detail: string | null }) {
	if (detail === null) return null;
	return <span className="max-w-32 shrink-0 truncate text-body-sm text-faint">{detail}</span>;
}
