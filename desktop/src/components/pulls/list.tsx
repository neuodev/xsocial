import { useVirtualizer, type Virtualizer } from "@tanstack/react-virtual";
import { safeAsync } from "@xsocial/common";
import {
	coloredOf,
	colouredExactly,
	highlightFromFiles,
	highlightPatch,
	hunksOf,
	LineRow,
	languageOf,
	type PatchHunk,
	type Sides,
	type Token,
	useLatest,
} from "@xsocial/ui";
import { ChevronRight } from "lucide-react";
import { type RefObject, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import type { ChangedFile, Side } from "@/api";
import { useCodeSize } from "@/code";
import { fetchFile } from "@/components/pulls/contents";
import { FileHeader } from "@/components/pulls/file";
import type { Laid } from "@/components/pulls/order";
import { PICTURE_HEIGHT, Picture } from "@/components/pulls/picture";
import {
	estimateOf,
	indexOf,
	openAtFirst,
	pinnedOf,
	type Row,
	rowsOf,
} from "@/components/pulls/rows";
import { type Commits, isPicture, whereOn } from "@/components/pulls/svg";
import type { Marking } from "@/components/pulls/viewed";
import { plural } from "@/format";

// A pull request's changed files as a virtual list (@tanstack/react-virtual), a line of code a
// row, as Zed's diff (rows.ts): only the rows near the screen are mounted, about sixty however
// large the pull request, each line's height known before it is drawn (the code's line height),
// so it opens, scrolls fast and re-lays out (the agent's panel opening beside it) at once, never
// showing a gap. The list scrolls with the code pane it sits in, under the page's header
// (`scrollMargin`).
//
// A file's card is drawn by its rows: its header the card's top edge, its lines its sides, its
// last line its foot. While its lines scroll past, its header is pinned over them, as Zed's.
// Only the files on screen are coloured, once the scroll has settled (`useColouring`).
//
// An SVG shows as the picture it is, before and after (picture.tsx), until its header's switch
// shows its patch.
//
// What a row can't keep once unmounted, the list keeps for it: which files are folded, which
// pictures show raw, and whether the tests are open. The file tree scrolls it to a file by its
// header's row (`jump`).

// The list's state, made by `useFileList`, read by `FileList` and the tree.
export type FileListing = {
	// The commits its files were listed at, which its pictures are fetched at.
	commits: Commits | null;
	rows: Row[];
	virtualizer: Virtualizer<HTMLDivElement, Element>;
	list: RefObject<HTMLElement | null>;
	margin: number;
	// The file whose lines are at the top of the screen, its header pinned over them.
	pinned: ChangedFile | null;
	fold: (path: string, open: boolean) => void;
	// Whether a file shows as a picture (null for one that can't), and switching it.
	renderedOf: (file: ChangedFile) => boolean | null;
	render: (path: string, rendered: boolean) => void;
	testsOpen: boolean;
	setTestsOpen: (open: boolean) => void;
	// Scrolls the list to the file at `path`, opening the tests first for a test.
	jump: (path: string) => void;
};

// No files: the list before the diff's files load.
const EMPTY: Laid = { sections: [], tests: [] };

// The list of the files `laid`, listed at `commits`, scrolled by `pane`, `viewed` folding the
// files viewed at first.
export function useFileList({
	commits,
	laid,
	viewed,
	pane,
}: {
	commits: Commits | null;
	laid: Laid | null;
	viewed: Set<string>;
	pane: HTMLDivElement | null;
}): FileListing {
	const [testsOpen, setTestsOpen] = useState(false);
	const [folds, setFolds] = useState<ReadonlyMap<string, boolean>>(new Map());
	// Whether each picture switched shows as one (true) or raw (false); one not switched does.
	const [renders, setRenders] = useState<ReadonlyMap<string, boolean>>(new Map());
	// A line of code's height: 5/3 of its size to a whole pixel, as styles.css's `text-code` sets
	// it: 12px → 20, 16px → 27 (26.67).
	const line = Math.round((useCodeSize() * 5) / 3);

	// Each file's patch read into hunks, once per diff.
	const hunks = useMemo(() => hunksByPath(laid ?? EMPTY), [laid]);

	// Whether a file shows as a picture: an SVG does, until switched; any other can't.
	const renderedOf = useMemo(
		() => (file: ChangedFile) => {
			if (!isPicture(file.path)) return null;
			return renders.get(file.path) ?? true;
		},
		[renders],
	);

	// The rows, laid out again only when what they show changes, so they keep their identity as
	// the list scrolls (each line row is drawn again only when it changes).
	const rows = useMemo(() => {
		const isOpen = (file: ChangedFile, test: boolean) => {
			const pressed = folds.get(file.path);
			if (pressed !== undefined) return pressed;
			const rendered = renderedOf(file) === true;
			return openAtFirst({ file, viewed: viewed.has(file.path), test, rendered });
		};
		const hunksOf = (file: ChangedFile) => hunks.get(file.path) ?? [];
		return rowsOf(laid ?? EMPTY, testsOpen, { isOpen, hunksOf, renderedOf });
	}, [laid, testsOpen, folds, viewed, hunks, renderedOf]);

	// Where the list starts in the pane, under the page's header, measured once drawn.
	const list = useRef<HTMLElement | null>(null);
	const [margin, setMargin] = useState(0);
	useLayoutEffect(() => {
		const top = list.current?.offsetTop;
		if (top !== undefined && top !== margin) setMargin(top);
	});

	const virtualizer = useVirtualizer({
		count: rows.length,
		getScrollElement: () => pane,
		estimateSize: (index) => estimateRow(rows.at(index), { line, picture: PICTURE_HEIGHT }),
		getItemKey: (index) => rows.at(index)?.key ?? index,
		// A screenful of lines past each edge: a fast scroll lands on rows already drawn.
		overscan: 20,
		scrollMargin: margin,
	});
	useColouring({ rows, virtualizer, hunks, commits });

	// A test asked for while the tests are folded: scrolled to once they open.
	const [pending, setPending] = useState<string | null>(null);
	useEffect(() => {
		if (pending === null) return;
		const index = indexOf(rows, pending);
		if (index === null) return;
		virtualizer.scrollToIndex(index, { align: "start" });
		setPending(null);
	}, [pending, rows, virtualizer]);

	function jump(path: string) {
		const index = indexOf(rows, path);
		if (index !== null) return virtualizer.scrollToIndex(index, { align: "start" });
		setTestsOpen(true);
		setPending(path);
	}

	function fold(path: string, open: boolean) {
		setFolds((before) => new Map(before).set(path, open));
	}

	// Switching a picture opens it too, so the switch always shows what it switched to.
	function render(path: string, rendered: boolean) {
		setRenders((before) => new Map(before).set(path, rendered));
		fold(path, true);
	}

	// The first row showing at the pane's top: its file's header pinned, when it is a line.
	const offset = virtualizer.scrollOffset ?? 0;
	const top = virtualizer.getVirtualItems().find((item) => item.end > offset);
	const pinned = top === undefined ? null : pinnedOf(rows.at(top.index));

	return {
		commits,
		rows,
		virtualizer,
		list,
		margin,
		pinned,
		fold,
		renderedOf,
		render,
		testsOpen,
		setTestsOpen,
		jump,
	};
}

// Every file's hunks, by its path: none for a file without a patch.
function hunksByPath(laid: Laid): Map<string, PatchHunk[]> {
	const files = [
		...laid.sections.flatMap((section) => section.files.map((shown) => shown.file)),
		...laid.tests,
	];
	return new Map(files.map((file) => [file.path, hunksOf(file.patch ?? "")]));
}

// A row's height before it is drawn; a heading's for one past the end (none is asked for).
function estimateRow(row: Row | undefined, heights: { line: number; picture: number }): number {
	if (row === undefined) return 48;
	return estimateOf(row, heights);
}

// How long the files on screen stay there before they are coloured, in milliseconds: a fast
// scroll moves on before then, colouring nothing it passes.
const SETTLE_MS = 100;

// Colours the files whose lines are on screen, once the scroll has rested SETTLE_MS, each once
// (highlight.ts keeps them), drawing the list again as each is done so its rows take the colours:
// first hunk by hunk, at once; then again from its whole files at both commits once they come
// (`colour`), as Zed does, so a hunk starting inside a comment is coloured as one.
function useColouring({
	rows,
	virtualizer,
	hunks,
	commits,
}: {
	rows: Row[];
	virtualizer: Virtualizer<HTMLDivElement, Element>;
	hunks: Map<string, PatchHunk[]>;
	commits: Commits | null;
}) {
	const [, setColoured] = useState(0);
	const showing = filesShowing(rows, virtualizer);
	const latest = useLatest(showing);
	const key = showing.map((file) => file.path).join("\n");
	useEffect(() => {
		const waiting = latest.current.filter((file) => colouringOf(file, commits) !== null);
		if (key === "" || waiting.length === 0) return;
		const redraw = () => setColoured((count) => count + 1);
		const settled = setTimeout(() => {
			for (const file of waiting) {
				const asked = colouringOf(file, commits);
				if (asked === null) continue;
				void colour({ file, asked, hunks: hunks.get(file.path) ?? [], commits, redraw });
			}
		}, SETTLE_MS);
		return () => clearTimeout(settled);
	}, [key, latest, hunks, commits]);
}

// Colours one file's patch: hunk by hunk unless it was already, drawing it again; then from its
// whole files at `commits`, unless it was already or a side can't be read (over 1 MB, not text,
// GitHub unreachable: its hunks' colours stay), drawing it again.
async function colour({
	file,
	asked,
	hunks,
	commits,
	redraw,
}: {
	file: ChangedFile;
	asked: { patch: string; language: string };
	hunks: PatchHunk[];
	commits: Commits | null;
	redraw: () => void;
}) {
	const { patch, language } = asked;
	if (coloredOf(patch, language) === null) {
		await safeAsync(() => highlightPatch(patch, hunks, language));
		redraw();
	}
	if (commits === null || colouredExactly(patch, language)) return;
	const sides = await sidesOf(file, commits);
	if (sides === null) return;
	await safeAsync(() => highlightFromFiles({ patch, hunks, language, sides }));
	redraw();
}

// A file's whole text at each commit, null on a side it isn't; none when a side it is on can't
// be read.
async function sidesOf(file: ChangedFile, commits: Commits): Promise<Sides | null> {
	const [before, after] = await Promise.all([
		textOn(file, "base", commits),
		textOn(file, "head", commits),
	]);
	if (before === undefined || after === undefined) return null;
	return { before, after };
}

// A file's text on `side`: null where it isn't; undefined when it couldn't be read.
async function textOn(
	file: ChangedFile,
	side: Side,
	commits: Commits,
): Promise<string | null | undefined> {
	const where = whereOn(file, side, commits);
	if (where === null) return null;
	const fetched = await fetchFile(where);
	if (fetched.state === "failed") return undefined;
	return fetched.text;
}

// The distinct files whose lines are drawn now, in order.
function filesShowing(
	rows: Row[],
	virtualizer: Virtualizer<HTMLDivElement, Element>,
): ChangedFile[] {
	const files = new Map<string, ChangedFile>();
	for (const item of virtualizer.getVirtualItems()) {
		const row = rows.at(item.index);
		if (row?.kind === "line") files.set(row.file.path, row.file);
	}
	return [...files.values()];
}

// What colouring a file asks: its patch and its language; none for one without a patch, in a
// language it doesn't know, or coloured as well as it can be (from its whole files, or hunk by
// hunk while the commits to read them at aren't known).
function colouringOf(
	file: ChangedFile,
	commits: Commits | null,
): { patch: string; language: string } | null {
	const language = languageOf(file.path);
	if (file.patch === null || language === null) return null;
	if (colouredExactly(file.patch, language)) return null;
	if (commits === null && coloredOf(file.patch, language) !== null) return null;
	return { patch: file.patch, language };
}

// What the rows need: the files viewed, how to mark some (null before the pull request is
// prepared for review: no viewed boxes), and the list's state.
type Showing = {
	listing: FileListing;
	viewed: Set<string>;
	onMark: ((marking: Marking) => void) | null;
};

// How a file's header marks it viewed, or not: none without marking.
function viewing(
	path: string,
	onMark: ((marking: Marking) => void) | null,
): ((viewed: boolean) => void) | null {
	if (onMark === null) return null;
	return (viewed) => onMark({ paths: [path], viewed });
}

// The list: as tall as all its rows, the ones near the screen drawn where they fall, each placed
// by its `top`, to a whole pixel (a header measured 96.5px tall would set every line after it
// half a pixel off, and their edges blend into seams); the pinned header over them, at the
// pane's top.
export function FileList({ listing, viewed, onMark }: Showing) {
	const { virtualizer } = listing;
	return (
		<section
			ref={listing.list}
			aria-label="Its changed files"
			className="relative w-full"
			style={{ height: virtualizer.getTotalSize() }}
		>
			<Pinned listing={listing} viewed={viewed} onMark={onMark} />
			{virtualizer.getVirtualItems().map((item) => (
				<div
					key={item.key}
					data-index={item.index}
					ref={virtualizer.measureElement}
					className="absolute start-0 w-full"
					style={{ top: Math.round(item.start - listing.margin) }}
				>
					<RowView
						row={listing.rows.at(item.index)}
						listing={listing}
						viewed={viewed}
						onMark={onMark}
					/>
				</div>
			))}
		</section>
	);
}

// The header of the file whose lines are at the pane's top, pinned there over them, as Zed's;
// nothing while a heading or a header is at the top itself.
function Pinned({ listing, viewed, onMark }: Showing) {
	const file = listing.pinned;
	if (file === null) return null;
	const path = file.path;
	return (
		<div className="sticky top-0 z-20 h-0">
			<div className="absolute inset-x-0 top-0 rounded-t-card border border-code-edge bg-raised shadow-menu">
				<FileHeader
					file={file}
					why={null}
					viewed={viewed.has(path)}
					onViewed={viewing(path, onMark)}
					open
					onFold={(open) => listing.fold(path, open)}
					rendered={listing.renderedOf(file)}
					onRender={(rendered) => listing.render(path, rendered)}
				/>
			</div>
		</div>
	);
}

// One row: a layer's heading, the tests' heading, a file's header, one of its lines, or its note.
function RowView({ row, listing, viewed, onMark }: { row: Row | undefined } & Showing) {
	if (row === undefined) return null;
	if (row.kind === "heading") {
		return (
			<div className="flex flex-col gap-1 pt-6 pb-1">
				<SectionHeading title={row.title} count={row.count} />
				<Holds description={row.description} />
			</div>
		);
	}
	if (row.kind === "tests") {
		return (
			<TestsHeading
				count={row.count}
				open={listing.testsOpen}
				onToggle={() => listing.setTestsOpen(!listing.testsOpen)}
			/>
		);
	}
	if (row.kind === "line") return <Line row={row} />;
	if (row.kind === "picture") return <Drawing commits={listing.commits} file={row.file} />;
	if (row.kind === "note") return <Note />;
	const path = row.file.path;
	return (
		<div className="pt-3">
			<div
				data-open={row.open}
				className="rounded-t-card border-code-edge border-x border-t bg-raised data-[open=false]:rounded-b-card data-[open=false]:border-b"
			>
				<FileHeader
					file={row.file}
					why={row.why}
					viewed={viewed.has(path)}
					onViewed={viewing(path, onMark)}
					open={row.open}
					onFold={(open) => listing.fold(path, open)}
					rendered={row.rendered}
					onRender={(rendered) => listing.render(path, rendered)}
				/>
			</div>
		</div>
	);
}

// An open picture, before and after, at the commits listed; nothing before they are known.
function Drawing({ commits, file }: { commits: Commits | null; file: ChangedFile }) {
	if (commits === null) return null;
	return <Picture commits={commits} file={file} />;
}

// A line of an open file: the card's sides, its top edge under the header for the first line,
// its foot for the last; the line itself coloured once its file is (`useColouring`).
function Line({ row }: { row: Extract<Row, { kind: "line" }> }) {
	return (
		<div
			data-first={row.first}
			data-last={row.last}
			className="overflow-hidden border-code-edge border-x bg-raised data-[first=true]:border-t data-[last=true]:rounded-b-card data-[last=true]:border-b"
		>
			<LineRow line={row.line} tokens={tokensOf(row)} gap={row.gap} />
		</div>
	);
}

// A line's tokens, once its file is coloured; none before, or for a language not known.
function tokensOf(row: Extract<Row, { kind: "line" }>): Token[] | null {
	const language = languageOf(row.file.path);
	if (row.file.patch === null || language === null) return null;
	return coloredOf(row.file.patch, language)?.at(row.hunk)?.at(row.at) ?? null;
}

// Why an open file shows no lines: GitHub gives none for a binary file, or one too large.
function Note() {
	return (
		<p className="rounded-b-card border border-code-edge bg-raised px-3 py-2 text-fg-tertiary text-meta">
			No changes to show: a binary file, or one too large for GitHub to show.
		</p>
	);
}

// A section's name and how many files it holds, 15/600 as DESIGN.md's section heads.
function SectionHeading({ title, count }: { title: string; count: number }) {
	return (
		<h2 className="text-fg-primary text-section">
			{title}{" "}
			<span className="font-normal text-fg-tertiary">· {plural(count, "file", "files")}</span>
		</h2>
	);
}

// What a layer holds, as its description's first line; nothing for Other.
function Holds({ description }: { description: string | null }) {
	if (description === null) return null;
	const first = description.split("\n").find((text) => text.trim() !== "");
	if (first === undefined) return null;
	return <p className="truncate text-fg-tertiary text-meta">{first}</p>;
}

// The tests' heading, set apart and folded: "▸ Tests · 12 files", a press opening their files.
function TestsHeading({
	count,
	open,
	onToggle,
}: {
	count: number;
	open: boolean;
	onToggle: () => void;
}) {
	return (
		<button
			type="button"
			aria-expanded={open}
			onClick={onToggle}
			className="flex items-center gap-1 pt-6 pb-1 text-start"
		>
			<ChevronRight
				aria-hidden="true"
				data-open={open}
				className="size-4 text-fg-tertiary transition-transform duration-150 data-[open=true]:rotate-90"
			/>
			<SectionHeading title="Tests" count={count} />
		</button>
	);
}
