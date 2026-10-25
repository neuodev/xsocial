import { ChevronRight, ChevronsDownUp, ChevronsUpDown } from "lucide-react";
import { type ReactNode, useState } from "react";

import { IconButton } from "@/button";

// Any JSON value as a tree to read and fold, in Geist Mono, its first line ending in two small
// icon buttons, Expand all (⇕) and Collapse all (⇳), so the tree starts at the top rather than
// under a row of its own:
//
//   ▾ {3}                                                   [⇕][⇳]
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
		<div className="overflow-x-auto font-mono text-body-sm">
			<Node
				key={levels.drawn}
				label={null}
				value={value}
				depth={0}
				open={levels.open}
				end={<FoldAll onExpand={() => show(Number.POSITIVE_INFINITY)} onCollapse={() => show(0)} />}
			/>
		</div>
	);
}

// Expand all and Collapse all as two small icon buttons at the end of the tree's first line,
// each named by its tooltip: chevrons pulling apart to unfold, pushing together to fold. A press
// on them is theirs alone: it doesn't fold the line they sit on (`preventDefault` on the line's
// own toggle).
function FoldAll({ onExpand, onCollapse }: { onExpand: () => void; onCollapse: () => void }) {
	return (
		// biome-ignore lint/a11y/noStaticElementInteractions: only stops the line folding; the buttons are what is pressed.
		// biome-ignore lint/a11y/useKeyWithClickEvents: the buttons take the keys themselves.
		<span className="ms-auto flex shrink-0 gap-0.5" onClick={(event) => event.preventDefault()}>
			<IconButton
				label="Expand all"
				size="sm"
				icon={<ChevronsUpDown aria-hidden="true" />}
				onClick={onExpand}
			/>
			<IconButton
				label="Collapse all"
				size="sm"
				icon={<ChevronsDownUp aria-hidden="true" />}
				onClick={onCollapse}
			/>
		</span>
	);
}

// One value under its key (or index), or alone at the root (`label` null), with `end` at the end
// of its first line, if any: the root's fold buttons.
function Node({
	label,
	value,
	depth,
	open,
	end = null,
}: {
	label: string | null;
	value: unknown;
	depth: number;
	open: number;
	end?: ReactNode;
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
				{end}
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
