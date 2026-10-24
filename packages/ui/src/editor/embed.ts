// How an editor's markdown embeds an image, a video or a file: as a markdown image on a line of
// its own, `![name](src)`, its address an asset of the org's library (`asset:<id>`, as
// packages/core's `assets::embedded` reads it) or a picture on the web (`https://…`). What it
// is (an image, a video, a file) is the asset's, so the markdown stays the same whatever it is,
// and any tool reading it (Claude) sees one shape.
//
//   Why we hire slowly
//
//   ![team.png](asset:0192f3a1-…)      ← an asset, shown as an image, a video or a file card
//   ![](https://acme.com/office.jpg)   ← a picture on the web, shown as it is

import type { CursorPage } from "@/pages";

// What an asset is, by its type.
export type Kind = "image" | "video" | "file";

// An asset as an editor shows it: what the app's library answers for one.
export type Embed = {
	id: string;
	kind: Kind;
	name: string;
	mime: string;
	bytes: number;
	// What it says for those who can't see it; null until written.
	alt: string | null;
	// Where the window reads its bytes: the app's own address for it.
	url: string;
};

// The org's library, as an editor reaches it through its app.
export type Library = {
	// The asset `id`; null when the library has none (removed).
	find(id: string): Promise<Embed | null>;
	// Adds a file pasted or dropped in; null when it couldn't be (the app says why).
	add(file: File): Promise<Embed | null>;
	// Opens the system's file picker, for images and videos (`media`) or any file; those added,
	// none when cancelled.
	pick(media: boolean): Promise<Embed[]>;
	// A page of the library, the latest added first: of `kind` (any when null), holding every
	// word of `search`, from the asset `from` on (the previous page's `next`).
	browse(request: {
		kind: Kind | null;
		search: string;
		from: string | null;
	}): Promise<CursorPage<Embed>>;
	// Calls `changed` whenever the library may have changed, until the function returned stops it.
	onChange(changed: () => void): () => void;
	// Shows a failure to load it (a toast).
	report(message: string): void;
};

// What an asset says for those who can't see it: its alt text once written, else its name.
export function altOf(embed: Embed): string {
	if (embed.alt === null) return embed.name;
	return embed.alt;
}

// An embed's line read: its name (the text in brackets, maybe empty) and its address.
export type Embedded = { name: string; src: string };

// A line `![name](src)` alone, with the blank lines after it: what ends the block.
const LINE = /^!\[([^\]\n]*)\]\(([^()\s]+)\)[ \t]*(?:\n+|$)/;

// The embed the markdown `text` starts with, and the text it takes up; null when it starts with
// anything else, an image within a sentence too (kept as markdown's own image).
//
// | text                                  | embed                                  |
// | ------------------------------------- | -------------------------------------- |
// | "![team.png](asset:01)\n\nNext"       | team.png, asset:01; raw "![…](…)\n\n"  |
// | "![](https://acme.com/a.jpg)"         | "", https://acme.com/a.jpg             |
// | "See ![a](asset:01) here"             | null                                   |
// | "![a](asset:01) and more"             | null                                   |
export function embedAt(text: string): { raw: string; embedded: Embedded } | null {
	const match = LINE.exec(text);
	if (match === null) return null;
	const [raw, name, src] = match;
	if (name === undefined || src === undefined) return null;
	return { raw, embedded: { name, src } };
}

// Where in `text` an embed's line could start, for the markdown reader to stop a paragraph there:
// its start, or just after a line break; -1 when there is none.
//
// | text                     | at |
// | ------------------------ | -- |
// | "![a](asset:01)"         | 0  |
// | "Hi\n![a](asset:01)"     | 3  |
// | "Hi"                     | -1 |
export function embedStart(text: string): number {
	if (text.startsWith("![")) return 0;
	const at = text.indexOf("\n![");
	if (at < 0) return -1;
	return at + 1;
}

// An embed's line, as it is kept: brackets dropped from its name, which would end it early.
//
// | name, src                 | markdown                     |
// | ------------------------- | ---------------------------- |
// | team.png, asset:01        | ![team.png](asset:01)        |
// | "plan [v2].pdf", asset:02 | ![plan v2.pdf](asset:02)     |
export function embedding({ name, src }: Embedded): string {
	return `![${name.replace(/[[\]]/g, "")}](${src})`;
}

// The id of the asset an address names; null for any other address.
//
// | src                         | id    |
// | --------------------------- | ----- |
// | asset:0192f3a1              | 0192f3a1 |
// | https://acme.com/team.png   | null  |
// | asset:                      | null  |
export function assetId(src: string): string | null {
	if (!src.startsWith("asset:")) return null;
	const id = src.slice("asset:".length);
	if (id === "") return null;
	return id;
}

// Whether an address is a picture on the web, shown as it is.
export function onTheWeb(src: string): boolean {
	return /^https?:\/\//i.test(src);
}

// How big a file is, for its card: in KB under a megabyte, else in MB, one decimal under ten.
//
// | bytes      | size    |
// | ---------- | ------- |
// | 512        | 1 KB    |
// | 48213      | 47 KB   |
// | 2516582    | 2.4 MB  |
// | 52428800   | 50 MB   |
export function sizeOf(bytes: number): string {
	const megabytes = bytes / (1024 * 1024);
	if (megabytes < 1) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
	if (megabytes < 10) return `${megabytes.toFixed(1)} MB`;
	return `${Math.round(megabytes)} MB`;
}
