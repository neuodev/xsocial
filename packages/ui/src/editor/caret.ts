import { Plugin, PluginKey } from "@tiptap/pm/state";
import type { EditorView } from "@tiptap/pm/view";
import { Extension } from "@tiptap/react";

// The editor's caret, drawn by the editor rather than the browser, Zed-like: a 2px bar in the
// accent blue (styles.css, `.editor-caret`), as tall as the line it is on, steady while the
// caret moves and blinking once it rests (`REST_MS`), not at all for a reduced-motion setting.
//
//   …already enabled them, and now we▌      ← the bar, on the line, not past it
//
// The browser's own caret is 1px, can't be styled, and on WebKit sits on the text's very edge:
// at the start of an Arabic line, the field's right edge, it was lost to sight; on an empty line
// after a line break it stood two lines tall. This one is placed where the browser would put
// its own (the selection's head, measured), kept within the editor's width and within one line.
// The browser's is hidden by the editor's class (`drawn-caret`), given through the plugin's
// attributes: ProseMirror writes the editor's `class` itself, over one set by hand.

// How long the caret rests before it blinks: it stays lit while it moves or the text is typed.
const REST_MS = 500;

// The bar's width, styles.css's `.editor-caret`.
const BAR_PX = 2;

export const DrawnCaret = Extension.create({
	name: "drawnCaret",

	addProseMirrorPlugins() {
		return [
			new Plugin({
				key: new PluginKey("drawnCaret"),
				props: { attributes: { class: "drawn-caret" } },
				view: (view) => new CaretView(view),
			}),
		];
	},
});

// Where the bar goes, in its holder's box (the element round the editor's text): `left` and
// `top` from the holder's top-left corner, `height` one line.
export type Bar = { left: number; top: number; height: number };

// The bar for a caret measured at `caret` (the browser's box for it, on the screen), on a line
// `lineHeight` tall (null when the line's style doesn't say), in a holder at `holder`.
//
// - As tall as the line, centred on the caret's box when that is the shorter (a box is as tall
//   as the letters, a line taller): a 20px box on a 28px line → height 28, top 4px above it.
// - Never taller than the line, from the box's top (WebKit's box for a caret on an empty line
//   after a line break spans two): a 56px box on a 28px line → height 28, top the box's.
// - Within the holder: a caret on its right edge (an Arabic line's start) is drawn just inside
//   it, `width − 2` px from its left, never past where it would be clipped.
//
// | caret box (left, top, height) | line | holder (left, top, width) | bar (left, top, height) |
// | ----------------------------- | ---- | ------------------------- | ----------------------- |
// | 110, 210, 20                  | 28   | 100, 200, 600             | 10, 6, 28               |
// | 100, 200, 56                  | 28   | 100, 200, 600             | 0, 0, 28                |
// | 700, 200, 28                  | 28   | 100, 200, 600             | 598, 0, 28              |
// | 120, 200, 20                  | null | 100, 200, 600             | 20, 0, 20               |
export function barOf({
	caret,
	lineHeight,
	holder,
}: {
	caret: { left: number; top: number; height: number };
	lineHeight: number | null;
	holder: { left: number; top: number; width: number };
}): Bar {
	// One line tall; the box's own height when the line's isn't known.
	const height = lineHeight ?? caret.height;
	// Centred on a box shorter than the line ((28 − 20) / 2 = 4 px above it), from the top of
	// one taller.
	const lift = Math.max(0, (height - caret.height) / 2);
	// Within the holder's width: 700 − 100 = 600 → at most 600 − 2 = 598.
	const left = Math.min(Math.max(0, caret.left - holder.left), holder.width - BAR_PX);
	return { left, top: caret.top - holder.top - lift, height };
}

// The bar of one editor: made as the editor is, placed again after every change to the text or
// the selection, and as the editor gains or loses focus, scrolls (an editor that scrolls in its
// own box, the agent's message box) or changes width.
class CaretView {
	private view: EditorView;
	private readonly bar: HTMLDivElement;
	private rest: ReturnType<typeof setTimeout> | null = null;
	private readonly resized: ResizeObserver;
	private readonly redraw = () => this.draw();

	constructor(view: EditorView) {
		this.view = view;
		this.bar = view.dom.ownerDocument.createElement("div");
		this.bar.className = "editor-caret";
		this.bar.setAttribute("aria-hidden", "true");
		this.bar.hidden = true;
		view.dom.parentElement?.append(this.bar);
		for (const name of EVENTS) view.dom.addEventListener(name, this.redraw);
		this.resized = new ResizeObserver(this.redraw);
		this.resized.observe(view.dom);
		this.draw();
	}

	update(view: EditorView) {
		this.view = view;
		this.draw();
	}

	destroy() {
		for (const name of EVENTS) this.view.dom.removeEventListener(name, this.redraw);
		this.resized.disconnect();
		if (this.rest !== null) clearTimeout(this.rest);
		this.bar.remove();
	}

	// Shows the bar at the caret, or hides it: with the editor not focused, or with the caret
	// scrolled out of the editor's own box.
	private draw() {
		const { view, bar } = this;
		const placed = view.hasFocus() ? placeOf(view) : null;
		if (placed === null) {
			bar.hidden = true;
			return;
		}
		bar.hidden = false;
		bar.style.transform = `translate(${placed.left}px, ${placed.top}px)`;
		bar.style.height = `${placed.height}px`;
		this.restart();
	}

	// Lit while it moves; blinking once it has rested `REST_MS`.
	private restart() {
		this.bar.classList.remove("blinking");
		if (this.rest !== null) clearTimeout(this.rest);
		this.rest = setTimeout(() => this.bar.classList.add("blinking"), REST_MS);
	}
}

// What moves the caret, or what it is drawn against, without a change to the editor's state:
// focus, a letter composed (its marked text growing), the editor's own box scrolled.
const EVENTS = ["focus", "blur", "compositionupdate", "compositionend", "scroll"] as const;

// The bar for `view`'s caret, in the box of the element round its text; null when there is
// nothing to measure, or the caret is scrolled out of the editor's own box.
function placeOf(view: EditorView): Bar | null {
	const holder = view.dom.parentElement;
	const caret = caretBox(view);
	if (holder === null || caret === null) return null;
	const shown = view.dom.getBoundingClientRect();
	if (caret.top + caret.height <= shown.top || caret.top >= shown.bottom) return null;
	const box = holder.getBoundingClientRect();
	return barOf({
		caret,
		lineHeight: lineHeightAt(view),
		holder: { left: box.left, top: box.top, width: box.width },
	});
}

// A box on the screen, as the caret is measured.
type Box = { left: number; top: number; height: number };

// Where the browser would draw its caret, on the screen: the selection's head, measured as a
// collapsed range there (its own idea of the place, Arabic and English mixed included). WebKit
// gives no box for that range at the end of a right-to-left line (measured: none at "السلام
// عليكم|", one at "Hello|"), so then the caret is put by the letter before it, at its trailing
// edge, or the letter after it, at its leading edge (`edgeOf`); by the editor (an empty line)
// when there is no letter on either side.
function caretBox(view: EditorView): Box | null {
	const selection = view.dom.ownerDocument.getSelection();
	const focus = selection?.focusNode;
	if (selection !== null && focus != null && view.dom.contains(focus)) {
		const offset = selection.focusOffset;
		const at = boxOf(view, focus, offset, offset);
		if (at !== null) return at;
		const before = letterBox(view, focus, offset - 1);
		if (before !== null) return { ...before.box, left: edgeOf(before, "trailing") };
		const after = letterBox(view, focus, offset);
		if (after !== null) return { ...after.box, left: edgeOf(after, "leading") };
	}
	const coords = view.coordsAtPos(view.state.selection.head);
	return { left: coords.left, top: coords.top, height: coords.bottom - coords.top };
}

// A letter measured: its box, its edges, and whether it reads right to left (`readsRtl`).
export type Letter = { box: Box; right: number; rtl: boolean };

// Where the caret stands by `letter`: after it (its trailing edge) or before it (its leading),
// as its own script reads, an Arabic letter from the right.
//
// | letter (left–right) | reads         | edge     | x   |
// | ------------------- | ------------- | -------- | --- |
// | م 440–455           | right to left | trailing | 440 |
// | o 77–84             | left to right | trailing | 84  |
// | ا 520–527           | right to left | leading  | 527 |
export function edgeOf(letter: Letter, edge: "leading" | "trailing"): number {
	const trailing = edge === "trailing";
	if (letter.rtl === trailing) return letter.box.left;
	return letter.right;
}

// The letters that read right to left: Arabic, Hebrew and their kin, as `directionOf` reads a
// line's (markdown.tsx).
const RIGHT_TO_LEFT =
	/[\p{Script=Arabic}\p{Script=Hebrew}\p{Script=Syriac}\p{Script=Thaana}\p{Script=Nko}]/u;

// What has a direction of its own: a letter (Arabic's right to left, the others left to right)
// or a digit (left to right). A space or a mark of punctuation has none.
const STRONG = /[\p{L}\p{N}]/u;

// Whether the character at `offset` of `text` reads right to left, as the browser lays it out
// (Unicode's bidi rules, simplified): a letter by its script; a space or a mark by the letters
// round it when they agree (the space between two English words in an Arabic line reads left to
// right), else by its line, `lineRtl` (a space at an Arabic line's end stands at its left, past
// the last letter, so the caret after it goes further left, as the space is typed).
//
// | text            | offset        | line | reads         |
// | --------------- | ------------- | ---- | ------------- |
// | "عليكم "        | 5, the space  | rtl  | right to left |
// | "Hello "        | 5, the space  | ltr  | left to right |
// | "قال Hello you" | 9, the space  | rtl  | left to right |
// | "قال Hello"     | 3, the space  | rtl  | right to left |
// | "عليكم"         | 4, م          | ltr  | right to left |
export function readsRtl(text: string, offset: number, lineRtl: boolean): boolean {
	const own = text.charAt(offset);
	if (STRONG.test(own)) return RIGHT_TO_LEFT.test(own);
	const before = strongNear(text, offset, -1);
	const after = strongNear(text, offset, 1);
	if (before !== null && before === after) return before;
	return lineRtl;
}

// Whether the nearest character with a direction from `offset` on, going `step` (−1 back, 1 on),
// reads right to left; null for none before the text's end.
function strongNear(text: string, offset: number, step: -1 | 1): boolean | null {
	for (let at = offset + step; at >= 0 && at < text.length; at += step) {
		const character = text.charAt(at);
		if (STRONG.test(character)) return RIGHT_TO_LEFT.test(character);
	}
	return null;
}

// The letter of the text node `node` at `offset`, measured; null for one that isn't there (an
// offset past either end, an element rather than text) or has no box.
function letterBox(view: EditorView, node: Node, offset: number): Letter | null {
	if (!(node instanceof Text) || offset < 0 || offset >= node.length) return null;
	const range = view.dom.ownerDocument.createRange();
	range.setStart(node, offset);
	range.setEnd(node, offset + 1);
	const box = range.getClientRects().item(0);
	if (box === null || box.height === 0) return null;
	// The line's direction as the browser resolved it (each block is `dir="auto"`), for a space.
	const line = node.parentElement;
	const lineRtl = line !== null && getComputedStyle(line).direction === "rtl";
	return {
		box: { left: box.left, top: box.top, height: box.height },
		right: box.right,
		rtl: readsRtl(node.data, offset, lineRtl),
	};
}

// The box of the range from `start` to `end` in `node`; null for one the browser gives none.
function boxOf(view: EditorView, node: Node, start: number, end: number): Box | null {
	const range = view.dom.ownerDocument.createRange();
	range.setStart(node, start);
	range.setEnd(node, end);
	const box = range.getClientRects().item(0);
	if (box === null || box.height === 0) return null;
	return { left: box.left, top: box.top, height: box.height };
}

// The height of the line the caret is on, by its block's style; null for a `normal` one, which
// doesn't say in pixels.
function lineHeightAt(view: EditorView): number | null {
	const { node } = view.domAtPos(view.state.selection.head);
	const block = node instanceof Element ? node : node.parentElement;
	if (block === null) return null;
	const height = Number.parseFloat(getComputedStyle(block).lineHeight);
	if (Number.isNaN(height)) return null;
	return height;
}
