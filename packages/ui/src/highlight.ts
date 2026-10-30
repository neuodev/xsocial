import type { LanguageInput } from "shiki/core";
import { createHighlighterCore, type HighlighterCore } from "shiki/core";
import { createJavaScriptRegexEngine } from "shiki/engine/javascript";

import type { PatchHunk } from "@/unified";

// Code coloured as Zed's Ayu themes colour it, by Shiki: VS Code's grammars on its JavaScript
// regex engine (no WebAssembly), each language's grammar loaded the first time a file in it
// shows. Each token is coloured in both themes at once, Ayu Light and Ayu Dark, and styles.css
// (`.code-token`) shows the one of the app's theme, so switching themes colours nothing again.
//
// A patch is coloured a hunk at a time, each of its two sides as one run of code (the lines
// before: kept and taken out; after: kept and put in), so a comment or a string spanning
// lines colours as it does in the file, then each line takes its tokens from its side.

// A run of a line's text in one colour: Ayu Light's and Ayu Dark's (hex), or none for the
// text's own.
export type Token = { text: string; light: string | null; dark: string | null };

// The two themes, by Shiki's names: the app's light theme and its dark.
const THEMES: { light: string; dark: string } = { light: "ayu-light", dark: "ayu-dark" };

// The grammar of each language, loaded when first needed.
const GRAMMARS: Record<string, () => Promise<{ default: LanguageInput }>> = {
	typescript: () => import("shiki/langs/typescript.mjs"),
	tsx: () => import("shiki/langs/tsx.mjs"),
	javascript: () => import("shiki/langs/javascript.mjs"),
	jsx: () => import("shiki/langs/jsx.mjs"),
	rust: () => import("shiki/langs/rust.mjs"),
	sql: () => import("shiki/langs/sql.mjs"),
	json: () => import("shiki/langs/json.mjs"),
	yaml: () => import("shiki/langs/yaml.mjs"),
	css: () => import("shiki/langs/css.mjs"),
	markdown: () => import("shiki/langs/markdown.mjs"),
	toml: () => import("shiki/langs/toml.mjs"),
	shellscript: () => import("shiki/langs/shellscript.mjs"),
	html: () => import("shiki/langs/html.mjs"),
};

// The language of each file extension.
const EXTENSIONS: Record<string, string> = {
	ts: "typescript",
	mts: "typescript",
	cts: "typescript",
	tsx: "tsx",
	js: "javascript",
	mjs: "javascript",
	cjs: "javascript",
	jsx: "jsx",
	rs: "rust",
	sql: "sql",
	json: "json",
	jsonc: "json",
	yaml: "yaml",
	yml: "yaml",
	css: "css",
	md: "markdown",
	mdx: "markdown",
	toml: "toml",
	sh: "shellscript",
	bash: "shellscript",
	zsh: "shellscript",
	html: "html",
	svg: "html",
};

// The language a file at `path` is in, by its extension; none for one coloured plainly.
//
//   "api/src/lib.rs" → "rust"; "web/page.tsx" → "tsx"; "Cargo.lock" → none
export function languageOf(path: string): string | null {
	const name = path.split("/").at(-1) ?? path;
	const dot = name.lastIndexOf(".");
	if (dot <= 0) return null;
	return EXTENSIONS[name.slice(dot + 1).toLowerCase()] ?? null;
}

// The one highlighter, made on first use with both themes, and the languages it has loaded.
let highlighter: Promise<HighlighterCore> | null = null;
const loaded = new Map<string, Promise<void>>();

// The highlighter, with `language`'s grammar loaded.
async function highlighterFor(language: string): Promise<HighlighterCore> {
	highlighter ??= createHighlighterCore({
		themes: [import("shiki/themes/ayu-light.mjs"), import("shiki/themes/ayu-dark.mjs")],
		langs: [],
		engine: createJavaScriptRegexEngine(),
	});
	const ready = await highlighter;
	const grammar = GRAMMARS[language];
	if (grammar === undefined) return ready;
	let loading = loaded.get(language);
	if (loading === undefined) {
		loading = grammar().then((module) => ready.loadLanguage(module.default));
		loaded.set(language, loading);
	}
	await loading;
	return ready;
}

// `code`'s lines, each its tokens, in `language`, coloured in both themes.
async function tokensOf(code: string, language: string): Promise<Token[][]> {
	const ready = await highlighterFor(language);
	return ready.codeToTokensWithThemes(code, { lang: language, themes: THEMES }).map((line) =>
		line.map((token) => ({
			text: token.content,
			light: token.variants.light?.color ?? null,
			dark: token.variants.dark?.color ?? null,
		})),
	);
}

// The patches already coloured, by their language and text, so a card scrolled away and back
// (the pull request page's virtual list) shows its colours at once, colouring nothing again.
const colored = new Map<string, Token[][][]>();

// The cache's key of a patch in a language.
function keyOf(patch: string, language: string): string {
	return `${language}\u0000${patch}`;
}

// The tokens of `patch` in `language`, if they were coloured already; none otherwise.
export function coloredOf(patch: string, language: string): Token[][][] | null {
	return colored.get(keyOf(patch, language)) ?? null;
}

// `patch`'s hunks' tokens in `language`, kept for next time (`coloredOf`).
export async function highlightPatch(
	patch: string,
	hunks: PatchHunk[],
	language: string,
): Promise<Token[][][]> {
	const key = keyOf(patch, language);
	let running = colouring.get(key);
	if (running === undefined) {
		running = highlightHunks(hunks, language).then((tokens) => {
			colored.set(key, tokens);
			return tokens;
		});
		// Forgotten once settled, either way (the failure is the caller's to read).
		const forget = () => colouring.delete(key);
		void running.then(forget, forget);
		colouring.set(key, running);
	}
	return running;
}

// The patches being coloured now, so many rows of one file asking at once colour it once.
const colouring = new Map<string, Promise<Token[][][]>>();

// The patches coloured from their whole files (`highlightFromFiles`), by the cache's key: exact,
// never coloured again.
const exact = new Set<string>();

// Whether `patch` in `language` was coloured from its whole files already.
export function colouredExactly(patch: string, language: string): boolean {
	return exact.has(keyOf(patch, language));
}

// A file's whole text before and after the change, null on a side it isn't (an added file's
// before), to colour its patch as Zed does: in the context of the whole file.
export type Sides = { before: string | null; after: string | null };

// `patch`'s hunks' tokens in `language` from its whole files, each line taking its own from its
// side's file by its number, kept for next time in place of its hunks' (`coloredOf`). A hunk
// starting inside a comment (`@@ -18,6 +21,7 @@` on ` *   await getObject(…)`) is coloured as
// the comment it is, which coloured alone it can't be: it never sees the comment's `/**`.
export async function highlightFromFiles({
	patch,
	hunks,
	language,
	sides,
}: {
	patch: string;
	hunks: PatchHunk[];
	language: string;
	sides: Sides;
}): Promise<Token[][][]> {
	const [before, after] = await Promise.all([
		tokensOrNone(sides.before, language),
		tokensOrNone(sides.after, language),
	]);
	const tokens = fromFiles(hunks, { before, after });
	const key = keyOf(patch, language);
	colored.set(key, tokens);
	exact.add(key);
	return tokens;
}

// The tokens of `code` in `language`; none without code.
async function tokensOrNone(code: string | null, language: string): Promise<Token[][] | null> {
	if (code === null) return null;
	return tokensOf(code, language);
}

// Each hunk's lines' tokens from the whole files' lines: a line taken out from before's by its
// number there, a line kept or put in from after's by its number there; a line its file has no
// tokens for (the file missing, or shorter than the patch says) plainly.
//
//   "@@ -18 +21 @@", " *", "+ * await d()" with after's lines 21 and 22 → [after[20], after[21]]
//   a line taken out at 7, before missing → [plain]
export function fromFiles(
	hunks: PatchHunk[],
	{ before, after }: { before: Token[][] | null; after: Token[][] | null },
): Token[][][] {
	return hunks.map((hunk) =>
		hunk.lines.map((line) => {
			const [side, number] = line.kind === "removed" ? [before, line.before] : [after, line.after];
			if (side === null || number === null) return plain(line.text);
			return side.at(number - 1) ?? plain(line.text);
		}),
	);
}

// Each hunk's lines' tokens, in `language`: each hunk's sides tokenised as a whole, each line
// taking its own (`sided`).
export async function highlightHunks(hunks: PatchHunk[], language: string): Promise<Token[][][]> {
	return Promise.all(
		hunks.map(async (hunk) => {
			const { before, after } = sidesOf(hunk);
			const [beforeTokens, afterTokens] = await Promise.all([
				tokensOf(before.join("\n"), language),
				tokensOf(after.join("\n"), language),
			]);
			return sided(hunk, beforeTokens, afterTokens);
		}),
	);
}

// A hunk's code on each side: before, its lines kept and taken out; after, kept and put in.
//
//   " a", "-b", "+c", " d" → before ["a", "b", "d"], after ["a", "c", "d"]
export function sidesOf(hunk: PatchHunk): { before: string[]; after: string[] } {
	const before = hunk.lines.filter((line) => line.kind !== "added").map((line) => line.text);
	const after = hunk.lines.filter((line) => line.kind !== "removed").map((line) => line.text);
	return { before, after };
}

// Each line of `hunk` with its tokens from its side: one taken out from before's, one kept or
// put in from after's, in turn; a line its side has no tokens for (none should be) plainly.
//
//   " a", "-b", "+c" with before [A, B], after [A', C] → [A', B, C]
export function sided(hunk: PatchHunk, before: Token[][], after: Token[][]): Token[][] {
	let fromBefore = 0;
	let fromAfter = 0;
	return hunk.lines.map((line) => {
		if (line.kind === "removed") {
			const tokens = before.at(fromBefore);
			fromBefore += 1;
			return tokens ?? plain(line.text);
		}
		// Kept lines are on both sides: counted on each, coloured from after's.
		if (line.kind === "same") fromBefore += 1;
		const tokens = after.at(fromAfter);
		fromAfter += 1;
		return tokens ?? plain(line.text);
	});
}

// A line's text in one token of its own colour.
function plain(text: string): Token[] {
	return [{ text, light: null, dark: null }];
}
