// Mentions in the composer: "@" and a name, at the start of the text or after a space, opens a
// menu of what the app offers (the extension's panel offers "@page", the page open beside it).
// Picking one takes what was typed out of the text and attaches the mention to the message, as a
// chip above it; these are the rules for finding what is typed and taking it out.

// The mention being typed just before the caret: where its "@" is and what follows it so far,
// for the menu to offer names starting with it; null when the caret is not right after one.
//   "Read @pa|"     → { start: 5, query: "pa" }
//   "Read @|"       → { start: 5, query: "" }
//   "Read @page |"  → null (a space ended it)
//   "jane@pa|"      → null (inside a word)
export type Typed = { start: number; query: string };

export function typing(text: string, caret: number): Typed | null {
	const match = /(?:^|\s)@([a-z]*)$/.exec(text.slice(0, caret));
	if (match === null) return null;
	const query = match.at(1);
	if (query === undefined) return null;
	return { start: caret - query.length - 1, query };
}

// The text with the mention being typed taken out, and where the caret goes: where it began. A
// space after the caret goes too, when one is already before it, so no double space is left.
//   "Read @pa| now" → { text: "Read now", caret: 5 }
//   "@pa|"          → { text: "", caret: 0 }
//   "Read @pa|"     → { text: "Read ", caret: 5 }
export function cut({ text, at, caret }: { text: string; at: Typed; caret: number }): {
	text: string;
	caret: number;
} {
	const before = text.slice(0, at.start);
	const after = text.slice(caret);
	const rest = before.endsWith(" ") ? after.replace(/^ /, "") : after;
	return { text: before + rest, caret: at.start };
}
