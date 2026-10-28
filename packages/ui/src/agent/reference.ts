import type { JSONContent } from "@tiptap/react";
import { REFERABLE_KINDS } from "@xsocial/common";

import { quoteOfAttrs, quoteText } from "@/agent/quote";
import type { AttachmentRef } from "@/agent/source";

// What a message references inline, in its text, Linear-style: an idea, a post, the page open
// beside the extension's panel. It shows as a chip where it was put, in the box and in the sent
// message (chip.tsx), and is kept in the text as a marker the agent reads too, its title, its
// kind and its id, the markdown link's shape after an "@":
//
//   "@[Why we hire slowly](idea:530e9c90) how is this one?"
//      → [💡 Why we hire slowly] how is this one?
//
// The app reads each idea and post referenced as it stands when the message is sent and keeps
// that snapshot with the message (`attachments`, core's `messages::Attachment`), which the agent
// is given in full; the marker's title is only what the chip says.
export type Reference = {
	// What it is: "idea", "publication", "page"; another kind still shows, with a plain icon.
	kind: string;
	// Its id, for the app to read it: an idea's or a post's; a page's mention name ("page").
	id: string;
	// What its chip says: an idea's or a post's first line, the page's title.
	title: string;
};

// A message's text in its order: what was written, and the references in it.
export type Part = { type: "text"; text: string } | { type: "reference"; reference: Reference };

// A marker: "@[", the title with "\" and "]" escaped by a "\", "](", a kind in lower kebab-case,
// ":", an id up to ")" with no spaces, ")".
const MARKER = /@\[((?:\\.|[^\\\]])*)\]\(([a-z][a-z-]*):([^)\s]+)\)/g;

// The marker a reference is kept as in the text, its title on one line.
//
//   { idea, i1, "Why we hire slowly" }  → "@[Why we hire slowly](idea:i1)"
//   { idea, i1, "Hire [slowly]" }       → "@[Hire [slowly\\]](idea:i1)"
//   { idea, i1, "Two\nlines" }          → "@[Two lines](idea:i1)"
export function markerOf(reference: Reference): string {
	const title = reference.title.replace(/\s+/g, " ").replace(/[\\\]]/g, (mark) => `\\${mark}`);
	return `@[${title}](${reference.kind}:${reference.id})`;
}

// A text read back as what was written and the references in it, in order; text with no marker
// is one part, and an empty text none.
//
//   "@[Why we hire slowly](idea:i1) how?"  → reference i1, text " how?"
//   "Compare @[A](publication:g1) and @[B](publication:g2)"
//       → text "Compare ", reference g1, text " and ", reference g2
//   "mail me@[x] (no kind)"                 → text "mail me@[x] (no kind)"
//   ""                                      → nothing
export function partsOf(text: string): Part[] {
	const parts: Part[] = [];
	let from = 0;
	for (const found of text.matchAll(MARKER)) {
		const [whole, title, kind, id] = found;
		if (title === undefined || kind === undefined || id === undefined) continue;
		if (found.index > from) parts.push({ type: "text", text: text.slice(from, found.index) });
		parts.push({
			type: "reference",
			reference: { kind, id, title: title.replace(/\\(.)/g, "$1") },
		});
		from = found.index + whole.length;
	}
	if (from < text.length) parts.push({ type: "text", text: text.slice(from) });
	return parts;
}

// The references in a text, in the order they first appear, each once.
//
//   "@[A](idea:i1) vs @[B](idea:i2), and @[A](idea:i1) again" → i1, i2
export function referencesOf(text: string): Reference[] {
	const all = partsOf(text).flatMap((part) => (part.type === "reference" ? [part.reference] : []));
	return all.filter(
		(reference, at) =>
			all.findIndex((other) => other.kind === reference.kind && other.id === reference.id) === at,
	);
}

// What a text references for the app to read and keep with the message, as it stands then: the
// ideas, posts, leads, library files, channels, members, settings and parts of the strategy (not
// the page, which is a mention, nor a file, sent with the message itself).
//
//   "@[A](idea:i1) on @[Jane Doe](page:page)"      → { idea, i1 }
//   "@[Voice › Tone](strategy:voice.tone)"         → { strategy, voice.tone }
export function attachmentsOf(text: string): AttachmentRef[] {
	return referencesOf(text).flatMap(({ kind, id }) => {
		const known = REFERABLE_KINDS.find((referable) => referable === kind);
		if (known === undefined) return [];
		return [{ kind: known, id }];
	});
}

// The mentions a text references, by name, for the source to send what they refer to: "page",
// the page beside the extension's panel.
//
//   "Read @[Jane Doe | LinkedIn](page:page)" → ["page"]
export function mentionsOf(text: string): string[] {
	return referencesOf(text).flatMap(({ kind, id }) => (kind === "page" ? [id] : []));
}

// What an idea's or a post's chip says, from its plain text (an idea's through `plainOf`): its
// first line with words, at most 60 characters, cut at a word with "…"; `untitled` for one with
// no words (an idea of only an image).
//
//   "\n\nHiring is a team sport."   → "Hiring is a team sport."
//   80 characters of words          → the words in the first 60, then "…"
//   "", "Untitled idea"             → "Untitled idea"
export function titleOf(text: string, untitled: string): string {
	const line = text
		.split("\n")
		.map((each) => each.trim())
		.find((each) => each !== "");
	if (line === undefined) return untitled;
	if (line.length <= TITLE_CHARS) return line;
	return `${atWord(line.slice(0, TITLE_CHARS)).trimEnd()}…`;
}

const TITLE_CHARS = 60;

// A cut line up to its last space, so no word is left half; as it is when it has none.
//   "Hiring is a team spo" → "Hiring is a team"; "Supercalifragilistic" → itself
function atWord(cut: string): string {
	const space = cut.lastIndexOf(" ");
	if (space <= 0) return cut;
	return cut.slice(0, space);
}

// Markdown read as plain lines: the library's files it embeds left out, each line's heading, list
// or quote mark and bold stars too.
//
//   "# Why we hire\n![team.png](asset:a1)\n- **slowly**" → "Why we hire\n\nslowly"
export function plainOf(markdown: string): string {
	return markdown
		.replace(/!?\[[^\]]*\]\(asset:[^)\s]*\)/g, "")
		.split("\n")
		.map((line) => line.replace(/^\s*(#{1,6}|[-*+]|>|\d+\.)\s+/, "").replaceAll("**", ""))
		.join("\n");
}

// The message box's document (box.tsx) for a text: one paragraph, its lines split by line
// breaks, each reference as its node.
//
//   "@[A](idea:i1) see\nthis" → paragraph [reference i1, text " see", hardBreak, text "this"]
//   ""                        → an empty paragraph
export function docOf(text: string): JSONContent {
	const content = text.split("\n").flatMap((line, at) => {
		const nodes = partsOf(line).map(nodeOf);
		if (at === 0) return nodes;
		return [{ type: "hardBreak" }, ...nodes];
	});
	if (content.length === 0) return { type: "doc", content: [{ type: "paragraph" }] };
	return { type: "doc", content: [{ type: "paragraph", content }] };
}

function nodeOf(part: Part): JSONContent {
	if (part.type === "text") return { type: "text", text: part.text };
	return { type: "reference", attrs: { ...part.reference } };
}

// The text of the message box's document, each reference as its marker: its paragraphs (a
// pasted text's lines) and line breaks as new lines.
//
//   paragraph [reference i1 "A", text " see", hardBreak, text "this"] → "@[A](idea:i1) see\nthis"
//   two paragraphs "Hi", "there"                                     → "Hi\nthere"
//
// A quote is on lines of its own, no line break left before the text's first:
// [quote "Hi" of #42, text "why?"] → "> Hi\n> — quoted from …\nwhy?".
export function textOf(doc: JSONContent): string {
	return childrenOf(doc)
		.map((paragraph) => childrenOf(paragraph).map(inlineText).join(""))
		.join("\n")
		.replace(/^\n+/, "");
}

// A node's children; none for a leaf, or an empty paragraph.
function childrenOf(node: JSONContent): JSONContent[] {
	if (node.content === undefined) return [];
	return node.content;
}

// One node of a paragraph as text; a node the box doesn't make (none should come) as nothing. A
// quote is markdown's quote on lines of its own (quote.ts), the text before and after it on
// theirs.
function inlineText(node: JSONContent): string {
	if (node.type === "text" && typeof node.text === "string") return node.text;
	if (node.type === "hardBreak") return "\n";
	if (node.type === "quote") {
		const quote = quoteOfAttrs(node.attrs);
		if (quote === null) return "";
		return `\n${quoteText(quote)}\n`;
	}
	if (node.type !== "reference") return "";
	const reference = referenceOf(node.attrs);
	if (reference === null) return "";
	return markerOf(reference);
}

// A reference node's attributes as a reference; null for one missing any.
export function referenceOf(attrs: Record<string, unknown> | undefined): Reference | null {
	const kind = attrs?.kind;
	const id = attrs?.id;
	const title = attrs?.title;
	if (typeof kind !== "string" || typeof id !== "string" || typeof title !== "string") return null;
	return { kind, id, title };
}
