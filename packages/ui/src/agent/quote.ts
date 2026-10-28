import { markerOf } from "@/agent/reference";

// Text quoted to the agent: what the user selected anywhere in the app (a line of an issue, of
// the agent's own answer…), and where it was, so the agent has both (quoting.tsx selects it, the
// message box holds it as a chip, box.tsx). In the message it is markdown's quote, its source on
// its last line, a reference the agent can read with its tool (an issue by `get_issue`), or the
// screen's name when the text isn't of one item:
//
//   > Clef takes at most 64 questions and 64K tokens per request.
//   > — quoted from @[#42 Collect assessments](issue:4f2a)
//
// Where it was is read from the page: the nearest element round the selection marked with
// `data-quote-title` (and `data-quote-kind`, `data-quote-id` for an item), set by each screen on
// what it shows (`quoteSource`).

// Where a quote was: what to call it, and the item it is of, when it is of one.
export type QuoteSource = { title: string; kind: string | null; id: string | null };

// A quote: the text selected, and where.
export type Quote = { text: string; source: QuoteSource };

// The attributes that mark where a quote is from, for a screen to spread on what it shows:
//
//   <article {...quoteSource({ title: "#42 Collect assessments", kind: "issue", id })}>
export function quoteSource(source: QuoteSource): Record<string, string> {
	const marked: Record<string, string> = { "data-quote-title": source.title };
	if (source.kind !== null && source.id !== null) {
		marked["data-quote-kind"] = source.kind;
		marked["data-quote-id"] = source.id;
	}
	return marked;
}

// Where a quote from `node` is from: the nearest element round it marked so; null for one marked
// nowhere (the selection outside the app's screens).
export function sourceOf(node: Node | null): QuoteSource | null {
	const element = node instanceof Element ? node : (node?.parentElement ?? null);
	const marked = element?.closest<HTMLElement>("[data-quote-title]");
	if (marked === undefined || marked === null) return null;
	const title = marked.dataset.quoteTitle;
	if (title === undefined) return null;
	const kind = marked.dataset.quoteKind;
	const id = marked.dataset.quoteId;
	if (kind === undefined || id === undefined) return { title, kind: null, id: null };
	return { title, kind, id };
}

// A quote as the message says it: each of its lines after "> ", trimmed of the blank lines
// around it, then where it is from, a reference when it is of an item.
//
// | text                | source                              | said                                     |
// | ------------------- | ----------------------------------- | ---------------------------------------- |
// | "Clef takes 64."    | #42 Collect, issue i1               | "> Clef takes 64.\n> — quoted from @[#42 Collect](issue:i1)" |
// | "a\n\nb"            | the Runs screen                     | "> a\n>\n> b\n> — quoted from the Runs screen" |
export function quoteText(quote: Quote): string {
	const lines = quote.text
		.replace(/^\s*\n|\n\s*$/g, "")
		.split("\n")
		.map((line) => (line.trim() === "" ? ">" : `> ${line}`));
	return [...lines, `> — quoted from ${whereOf(quote.source)}`].join("\n");
}

// A quote node's attributes (box.tsx) as a quote; null for one missing its text or its title.
export function quoteOfAttrs(attrs: Record<string, unknown> | undefined): Quote | null {
	const text = attrs?.text;
	const title = attrs?.title;
	if (typeof text !== "string" || typeof title !== "string") return null;
	const kind = typeof attrs?.kind === "string" ? attrs.kind : null;
	const id = typeof attrs?.id === "string" ? attrs.id : null;
	return { text, source: { title, kind, id } };
}

// Where a quote is from, as the message says it: the item's reference, or the place's name.
function whereOf(source: QuoteSource): string {
	if (source.kind === null || source.id === null) return source.title;
	return markerOf({ kind: source.kind, id: source.id, title: source.title });
}

// A message's text as it shows once sent: what was written, and each quote in it (its lines,
// "> " and ">" taken off), in order.
//
// | text                                              | blocks                                  |
// | ------------------------------------------------- | --------------------------------------- |
// | "> Hi\n> — quoted from X\nWhy?"                   | quote "Hi\n— quoted from X", text "Why?" |
// | "Look:\n> a\n>\n> b"                              | text "Look:", quote "a\n\nb"            |
// | "No quote"                                        | text "No quote"                         |
export type Block = { kind: "text" | "quote"; text: string };
export function blocksOf(text: string): Block[] {
	const blocks: Block[] = [];
	for (const line of text.split("\n")) {
		const kind = line.startsWith(">") ? "quote" : "text";
		const own = kind === "quote" ? line.replace(/^> ?/, "") : line;
		const last = blocks.at(-1);
		if (last !== undefined && last.kind === kind) {
			last.text = `${last.text}\n${own}`;
		} else {
			blocks.push({ kind, text: own });
		}
	}
	return blocks;
}

// The quotes on their way to the message box, as the box may not be shown yet (the agent's panel
// opening for it): kept until a box takes them (`takeQuotes`), each once.
const waiting: Quote[] = [];
const takers = new Set<(quote: Quote) => void>();

// Sends `quote` to the message box: to the one shown, or the next to be.
export function sendQuote(quote: Quote) {
	if (takers.size === 0) {
		waiting.push(quote);
		return;
	}
	for (const take of takers) take(quote);
}

// The message box's side: `take` is given each quote sent, those waiting first; what it returns
// stops it.
export function takeQuotes(take: (quote: Quote) => void): () => void {
	for (const quote of waiting.splice(0)) take(quote);
	takers.add(take);
	return () => takers.delete(take);
}
