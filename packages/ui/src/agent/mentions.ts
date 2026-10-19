// Mentions in a message to the agent: "@" and a name, at the start of the text or after a space,
// pointing it to something the app offers (the extension's panel offers "@page", the page open
// beside it). These are the rules for reading them from the text and writing them into it; the
// composer shows them, and the app's source acts on them when the message is sent.

// "@" and a name of lower-case letters, at the start or after a space, and not run into more of
// a word: "@page" and "see @page." yes; "jane@page.com", "(@page)" and "@page-two" no; "@pages"
// names "pages".
const MENTION = /(?<=^|\s)@([a-z]+)(?![\w-])/g;

// The names a text mentions, each once, in the order first written:
//   "Who is @page about? Add @page's author"  → ["page"]
//   "@page and @lead"                         → ["page", "lead"]
//   "write to jane@page.com"                  → []
export function mentioned(text: string): string[] {
	const names = Array.from(text.matchAll(MENTION), (match) => match.at(1)).filter(
		(name) => name !== undefined,
	);
	return [...new Set(names)];
}

// Whether a text mentions this name: `mentions("Summarise @page", "page")` → true.
export function mentions(text: string, name: string): boolean {
	return mentioned(text).includes(name);
}

// The mention being typed just before the caret: where its "@" is and what follows it so far,
// for the composer to suggest names starting with it; null when the caret is not right after one.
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

// How a mention is written into the text: "@" and its name, then what it refers to now, so the
// message says which one it meant; just the name while that is not known.
//   { name: "page", detail: "Jane Doe | LinkedIn" } → "@page: Jane Doe | LinkedIn"
//   { name: "page", detail: null }                  → "@page"
export function written(mention: { name: string; detail: string | null }): string {
	if (mention.detail === null) return `@${mention.name}`;
	return `@${mention.name}: ${mention.detail}`;
}

// The text with the mention being typed replaced by `mention` (as `written`), then one space
// (taking the place of a space already after the caret), and where the caret goes: after that
// space.
//   "Read @pa| now", "@page"         → { text: "Read @page now", caret: 11 }
//   "@|", "@page: Jane Doe | LinkedIn" → { text: "@page: Jane Doe | LinkedIn ", caret: 27 }
export function complete({
	text,
	at,
	caret,
	mention,
}: {
	text: string;
	at: Typed;
	caret: number;
	mention: string;
}): { text: string; caret: number } {
	const inserted = `${mention} `;
	const rest = text.slice(caret).replace(/^ /, "");
	return {
		text: text.slice(0, at.start) + inserted + rest,
		caret: at.start + inserted.length,
	};
}

// The text cut into plain runs and mentions of `names`, to show the mentions apart:
//   "Who is @page about?", ["page"] → [{ text: "Who is " }, { mention: "page" }, { text: " about?" }]
//   "Ask @lead", ["page"]           → [{ text: "Ask @lead" }] (not a name offered)
export type Run = { text: string } | { mention: string };

export function runs(text: string, names: string[]): Run[] {
	const parts: Run[] = [];
	let from = 0;
	for (const match of text.matchAll(MENTION)) {
		const name = match.at(1);
		if (name === undefined || !names.includes(name)) continue;
		if (match.index > from) parts.push({ text: text.slice(from, match.index) });
		parts.push({ mention: name });
		// Past the "@" and the name.
		from = match.index + 1 + name.length;
	}
	if (from < text.length) parts.push({ text: text.slice(from) });
	return parts;
}
