import { TextQuote } from "lucide-react";
import { useEffect, useState } from "react";

import { type Quote, quoteWith, sourceOf } from "@/agent/quote";
import { isMac, isShortcut, keysOf } from "@/agent/shortcut";
import { IconButton } from "@/button";
import { useLatest } from "@/latest";

// Quoting a selection to the agent, from anywhere in the window that holds this: select some
// text (a line of an issue, of the agent's answer, of a lead's post) and a small bar over it
// offers "Quote to the agent", or ⌘L (Ctrl+L off a Mac) quotes it at once, Cursor's key. What is
// quoted is the text and where it was (quote.ts, `sourceOf`), given to `onQuote`, which puts it
// in the agent's message box.
//
//          ┌────┐
//          │ ❝  │                 ← the bar, over the selection's middle
//   Clef takes at most 64 questions…
//
// The bar shows once the selection is made (the pointer let go, or Shift+arrows), not while it
// is being dragged, over text and over a rich field (a draft's text, a title), but not in a
// page's editor, whose own toolbar offers Quote (editor/bubble.tsx, through `quoteWith`), nor
// in a plain textarea or input: there ⌘L quotes. Text outside the app's screens (nothing
// marking where it is) can't be quoted.
export function Quoting({ onQuote }: { onQuote: (quote: Quote) => void }) {
	const quoting = useLatest(onQuote);
	const [shown, setShown] = useState<Shown | null>(null);

	// How the window quotes, for the editors' own toolbars, while this shows.
	useEffect(() => quoteWith((quote) => quoting.current(quote)), [quoting]);

	useEffect(() => {
		const made = () => setShown(shownOf());
		// Gone as the selection goes (a click elsewhere, Escape).
		const changed = () => {
			if (selectedOf() === null) setShown(null);
		};
		const keys = (event: KeyboardEvent) => {
			if (!isShortcut(event, isMac(navigator.userAgent), "l")) return;
			const quote = selectedOf();
			if (quote === null) return;
			event.preventDefault();
			quoting.current(quote);
			setShown(null);
		};
		document.addEventListener("pointerup", made);
		document.addEventListener("keyup", made);
		document.addEventListener("selectionchange", changed);
		window.addEventListener("keydown", keys, true);
		return () => {
			document.removeEventListener("pointerup", made);
			document.removeEventListener("keyup", made);
			document.removeEventListener("selectionchange", changed);
			window.removeEventListener("keydown", keys, true);
		};
	}, [quoting]);

	if (shown === null) return null;
	return (
		<QuoteBar
			shown={shown}
			onQuote={() => {
				quoting.current(shown.quote);
				document.getSelection()?.removeAllRanges();
				setShown(null);
			}}
		/>
	);
}

// A selection the bar is shown for: what it quotes, and where it is on the screen.
type Shown = { quote: Quote; box: DOMRect };

// The bar over the selection, or under it when there is no room above (the window's top): a
// press on it quotes, without taking the selection away first.
function QuoteBar({ shown, onQuote }: { shown: Shown; onQuote: () => void }) {
	const { box } = shown;
	// 44px above the selection's top: the bar's 36px height and 8px apart; under it otherwise.
	const above = box.top > 52;
	const top = above ? box.top - 44 : box.bottom + 8;
	return (
		<div
			role="toolbar"
			aria-label="The selection"
			onMouseDown={(event) => event.preventDefault()}
			className="fixed z-[80] flex -translate-x-1/2 items-center rounded-md border border-hairline bg-canvas-elevated p-1 shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)]"
			style={{ top, left: box.left + box.width / 2 }}
		>
			<IconButton
				label="Quote to the agent"
				hint="It gets the text and where it is from"
				keys={keysOf(isMac(navigator.userAgent), "l")}
				icon={<TextQuote aria-hidden="true" />}
				size="sm"
				onClick={onQuote}
			/>
		</div>
	);
}

// The selection the bar is for: text selected on a screen, outside any field being typed in.
function shownOf(): Shown | null {
	const selection = document.getSelection();
	if (selection === null || selection.rangeCount === 0) return null;
	const range = selection.getRangeAt(0);
	if (hasOwnToolbar(range.commonAncestorContainer)) return null;
	const quote = selectedOf();
	if (quote === null) return null;
	return { quote, box: range.getBoundingClientRect() };
}

// The text selected, and where it is from; null for none, or text outside the app's screens. A
// field's selection counts (⌘L quotes from a draft being written): the text selected in a
// textarea or an input, or in a rich field.
function selectedOf(): Quote | null {
	const field = document.activeElement;
	if (field instanceof HTMLTextAreaElement || field instanceof HTMLInputElement) {
		// A field with no selection to speak of (a number's, a date's) quotes nothing.
		const { selectionStart, selectionEnd } = field;
		if (selectionStart === null || selectionEnd === null) return null;
		return quoteOf(field.value.slice(selectionStart, selectionEnd), field);
	}
	const selection = document.getSelection();
	if (selection === null || selection.isCollapsed || selection.rangeCount === 0) return null;
	return quoteOf(selection.toString(), selection.getRangeAt(0).commonAncestorContainer);
}

// `text` quoted from `node`: null when there is none, or nothing marks where it is.
function quoteOf(text: string, node: Node): Quote | null {
	if (text.trim() === "") return null;
	const source = sourceOf(node);
	if (source === null) return null;
	return { text, source };
}

// Whether `node` is where the bar stays away: a page's editor (`.markdown-editor`), whose own
// toolbar quotes, or a plain textarea or input, whose selection has no box to stand over.
function hasOwnToolbar(node: Node): boolean {
	const element = node instanceof Element ? node : node.parentElement;
	return element?.closest("textarea, input, .markdown-editor") != null;
}
