import { Plugin } from "@tiptap/pm/state";
import { type Editor, Node, ReactNodeViewRenderer } from "@tiptap/react";

import { type Embed, embedAt, embedding, embedStart, type Library, onTheWeb } from "@/editor/embed";
import { AssetView, nameOf, textOf } from "@/editor/view";

type Options = { library: Library | null };

// An image, a video or a file in the text, as a block of its own: kept in markdown as
// `![name](asset:<id>)` (embed.ts), shown as the asset it names (view.tsx: an image, a playable
// video, a file's card), a picture on the web as it is. It is one piece: selected with a click,
// moved by dragging, removed with Backspace.
//
// A file pasted or dropped in goes to the library (`library.add`), shown as a placeholder where
// it lands until it is there, then as itself; one the library refuses leaves no trace (the app
// says why).
export const AssetBlock = Node.create<Options>({
	name: "asset",
	group: "block",
	atom: true,
	draggable: true,
	selectable: true,

	addOptions() {
		return { library: null };
	},

	// `upload` marks a placeholder while its file goes up, never kept: what finds it again.
	addAttributes() {
		return {
			src: { default: "" },
			name: { default: "" },
			upload: { default: null, rendered: false },
		};
	},

	// Copied within the editor as the figure it renders; a picture pasted from a web page as one.
	parseHTML() {
		return [
			{ tag: "figure[data-asset]" },
			{
				tag: "img[src]",
				getAttrs: (element) => {
					const src = element.getAttribute("src");
					if (src === null || !onTheWeb(src)) return false;
					return { src, name: element.getAttribute("alt") };
				},
			},
		];
	},

	renderHTML({ HTMLAttributes }) {
		return ["figure", { ...HTMLAttributes, "data-asset": "" }];
	},

	markdownTokenName: "asset",
	markdownTokenizer: {
		name: "asset",
		level: "block",
		start: embedStart,
		tokenize: (text) => {
			const found = embedAt(text);
			if (found === null) return undefined;
			return { type: "asset", raw: found.raw, ...found.embedded };
		},
	},
	parseMarkdown: (token, helpers) =>
		helpers.createNode("asset", { src: token.src, name: token.name }),
	// A placeholder still going up is not kept: it is written once it is there.
	renderMarkdown: (node) => {
		const src = textOf(node.attrs?.src);
		if (src === null) return "";
		return embedding({ name: nameOf(node.attrs?.name), src });
	},

	addNodeView() {
		return ReactNodeViewRenderer(AssetView);
	},

	addProseMirrorPlugins() {
		const { library } = this.options;
		const editor = this.editor;
		if (library === null) return [];
		return [
			new Plugin({
				props: {
					handlePaste: (view, event) => {
						const files = filesOf(event.clipboardData);
						if (files.length === 0) return false;
						upload({ editor, library, files, at: view.state.selection.from });
						return true;
					},
					handleDrop: (view, event, _slice, moved) => {
						if (moved) return false;
						const files = filesOf(event.dataTransfer);
						if (files.length === 0) return false;
						event.preventDefault();
						const dropped = view.posAtCoords({ left: event.clientX, top: event.clientY });
						const at = dropped === null ? view.state.selection.from : dropped.pos;
						upload({ editor, library, files, at });
						return true;
					},
				},
			}),
		];
	},
});

// An image within a sentence ("See ![the team](asset:01) here"), which an asset block, a block
// of its own, can't be: shown as its name on a chip, in the line, and written back as it was
// read, so nothing written (by Claude, say) is lost. Tiptap's reader would otherwise keep its
// name and drop the rest. Moved out of the line onto one of its own, it is read as a block.
//
//   See [🖼 the team] here
export const InlineImage = Node.create({
	name: "inlineImage",
	group: "inline",
	inline: true,
	atom: true,

	addAttributes() {
		return { src: { default: "" }, name: { default: "" } };
	},

	parseHTML() {
		return [{ tag: "span[data-inline-image]" }];
	},

	renderHTML({ node, HTMLAttributes }) {
		const shown = nameOf(node.attrs.name);
		return [
			"span",
			{ ...HTMLAttributes, "data-inline-image": "", class: "inline-image" },
			shown === "" ? nameOf(node.attrs.src) : shown,
		];
	},

	// marked's image: its address as `href`, the text in brackets as `text`.
	markdownTokenName: "image",
	parseMarkdown: (token, helpers) =>
		helpers.createNode("inlineImage", { src: token.href, name: token.text }),
	renderMarkdown: (node) =>
		embedding({ name: nameOf(node.attrs?.name), src: nameOf(node.attrs?.src) }),
});

// The files a paste or a drop carries; none for text, or a block dragged within the editor.
function filesOf(data: DataTransfer | null): File[] {
	if (data === null) return [];
	return Array.from(data.files);
}

// Puts a placeholder for each of `files` at `at`, sends each to the library, and puts what it
// answers in its place.
function upload({
	editor,
	library,
	files,
	at,
}: {
	editor: Editor;
	library: Library;
	files: File[];
	at: number;
}) {
	const placed = files.map((file) => ({ file, key: crypto.randomUUID() }));
	const blocks = placed.map(({ file, key }) => ({
		type: "asset",
		attrs: { src: "", name: file.name, upload: key },
	}));
	editor.chain().focus().insertContentAt(at, blocks).run();
	for (const { file, key } of placed) {
		library.add(file).then(
			(added) => settle({ editor, key, added }),
			() => settle({ editor, key, added: null }),
		);
	}
}

// Embeds what the library answered for the placeholder `key`, or takes the placeholder away when
// it answered nothing; nothing when the placeholder is gone (removed, the editor closed).
function settle({ editor, key, added }: { editor: Editor; key: string; added: Embed | null }) {
	if (editor.isDestroyed) return;
	const at = placeholderAt(editor, key);
	if (at === null) return;
	const { tr } = editor.state;
	if (added === null) tr.delete(at, at + 1);
	else
		tr.setNodeMarkup(at, undefined, { src: `asset:${added.id}`, name: added.name, upload: null });
	editor.view.dispatch(tr);
}

// Where the placeholder `key` is in the text; null when it is gone.
function placeholderAt(editor: Editor, key: string): number | null {
	let found: number | null = null;
	editor.state.doc.descendants((node, at) => {
		if (found !== null) return false;
		if (node.type.name === "asset" && node.attrs.upload === key) found = at;
		return found === null;
	});
	return found;
}

// Embeds `embeds` (picked from the system's picker) where `at` is, in order, replacing the text
// between `at` and `to` (the slash command that asked for them).
export function embed({
	editor,
	embeds,
	at,
	to,
}: {
	editor: Editor;
	embeds: Embed[];
	at: number;
	to: number;
}) {
	const blocks = embeds.map((each) => ({
		type: "asset",
		attrs: { src: `asset:${each.id}`, name: each.name },
	}));
	editor.chain().focus().insertContentAt({ from: at, to }, blocks).run();
}
