import { safeAsync } from "@xsocial/common";
import { memo, useEffect, useMemo, useState } from "react";

import { coloredOf, highlightPatch, type Token } from "@/highlight";
import { hunksOf, type PatchChange, type PatchHunk, type PatchLine } from "@/unified";

// A file's patch as Zed's diff shows it, set in DESIGN.md's code block (§8): Geist Mono on the
// code's line over the raised surface. Each line (`LineRow`): a thin bar at its edge marking
// what its run of changed lines did (put in green, taken out red, both, a modification, amber),
// its number in the file after (none for a line taken out) in quaternary grey, then its code as
// written, coloured as Zed's Ayu themes colour it once its language's grammar is loaded
// (highlight.ts; plain until then, and for a language it doesn't know), a line too long for the
// width wrapping under itself. Lines put in wash in `diff-add`, taken out in `diff-remove` (§2).
// No signs and no hunk headers: hunks are parted by a hairline. A screen reader hears "Added:"
// or "Removed:" before a changed line.
//
//   ▌ 10   let a = 1;
//   ▌      let b = 2;        (taken out: red wash, amber bar)
//   ▌ 11   let b = 3;        (put in: green wash, amber bar)
//   ─────
//     40   fn main() {
//
// `Patch` draws a whole patch (Settings' sample); a pull request's page draws its lines one by
// one in a virtual list (desktop's pulls/list.tsx), each a `LineRow`.
export const Patch = memo(function Patch({
	patch,
	language,
}: {
	patch: string;
	language: string | null;
}) {
	const hunks = useMemo(() => hunksOf(patch), [patch]);
	const colored = useHighlighted(patch, hunks, language);
	return (
		<div className="bg-raised">
			{hunks.map((hunk, at) => (
				<HunkRows key={hunk.header} hunk={hunk} gap={at > 0} tokens={colored?.at(at) ?? null} />
			))}
		</div>
	);
});

// A hunk's lines, the first under a hairline when a hunk comes before it.
function HunkRows({
	hunk,
	gap,
	tokens,
}: {
	hunk: PatchHunk;
	gap: boolean;
	tokens: Token[][] | null;
}) {
	return hunk.lines.map((line, at) => (
		<LineRow
			key={`${line.kind}:${line.before}:${line.after}`}
			line={line}
			tokens={tokens?.at(at) ?? null}
			gap={gap && at === 0}
		/>
	));
}

// How long a patch stays drawn before it is coloured, in milliseconds: one scrolled past quickly
// is gone before then, and costs no colouring at all.
const SETTLE_MS = 100;

// Each hunk's lines' tokens once coloured: at once when coloured before (highlight.ts keeps
// them), else once it has stayed drawn SETTLE_MS; none before, nor for a language it doesn't
// know, nor when colouring failed (the code shows plain).
function useHighlighted(
	patch: string,
	hunks: PatchHunk[],
	language: string | null,
): Token[][][] | null {
	const [colored, setColored] = useState<{ hunks: PatchHunk[]; tokens: Token[][][] } | null>(null);
	useEffect(() => {
		if (language === null || coloredOf(patch, language) !== null) return;
		// A newer patch or language, or the patch gone, cancels what this one would do.
		let current = true;
		const settled = setTimeout(async () => {
			const result = await safeAsync(() => highlightPatch(patch, hunks, language));
			if (current && !result.error()) setColored({ hunks, tokens: result.unwrap() });
		}, SETTLE_MS);
		return () => {
			current = false;
			clearTimeout(settled);
		};
	}, [patch, hunks, language]);
	if (language !== null) {
		const cached = coloredOf(patch, language);
		if (cached !== null) return cached;
	}
	if (colored === null || colored.hunks !== hunks) return null;
	return colored.tokens;
}

// How a line is marked over its wash: selected (the accent, as a text selection), highlighted
// (an annotation's, a highlighter's amber), or not.
export type LineMark = "selected" | "highlighted" | null;

// One line of a patch: its change's bar, its number after, its code (wrapping), washed by its
// kind and marked over it (`mark`); a hairline above it when it opens a hunk after another
// (`gap`). Its number presses (`onPress`: `LinePress`) where its lines can be selected; plain
// text elsewhere. Drawn again only when its line, tokens, gap or mark change, as a list
// scrolling around it redraws its rows each frame.
export const LineRow = memo(function LineRow({
	line,
	tokens,
	gap,
	mark = null,
	onPress,
}: {
	line: PatchLine;
	tokens: Token[] | null;
	gap: boolean;
	mark?: LineMark;
	onPress?: (press: LinePress) => void;
}) {
	return (
		<div
			data-gap={gap}
			className={`relative flex font-mono text-code data-[gap=true]:border-code-edge data-[gap=true]:border-t ${WASH[line.kind]}`}
		>
			<Mark mark={mark} />
			<span aria-hidden="true" className="w-1 shrink-0">
				<Bar change={line.change} />
			</span>
			<LineNumber line={line} onPress={onPress} />
			<span className="min-w-0 flex-1 whitespace-pre-wrap break-words pe-3 text-fg-primary">
				<span className="sr-only">{SPOKEN[line.kind]}</span>
				<Code text={line.text} tokens={tokens} />
			</span>
		</div>
	);
});

// A line's mark, a tint laid over its wash, so a line put in or taken out still reads as one;
// nothing unmarked.
function Mark({ mark }: { mark: LineMark }) {
	if (mark === null) return null;
	return (
		<span aria-hidden="true" className={`pointer-events-none absolute inset-0 ${MARK[mark]}`} />
	);
}

const MARK: Record<Exclude<LineMark, null>, string> = {
	selected: "bg-accent/20",
	highlighted: "bg-warning/20",
};

// A press on a line's number: with shift held or not, and whether it is held (a mouse's, which a
// drag may stretch) or done at once (a key's).
export type LinePress = { shift: boolean; held: boolean };

// A line's number after the change (none for one taken out); a button selecting it where lines
// can be selected, pressed on the mouse going down, so a drag from it selects lines, never text;
// Enter or Space press it from the keyboard.
function LineNumber({ line, onPress }: { line: PatchLine; onPress?: (press: LinePress) => void }) {
	const shown = "w-12 shrink-0 select-none px-3 text-end text-fg-quaternary tabular-nums";
	if (onPress === undefined) return <span className={shown}>{line.after}</span>;
	return (
		<button
			type="button"
			aria-label={`Select line ${line.after ?? line.before ?? ""}`}
			onMouseDown={(event) => {
				event.preventDefault();
				onPress({ shift: event.shiftKey, held: true });
			}}
			onClick={(event) => {
				// A click's `detail` counts mouse presses: 0 for a key's, the mouse's done already.
				if (event.detail === 0) onPress({ shift: event.shiftKey, held: false });
			}}
			className={`${shown} cursor-pointer hover:text-fg-primary`}
		>
			{line.after}
		</button>
	);
}

// The bar at a changed line's edge, in its run's colour, the line's full height; nothing for a
// kept line.
function Bar({ change }: { change: PatchChange | null }) {
	if (change === null) return null;
	return <span className={`block h-full w-0.75 ${BAR[change]}`} />;
}

// A line's code: its tokens, each with its colour in both themes (styles.css's `.code-token`
// shows the one of the app's theme), once coloured; its text plain before. An empty line keeps
// a line's height.
function Code({ text, tokens }: { text: string; tokens: Token[] | null }) {
	if (tokens === null || tokens.length === 0) return plainOf(text);
	return keyed(tokens).map(({ key, token }) => (
		<span
			key={key}
			className="code-token"
			style={{ "--token-light": token.light ?? undefined, "--token-dark": token.dark ?? undefined }}
		>
			{token.text}
		</span>
	));
}

// A line's text plain; for an empty one, a zero-width space, so it keeps a line's height.
function plainOf(text: string): string {
	if (text === "") return "​";
	return text;
}

// Each token with a key steady across renders: its place on the line, as two tokens may read
// alike.
function keyed(tokens: Token[]): { key: number; token: Token }[] {
	return tokens.map((token, at) => ({ key: at, token }));
}

const WASH: Record<PatchLine["kind"], string> = {
	same: "",
	removed: "bg-diff-remove",
	added: "bg-diff-add",
};
const BAR: Record<PatchChange, string> = {
	added: "bg-success",
	removed: "bg-danger",
	modified: "bg-modified",
};
const SPOKEN: Record<PatchLine["kind"], string> = {
	same: "",
	removed: "Removed:",
	added: "Added:",
};
