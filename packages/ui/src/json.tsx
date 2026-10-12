import { ChevronRight, ChevronsDownUp, ChevronsUpDown } from "lucide-react";
import { useState } from "react";

import { IconButton } from "@/button";

// Any JSON value as a tree to read and fold, in Geist Mono, under two icon buttons, Expand all
// (⇕) and Collapse all (⇳):
//
//                                                       [⇕] [⇳]
//   ▾ {3}
//       type: "object"
//     ▸ properties: {6}
//       required: [6] ▸
//
// Objects and arrays fold and unfold on a click (the browser's own <details>), showing how many
// entries they hold while folded. The first `open` levels start unfolded, the deeper ones
// folded, so a large document opens readable. Expand all unfolds every level, Collapse all folds
// them all: the tree is drawn again with every level open or shut, over whatever was folded by
// hand. Strings are the body grey, numbers and booleans the accent blue, null faint. A value
// with nothing to fold (a string, a number) shows without the buttons.
export function Json({ value, open = 1 }: { value: unknown; open?: number }) {
	// How many levels are open, and a count that changes with each button, drawing the tree
	// again (`key`) so the buttons win over what was folded by hand.
	const [levels, setLevels] = useState({ open, drawn: 0 });
	const show = (next: number) => setLevels(({ drawn }) => ({ open: next, drawn: drawn + 1 }));
	return (
		<div className="flex flex-col gap-1">
			<FoldAll
				value={value}
				onExpand={() => show(Number.POSITIVE_INFINITY)}
				onCollapse={() => show(0)}
			/>
			<div className="overflow-x-auto font-mono text-body-sm">
				<Node key={levels.drawn} label={null} value={value} depth={0} open={levels.open} />
			</div>
		</div>
	);
}

// Expand all and Collapse all as two icon buttons at the end of the line above the tree, each
// named by its tooltip: chevrons pulling apart to unfold, pushing together to fold. Nothing for a
// value with nothing to fold.
function FoldAll({
	value,
	onExpand,
	onCollapse,
}: {
	value: unknown;
	onExpand: () => void;
	onCollapse: () => void;
}) {
	if (children(value) === null) return null;
	return (
		<div className="flex justify-end gap-1">
			<IconButton
				label="Expand all"
				icon={<ChevronsUpDown aria-hidden="true" />}
				onClick={onExpand}
			/>
			<IconButton
				label="Collapse all"
				icon={<ChevronsDownUp aria-hidden="true" />}
				onClick={onCollapse}
			/>
		</div>
	);
}

// One value under its key (or index), or alone at the root (`label` null).
function Node({
	label,
	value,
	depth,
	open,
}: {
	label: string | null;
	value: unknown;
	depth: number;
	open: number;
}) {
	const entries = children(value);
	if (entries === null) {
		return (
			<div className="whitespace-pre-wrap break-words ps-5">
				<Label label={label} />
				<Leaf value={value} />
			</div>
		);
	}
	return (
		<details open={depth < open} className="group">
			<summary className="flex cursor-pointer list-none items-center gap-1 rounded-sm hover:bg-hairline-soft [&::-webkit-details-marker]:hidden">
				<ChevronRight
					aria-hidden="true"
					className="size-4 shrink-0 text-mute transition-transform group-open:rotate-90"
				/>
				<Label label={label} />
				<span className="text-faint">{summary(value, entries.length)}</span>
			</summary>
			<div className="ms-2 border-hairline border-s ps-2">
				{entries.map(([key, child]) => (
					<Node key={key} label={key} value={child} depth={depth + 1} open={open} />
				))}
			</div>
		</details>
	);
}

function Label({ label }: { label: string | null }) {
	if (label === null) return null;
	return <span className="text-ink">{label}: </span>;
}

// A value with nothing under it, coloured by its kind.
//
// | value     | shows       | colour      |
// | --------- | ----------- | ----------- |
// | `"hi"`    | `"hi"`      | body grey   |
// | `3`       | `3`         | accent blue |
// | `true`    | `true`      | accent blue |
// | `null`    | `null`      | faint       |
function Leaf({ value }: { value: unknown }) {
	if (typeof value === "string") return <span className="text-body">{JSON.stringify(value)}</span>;
	if (value === null || value === undefined) return <span className="text-faint">null</span>;
	return <span className="text-link">{String(value)}</span>;
}

// An object's or an array's entries, as [key, value] pairs (an array's keys its indexes);
// `null` for any other value, which has none.
//
// | value          | entries                     |
// | -------------- | --------------------------- |
// | `{ a: 1 }`     | `[["a", 1]]`                |
// | `["x", "y"]`   | `[["0", "x"], ["1", "y"]]`  |
// | `"x"`, `null`  | `null`                      |
export function children(value: unknown): [string, unknown][] | null {
	if (Array.isArray(value)) return value.map((child, index) => [String(index), child]);
	if (typeof value === "object" && value !== null) return Object.entries(value);
	return null;
}

// What a folded object or array says of itself: `{3}` for an object of three keys, `[6]` for an
// array of six items.
function summary(value: unknown, count: number): string {
	if (Array.isArray(value)) return `[${count}]`;
	return `{${count}}`;
}
