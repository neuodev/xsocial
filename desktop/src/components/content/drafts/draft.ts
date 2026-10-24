import type {
	Idea,
	NewPublication,
	Publication,
	PublicationChange,
	Ref,
	Room,
	ToCheck,
} from "@/api";

// A draft's rules, apart from its screens (drafts.tsx, composer.tsx), so they are tested on their
// own: what a draft starts from, what it saves, and how its room for text reads.

// What a new draft starts from: its text, the idea and refs it comes from, its tags, and the
// library's files to put in it. Empty for "New draft"; an idea's text, tags and files for
// "Draft a post" on an idea; one ref, for drafting from it.
export type Seed = {
	content: string;
	ideaId: string | null;
	refIds: string[];
	tagIds: string[];
	assetIds: string[];
};

export const EMPTY_SEED: Seed = { content: "", ideaId: null, refIds: [], tagIds: [], assetIds: [] };

// What the composer holds as it is written: the text, the channels picked (by `platformId`), and
// the first comment ("" for none).
export type Written = { content: string; channels: string[]; firstComment: string };

// An idea's embed of a library file, `![team.png](asset:0192f3a1-…)`, its id captured.
const EMBED = /!\[[^\]]*\]\(asset:([^)\s]+)\)/g;

// A draft of an idea: its markdown as a post's plain text (`postOf`), its refs and tags, and the
// library's files it embeds, in order, each once.
//
// | idea's body                                       | content            | assetIds |
// | ------------------------------------------------- | ------------------ | -------- |
// | "# Why we hire\n\n![t.png](asset:a1)\n- **slow**" | "Why we hire\n\n• slow" | a1  |
export function seedOfIdea(idea: Idea): Seed {
	const assetIds = [...idea.body.matchAll(EMBED)].flatMap((found) => found.slice(1, 2));
	return {
		content: postOf(idea.body),
		ideaId: idea.id,
		refIds: idea.refIds,
		tagIds: idea.tags.map((tag) => tag.id),
		assetIds: [...new Set(assetIds)],
	};
}

// A draft drawn from a ref: nothing written yet (a ref is learned from, never copied), the ref
// remembered, and its tags.
export function seedOfRef(saved: Ref): Seed {
	return { ...EMPTY_SEED, refIds: [saved.id], tagIds: saved.tags.map((tag) => tag.id) };
}

// Markdown as a post reads it, in plain text, line by line: a heading's # and a quote's > taken
// off, a list's - or * as a bullet (•), a to-do's box dropped, bold, italic, code and strike
// marks taken off, a link as its words and its address, a file's embed line gone; then no more
// than one blank line in a row, and none at either end.
//
// | markdown                         | post                          |
// | -------------------------------- | ----------------------------- |
// | "## Why we hire"                 | "Why we hire"                 |
// | "- one **bad** hire"             | "• one bad hire"              |
// | "- [x] ship it"                  | "• ship it"                   |
// | "1. `ship` it"                   | "1. ship it"                  |
// | "> see [the post](https://a.co)" | "see the post (https://a.co)" |
// | "[https://a.co](https://a.co)"   | "https://a.co"                |
// | "![team.png](asset:a1)"          | (gone)                        |
// | "a\n\n\n\nb"                     | "a\n\nb"                      |
export function postOf(markdown: string): string {
	return markdown
		.split("\n")
		.filter((line) => !/^\s*!\[[^\]]*\]\([^)]*\)\s*$/.test(line))
		.map(plainLine)
		.join("\n")
		.replace(/\n{3,}/g, "\n\n")
		.trim();
}

// One line of markdown as a post's plain text (`postOf`): an italic's single * or _ goes only
// around words, so an address's underscores stay ("my_page_1").
function plainLine(line: string): string {
	return line
		.replace(/&nbsp;| /g, " ")
		.trimEnd()
		.replace(/^#{1,6}\s+/, "")
		.replace(/^>\s?/, "")
		.replace(/^(\s*)[-*+]\s+(\[[ xX]\]\s+)?/, "$1• ")
		.replace(/\[([^\]]*)\]\(([^)]*)\)/g, (_, words: string, url: string) => linked(words, url))
		.replace(/\*\*|__|~~|`/g, "")
		.replace(/(^|[\s(])[*_]([^*_]+)[*_](?=[\s).,!?;:]|$)/g, "$1$2");
}

// A link as a post says it: its words then its address; the address alone when they are the
// same, or there are no words.
//
// | words          | url           | linked                    |
// | -------------- | ------------- | ------------------------- |
// | "the post"     | https://a.co  | "the post (https://a.co)" |
// | "https://a.co" | https://a.co  | "https://a.co"            |
function linked(words: string, url: string): string {
	if (words === "" || words === url) return url;
	return `${words} (${url})`;
}

// What the composer starts with: a saved draft's text, channels and first comment; or a new
// one's seed, its channels yet to pick.
export function writtenOf(saved: Publication | null, seed: Seed): Written {
	if (saved === null) return { content: seed.content, channels: [], firstComment: "" };
	return {
		content: saved.content,
		channels: saved.channels,
		firstComment: commentOf(saved.firstComment),
	};
}

// A first comment as the composer holds it: "" for none.
function commentOf(comment: string | null): string {
	if (comment === null) return "";
	return comment;
}

// The draft to make once there is something to make: some text and a channel; null before.
//
// | content | channels   | new draft                       |
// | ------- | ---------- | ------------------------------- |
// | "Hi"    | linkedin-A | { content: "Hi", channels: … }  |
// | "  "    | linkedin-A | null (nothing written)          |
// | "Hi"    | none       | null (nowhere to post)          |
export function newOf(written: Written, seed: Seed, assetIds: string[]): NewPublication | null {
	if (written.content.trim() === "" || written.channels.length === 0) return null;
	return {
		content: written.content,
		channels: written.channels,
		firstComment: commentOrNone(written.firstComment),
		ideaId: seed.ideaId,
		refIds: seed.refIds,
		tagIds: seed.tagIds,
		assetIds,
	};
}

// A first comment to send: what was written, trimmed; null for nothing.
function commentOrNone(comment: string): string | null {
	const written = comment.trim();
	if (written === "") return null;
	return written;
}

// What changed of a saved draft, to save: each part written that differs from what is saved;
// null when nothing did. A draft keeps some text and a channel, so blank text or no channel
// leaves what was saved; a first comment emptied is taken off ("").
//
// | saved                       | written                        | change                      |
// | --------------------------- | ------------------------------ | --------------------------- |
// | "Hi", [A], no comment       | "Hi!", [A], ""                 | { content: "Hi!" }          |
// | "Hi", [A], no comment       | "Hi", [A, B], ""               | { channels: [A, B] }        |
// | "Hi", [A], "Link below"     | "Hi", [A], ""                  | { firstComment: "" }        |
// | "Hi", [A], no comment       | "", [], ""                     | null                        |
export function changeOf(saved: Publication, written: Written): PublicationChange | null {
	const change: PublicationChange = {};
	if (written.content.trim() !== "" && written.content !== saved.content) {
		change.content = written.content;
	}
	if (written.channels.length > 0 && !same(written.channels, saved.channels)) {
		change.channels = written.channels;
	}
	const comment = written.firstComment.trim();
	if (comment !== commentOf(saved.firstComment)) change.firstComment = comment;
	if (Object.keys(change).length === 0) return null;
	return change;
}

// Whether two lists hold the same ids, whatever their order.
function same(a: string[], b: string[]): boolean {
	return a.length === b.length && a.every((id) => b.includes(id));
}

// What to check as it is written: a saved draft with its text and channels as written now (its
// files as saved); a new one, all its parts, its files those waiting to go in.
export function askedOf({
	saved,
	written,
	waiting,
}: {
	saved: Publication | null;
	written: Written;
	waiting: string[];
}): ToCheck {
	if (saved === null) {
		return { publicationId: null, ...partsOf(written), assetIds: waiting };
	}
	return { publicationId: saved.id, ...partsOf(written), assetIds: null };
}

function partsOf(written: Written): { content: string; channels: string[] } {
	return { content: written.content, channels: written.channels };
}

// The channels picked, with `id` taken off when it was picked, put on at the end when not.
//
// | channels | id | toggled |
// | -------- | -- | ------- |
// | A B      | B  | A       |
// | A        | B  | A B     |
export function toggled(channels: string[], id: string): string[] {
	if (channels.includes(id)) return channels.filter((each) => each !== id);
	return [...channels, id];
}

// How near a platform's limit a draft's text is: well within it, near it, or past it.
export type Standing = "room" | "near" | "past";

// How a platform's room for text reads, and how near its limit it is: what is left, or how far
// past it; near once under a tenth of what it takes is left.
//
// | takes | left | says       | standing |
// | ----- | ---- | ---------- | -------- |
// | 3,000 | 2,688 | "2,688"   | room     |
// | 280   | 20   | "20"       | near     |
// | 280   | 0    | "0"        | near     |
// | 280   | −32  | "32 over"  | past     |
export function roomOf(room: Room): { says: string; standing: Standing } {
	if (room.left < 0) return { says: `${(-room.left).toLocaleString()} over`, standing: "past" };
	const says = room.left.toLocaleString();
	if (room.left < room.takes / 10) return { says, standing: "near" };
	return { says, standing: "room" };
}

// A draft's first line, as its row names it, and the rest on one line after it, in grey.
//
// | content                          | title          | rest            |
// | -------------------------------- | -------------- | --------------- |
// | "Hiring is a team sport.\n\nAnd…" | "Hiring is a team sport." | "And…" |
// | "   "                            | ""             | ""              |
export function linesOf(content: string): { title: string; rest: string } {
	const lines = content
		.split("\n")
		.map((line) => line.trim())
		.filter((line) => line !== "");
	const title = lines.at(0);
	if (title === undefined) return { title: "", rest: "" };
	return { title, rest: lines.slice(1).join(" ") };
}
