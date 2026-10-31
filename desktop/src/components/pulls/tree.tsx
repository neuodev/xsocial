import { Checkbox } from "@xsocial/ui";
import { FileDiff, FileMinus, FilePlus, Folder, FolderOpen } from "lucide-react";
import { useState } from "react";

import type { ChangedFile } from "@/api";
import { ThreadCount } from "@/components/pulls/file";
import { type Node, pathsUnder, treeOf } from "@/components/pulls/folders";
import { LinesChanged } from "@/components/pulls/lines";
import type { Laid } from "@/components/pulls/order";
import { boxOf, type Marking, pressOf } from "@/components/pulls/viewed";
import { count, plural } from "@/format";

// The changed files beside the code, as Zed's git panel lists them: how many the member viewed;
// each layer in the order the page reads them (its name and how many files it holds), its files
// as a folder tree under it (folders.ts), each file its change's icon, its name, its open threads
// (file.tsx, `ThreadCount`) and its lines added and removed; the tests last. Every row ends in its viewed box (viewed.ts): a file's
// ticked once viewed, a folder's or a layer's once all under it are, a dash while some are;
// ticking one marks all under it; no box at all before the pull request is prepared for review
// (`onMark` null), as viewed marks are a diff's. A press on a file scrolls the code to it.
//
//   12 of 50 viewed
//   Schema · 1 file                          ☐
//     ▢ api/migrations                       ☐
//         ⊞ 0047_diffs.sql     💬 2 +40 −0   ☐
//   Other · 2 files                          ⊟
//     ▢ desktop/src                          ⊟
//         ⊡ api.ts                  +77 −0   ☑
export function FileTree({
	laid,
	viewed,
	onMark,
	onJump,
	threadsOf,
}: {
	laid: Laid;
	viewed: Set<string>;
	onMark: ((marking: Marking) => void) | null;
	// Scrolls the code to the file at a path (list.tsx, `jump`).
	onJump: (path: string) => void;
	// How many open threads the file at a path has (list.tsx, `threadsOf`).
	threadsOf: (path: string) => number;
}) {
	const marking = { viewed, onMark, onJump, threadsOf };
	return (
		<nav
			aria-label="The changed files"
			className="flex w-80 shrink-0 flex-col gap-4 overflow-y-auto border-code-edge border-e px-2 py-4"
		>
			<Seen laid={laid} viewed={viewed} onMark={onMark} />
			{laid.sections.map((section) => (
				<Layer
					key={section.key}
					title={section.title}
					files={section.files.map((shown) => shown.file)}
					{...marking}
				/>
			))}
			<Tests tests={laid.tests} {...marking} />
		</nav>
	);
}

// What a row needs: the files viewed, how to mark some, how to scroll the code to one, and how
// many open threads one has.
type Marks = {
	viewed: Set<string>;
	onMark: ((marking: Marking) => void) | null;
	onJump: (path: string) => void;
	threadsOf: (path: string) => number;
};

// How many of the files the member viewed: "12 of 50 viewed"; nothing before it is prepared.
function Seen({
	laid,
	viewed,
	onMark,
}: {
	laid: Laid;
	viewed: Set<string>;
	onMark: ((marking: Marking) => void) | null;
}) {
	if (onMark === null) return null;
	const files = laid.sections.flatMap((section) => section.files).length + laid.tests.length;
	return (
		<p className="px-2 text-fg-tertiary text-meta tabular-nums">
			{count(viewed.size)} of {count(files)} viewed
		</p>
	);
}

// The tests set apart, under their own heading; nothing when there are none.
function Tests({ tests, ...marking }: { tests: ChangedFile[] } & Marks) {
	if (tests.length === 0) return null;
	return <Layer title="Tests" files={tests} {...marking} />;
}

// A layer's heading, 12/500 tertiary with its count, and its box; then its files' tree.
function Layer({ title, files, ...marking }: { title: string; files: ChangedFile[] } & Marks) {
	const paths = files.map((file) => file.path);
	return (
		<section className="flex flex-col">
			<div className="flex items-center gap-2 px-2 pb-1">
				<h3 className="min-w-0 flex-1 truncate font-medium text-fg-tertiary text-meta">
					{title} · {plural(files.length, "file", "files")}
				</h3>
				<ViewedBox paths={paths} label={`${title} viewed`} {...marking} />
			</div>
			<Rows nodes={treeOf(files)} depth={0} {...marking} />
		</section>
	);
}

// The tree's rows at one depth, each indented 12px a level.
function Rows({ nodes, depth, ...marking }: { nodes: Node[]; depth: number } & Marks) {
	return (
		<ul className="flex flex-col">
			{nodes.map((node) => (
				<Row key={node.key} node={node} depth={depth} {...marking} />
			))}
		</ul>
	);
}

// A folder, or a file.
function Row({ node, depth, ...marking }: { node: Node; depth: number } & Marks) {
	if (node.kind === "file") {
		return <Leaf file={node.file} name={node.name} depth={depth} {...marking} />;
	}
	return <Branch node={node} depth={depth} {...marking} />;
}

// A folder: its icon (open or shut) and its name, a press folding or unfolding what it holds,
// and its box; then, while open, what it holds a level in. Open at first.
function Branch({
	node,
	depth,
	...marking
}: { node: Extract<Node, { kind: "folder" }>; depth: number } & Marks) {
	const [open, setOpen] = useState(true);
	return (
		<li>
			<div className="flex h-7 items-center gap-2 rounded-card pe-2 transition-colors duration-150 hover:bg-divider">
				<button
					type="button"
					aria-expanded={open}
					onClick={() => setOpen(!open)}
					className="flex h-7 min-w-0 flex-1 items-center gap-1.5 text-start text-fg-secondary text-ui hover:text-fg-primary"
					style={{ paddingInlineStart: indent(depth) }}
				>
					<FolderIcon open={open} />
					<span className="min-w-0 flex-1 truncate">{node.name}</span>
				</button>
				<ViewedBox paths={pathsUnder(node)} label={`${node.name} viewed`} {...marking} />
			</div>
			<Contents open={open} nodes={node.children} depth={depth + 1} {...marking} />
		</li>
	);
}

// A folder's icon: open while it shows what it holds, shut once folded.
function FolderIcon({ open }: { open: boolean }) {
	const drawn = "size-4 shrink-0 text-fg-tertiary";
	if (open) return <FolderOpen aria-hidden="true" className={drawn} />;
	return <Folder aria-hidden="true" className={drawn} />;
}

// What a folder holds, while it is open.
function Contents({
	open,
	nodes,
	depth,
	...marking
}: { open: boolean; nodes: Node[]; depth: number } & Marks) {
	if (!open) return null;
	return <Rows nodes={nodes} depth={depth} {...marking} />;
}

// A file: its change's icon, its name (its whole path on hover), its open threads, and its lines
// added and removed, a press scrolling the code to it; then its box.
function Leaf({
	file,
	name,
	depth,
	...marking
}: { file: ChangedFile; name: string; depth: number } & Marks) {
	return (
		<li className="flex h-7 items-center gap-2 rounded-card pe-2 transition-colors duration-150 hover:bg-divider">
			<button
				type="button"
				title={file.path}
				onClick={() => marking.onJump(file.path)}
				className="flex h-7 min-w-0 flex-1 items-center gap-1.5 text-start text-fg-secondary text-ui hover:text-fg-primary"
				style={{ paddingInlineStart: indent(depth) }}
			>
				<ChangeIcon status={file.status} />
				<span className="min-w-0 flex-1 truncate">{name}</span>
				<ThreadCount count={marking.threadsOf(file.path)} />
				<span className="shrink-0 text-meta">
					<LinesChanged additions={file.additions} deletions={file.deletions} />
				</span>
			</button>
			<ViewedBox paths={[file.path]} label={`${name} viewed`} {...marking} />
		</li>
	);
}

// The viewed box of the files at `paths`: ticked once all are viewed, a dash while some are;
// a press marks them all, or unmarks them once all are; none before it is prepared.
function ViewedBox({ paths, label, viewed, onMark }: { paths: string[]; label: string } & Marks) {
	if (onMark === null) return null;
	const box = boxOf(paths, viewed);
	return (
		<Checkbox
			checked={box.checked}
			partly={box.partly}
			label={label}
			onChange={() => onMark(pressOf(paths, viewed))}
		/>
	);
}

// A row's indent: 8px, then 12px a level, as Zed's tree steps in.
function indent(depth: number): string {
	return `${8 + depth * 12}px`;
}

// A file's change, as Zed draws it: added a plus in green, removed a minus in red, anything
// else (modified, renamed) a diff in the text's tertiary grey.
function ChangeIcon({ status }: { status: string }) {
	const drawn = "size-4 shrink-0";
	if (status === "added") {
		return <FilePlus aria-label="Added" className={`${drawn} text-success`} />;
	}
	if (status === "removed") {
		return <FileMinus aria-label="Removed" className={`${drawn} text-danger`} />;
	}
	return <FileDiff aria-label="Changed" className={`${drawn} text-fg-tertiary`} />;
}
