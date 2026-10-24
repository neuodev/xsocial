import { PluginKey } from "@tiptap/pm/state";
import { type Editor, Extension, type Range, ReactRenderer } from "@tiptap/react";
import { Suggestion, type SuggestionProps } from "@tiptap/suggestion";
import { cx } from "class-variance-authority";
import {
	Code,
	FileText,
	Heading1,
	Heading2,
	Heading3,
	ImageIcon,
	List,
	ListChecks,
	ListOrdered,
	type LucideIcon,
	Minus,
	Quote,
	Type,
} from "lucide-react";
import { useEffect, useRef } from "react";

import type { Kind } from "@/editor/embed";

// The menu's sections, in its order.
const GROUPS = ["Text", "Lists", "Blocks", "Media"] as const;
type Group = (typeof GROUPS)[number];

// A block the slash menu turns the line into, or puts after it.
export type Block = {
	title: string;
	group: Group;
	// The markdown that makes it as one types, shown beside it to learn ("#" for Heading 1);
	// null when there is none.
	shortcut: string | null;
	// Other words it is found by: "h1" for "Heading 1".
	keywords: string[];
	icon: LucideIcon;
	// Turns the slash's line (`range`, the slash and what was typed after it) into the block.
	make: (editor: Editor, range: Range) => void;
};

// What every editor offers, the text's own blocks.
const TEXT_BLOCKS: Block[] = [
	{
		title: "Text",
		group: "Text",
		shortcut: null,
		keywords: ["paragraph", "plain"],
		icon: Type,
		make: (editor, range) => editor.chain().focus().deleteRange(range).setParagraph().run(),
	},
	{
		title: "Heading 1",
		group: "Text",
		shortcut: "#",
		keywords: ["h1", "title"],
		icon: Heading1,
		make: (editor, range) =>
			editor.chain().focus().deleteRange(range).setHeading({ level: 1 }).run(),
	},
	{
		title: "Heading 2",
		group: "Text",
		shortcut: "##",
		keywords: ["h2", "subtitle"],
		icon: Heading2,
		make: (editor, range) =>
			editor.chain().focus().deleteRange(range).setHeading({ level: 2 }).run(),
	},
	{
		title: "Heading 3",
		group: "Text",
		shortcut: "###",
		keywords: ["h3"],
		icon: Heading3,
		make: (editor, range) =>
			editor.chain().focus().deleteRange(range).setHeading({ level: 3 }).run(),
	},
	{
		title: "Bulleted list",
		group: "Lists",
		shortcut: "-",
		keywords: ["ul", "unordered", "bullets"],
		icon: List,
		make: (editor, range) => editor.chain().focus().deleteRange(range).toggleBulletList().run(),
	},
	{
		title: "Numbered list",
		group: "Lists",
		shortcut: "1.",
		keywords: ["ol", "ordered", "numbers"],
		icon: ListOrdered,
		make: (editor, range) => editor.chain().focus().deleteRange(range).toggleOrderedList().run(),
	},
	{
		title: "To-do list",
		group: "Lists",
		shortcut: "[]",
		keywords: ["todo", "task", "checkbox", "checklist"],
		icon: ListChecks,
		make: (editor, range) => editor.chain().focus().deleteRange(range).toggleTaskList().run(),
	},
	{
		title: "Quote",
		group: "Blocks",
		shortcut: ">",
		keywords: ["blockquote", "citation"],
		icon: Quote,
		make: (editor, range) => editor.chain().focus().deleteRange(range).setBlockquote().run(),
	},
	{
		title: "Code",
		group: "Blocks",
		shortcut: "```",
		keywords: ["codeblock", "snippet", "pre"],
		icon: Code,
		make: (editor, range) => editor.chain().focus().deleteRange(range).setCodeBlock().run(),
	},
	{
		title: "Divider",
		group: "Blocks",
		shortcut: "---",
		keywords: ["hr", "rule", "separator", "line"],
		icon: Minus,
		make: (editor, range) => editor.chain().focus().deleteRange(range).setHorizontalRule().run(),
	},
];

// Opening the library's picker (picker.tsx) on a kind (any when null), to embed what is picked
// at `at`.
export type Browse = { kind: Kind | null; at: number };

// What an editor with a library offers too: its images, videos and files, from its picker. The
// slash's line goes at once; what is picked lands where it was.
function libraryBlocks(browse: (request: Browse) => void): Block[] {
	const browsing =
		(kind: Kind | null) =>
		(editor: Editor, range: Range): void => {
			editor.chain().focus().deleteRange(range).run();
			browse({ kind, at: range.from });
		};
	return [
		{
			title: "Image or video",
			group: "Media",
			shortcut: null,
			keywords: ["picture", "photo", "media", "library", "movie", "clip"],
			icon: ImageIcon,
			make: browsing(null),
		},
		{
			title: "File",
			group: "Media",
			shortcut: null,
			keywords: ["attachment", "library", "pdf", "document"],
			icon: FileText,
			make: browsing("file"),
		},
	];
}

// The blocks whose title or keywords start with what was typed after the slash, in the menu's
// order; all of them for nothing typed.
//
// | typed  | blocks                                |
// | ------ | ------------------------------------- |
// | ""     | every one                             |
// | "h"    | Heading 1, 2, 3, Divider ("hr")       |
// | "list" | Bulleted list, Numbered list, To-do…  |
// | "todo" | To-do list                            |
export function matching(blocks: Block[], typed: string): Block[] {
	const query = typed.trim().toLowerCase();
	if (query === "") return blocks;
	return blocks.filter((block) =>
		[...block.title.toLowerCase().split(/[\s-]+/), ...block.keywords].some((word) =>
			word.startsWith(query),
		),
	);
}

// A section of the menu: its blocks, each with its place in the whole list (what ↑ and ↓ count).
export type Section = { group: Group; entries: { block: Block; at: number }[] };

// `blocks` in their sections, in the menu's order, leaving out those with none.
//
// | blocks                         | sections                                |
// | ------------------------------ | --------------------------------------- |
// | Heading 1, Heading 2, Divider  | Text (Heading 1 at 0, Heading 2 at 1),  |
// |                                | Blocks (Divider at 2)                   |
export function sections(blocks: Block[]): Section[] {
	const entries = blocks.map((block, at) => ({ block, at }));
	return GROUPS.map((group) => ({
		group,
		entries: entries.filter((entry) => entry.block.group === group),
	})).filter((section) => section.entries.length > 0);
}

// How the editor opens its library's picker; null for an editor with no library, whose menu has
// no media.
type Options = { browse: ((request: Browse) => void) | null };

// The slash menu, Linear-style: typing "/" at a line's start, or after a space, opens a compact
// list of blocks under the caret, in sections, each with the markdown that makes it as one types,
// narrowed as one types ("/head"). ↑ ↓ or the pointer move one highlight; Enter or a click picks;
// Escape closes it, leaving what was typed.
//
//   /
//   ┌──────────────────────────┐
//   │ Text                     │
//   │ T   Text                 │
//   │ H1  Heading 1         #  │   ← highlighted
//   │ H2  Heading 2        ##  │
//   │ Lists                    │
//   │ ≔   Bulleted list     -  │
//   │ …                        │
//   │ Media                    │
//   │ 🖼   Image or video       │
//   └──────────────────────────┘
//
// The list is put inside the editor (not on the page's body), so a click on it counts as inside
// whatever holds the editor (a side peek, which a click outside closes), and placed by the
// suggestion plugin (Floating UI), fixed to the window so the editor's scroller doesn't clip it.
export const SlashMenu = Extension.create<Options>({
	name: "slashMenu",

	addOptions() {
		return { browse: null };
	},

	addProseMirrorPlugins() {
		const { browse } = this.options;
		const blocks = [...TEXT_BLOCKS, ...(browse === null ? [] : libraryBlocks(browse))];
		return [
			Suggestion<Block, Block>({
				pluginKey: new PluginKey("slashMenu"),
				editor: this.editor,
				char: "/",
				floatingUi: { strategy: "fixed" },
				items: ({ query }) => matching(blocks, query),
				command: ({ editor, range, props: block }) => block.make(editor, range),
				render: renderList,
			}),
		];
	},
});

// The suggestion plugin's renderer: the list as a React component inside the editor, which
// item is highlighted kept here, as ↑, ↓ and the pointer move it.
function renderList() {
	let renderer: ReactRenderer<unknown, ListProps> | null = null;
	let unmount: (() => void) | null = null;
	let shown: SuggestionProps<Block, Block> | null = null;
	let highlighted = 0;

	function propsOf(suggested: SuggestionProps<Block, Block>): ListProps {
		return {
			blocks: suggested.items,
			highlighted,
			onPick: suggested.command,
			onHighlight: (at) => {
				if (at === highlighted) return;
				highlighted = at;
				draw();
			},
		};
	}

	function draw() {
		if (renderer === null || shown === null) return;
		renderer.updateProps(propsOf(shown));
	}

	return {
		onStart: (props: SuggestionProps<Block, Block>) => {
			shown = props;
			highlighted = 0;
			renderer = new ReactRenderer(SlashList, {
				editor: props.editor,
				props: propsOf(props),
				className: "z-50",
			});
			props.editor.view.dom.parentElement?.append(renderer.element);
			unmount = props.mount(renderer.element);
		},
		onUpdate: (props: SuggestionProps<Block, Block>) => {
			shown = props;
			highlighted = 0;
			draw();
		},
		onKeyDown: ({ event }: { event: KeyboardEvent }) => {
			if (shown === null) return false;
			const count = shown.items.length;
			// Escape closes the list only, not what holds the editor (a side peek).
			if (event.key === "Escape") {
				event.stopPropagation();
				return true;
			}
			if (count === 0) return false;
			if (event.key === "ArrowDown") highlighted = (highlighted + 1) % count;
			else if (event.key === "ArrowUp") highlighted = (highlighted + count - 1) % count;
			else if (event.key === "Enter") {
				const block = shown.items.at(highlighted);
				if (block !== undefined) shown.command(block);
				return true;
			} else return false;
			draw();
			return true;
		},
		onExit: () => {
			unmount?.();
			renderer?.destroy();
			renderer = null;
			unmount = null;
			shown = null;
		},
	};
}

type ListProps = {
	blocks: Block[];
	highlighted: number;
	onPick: (block: Block) => void;
	onHighlight: (at: number) => void;
};

function SlashList({ blocks, highlighted, onPick, onHighlight }: ListProps) {
	if (blocks.length === 0) return <NoBlock />;
	return (
		<div role="listbox" aria-label="Blocks" className={cx(list, "max-h-[22rem] overflow-y-auto")}>
			{sections(blocks).map((section) => (
				<SectionRows
					key={section.group}
					section={section}
					highlighted={highlighted}
					onPick={onPick}
					onHighlight={onHighlight}
				/>
			))}
		</div>
	);
}

// A section: its name, quiet, then its blocks.
function SectionRows({
	section,
	highlighted,
	onPick,
	onHighlight,
}: {
	section: Section;
	highlighted: number;
	onPick: (block: Block) => void;
	onHighlight: (at: number) => void;
}) {
	return (
		<div className="flex flex-col">
			<div aria-hidden="true" className="px-2 pt-2 pb-1 text-body-sm text-faint">
				{section.group}
			</div>
			{section.entries.map(({ block, at }) => (
				<Row
					key={block.title}
					block={block}
					highlighted={at === highlighted}
					onPick={onPick}
					onHighlight={() => onHighlight(at)}
				/>
			))}
		</div>
	);
}

// What the list says when nothing matches what was typed.
function NoBlock() {
	return (
		<div className={list}>
			<p className="px-2 py-1.5 text-body-md text-mute">No results</p>
		</div>
	);
}

// One block in the list: its icon, title, and the markdown that makes it. Pressing it keeps the
// caret in the editor (the press would move focus to it otherwise), so the block lands where the
// slash was; the pointer over it highlights it, in place of the one the keys had.
function Row({
	block,
	highlighted,
	onPick,
	onHighlight,
}: {
	block: Block;
	highlighted: boolean;
	onPick: (block: Block) => void;
	onHighlight: () => void;
}) {
	const row = useRef<HTMLButtonElement>(null);
	useEffect(() => {
		if (highlighted) row.current?.scrollIntoView({ block: "nearest" });
	}, [highlighted]);
	const Icon = block.icon;
	return (
		<button
			ref={row}
			type="button"
			role="option"
			aria-selected={highlighted}
			onMouseDown={(event) => event.preventDefault()}
			onMouseMove={onHighlight}
			onClick={() => onPick(block)}
			className={cx(
				"flex h-8 w-full shrink-0 cursor-pointer items-center gap-2.5 rounded-sm px-2 text-start text-body-md outline-none select-none",
				highlighted ? "bg-hairline-soft text-ink" : "text-ink/85",
			)}
		>
			<Icon
				aria-hidden="true"
				className={cx("size-4 shrink-0", highlighted ? "text-ink" : "text-mute")}
			/>
			<span className="min-w-0 flex-1 truncate">{block.title}</span>
			<Shortcut shortcut={block.shortcut} />
		</button>
	);
}

// The markdown that makes a block, at its row's end; nothing for a block with none.
function Shortcut({ shortcut }: { shortcut: string | null }) {
	if (shortcut === null) return null;
	return <kbd className="shrink-0 font-mono text-body-sm text-faint">{shortcut}</kbd>;
}

// The list's card, as the menus' (menu.tsx), narrower.
const list =
	"flex w-60 flex-col rounded-md border border-hairline bg-canvas-elevated p-1 shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)]";
