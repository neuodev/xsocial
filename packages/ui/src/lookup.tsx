import { Combobox } from "@base-ui/react/combobox";
import { cva } from "class-variance-authority";
import { type ReactNode, useState } from "react";

import type { Loaded } from "@/agent/source";
import { More } from "@/more";
import { type CursorPage, type Pages, usePages } from "@/pages";
import { useSettled } from "@/settled";
import { Skeleton } from "@/skeleton";

// Linear's search menu over what the app finds as you type, rather than over a list it holds:
// a trigger (an icon, in a card's header) opening a floating list with a search at its top, each
// result with its icon, its name and a quiet hint at its end, a page at a time as it scrolls.
// Picking one hands it over and closes. Property (property.tsx) is the same menu over a list
// known in full (statuses, labels); this one asks `load` for each search, once the typing
// pauses, and only while it is open, so nothing is asked of the server until it is.
//
//   (+)
//   ┌──────────────────────────────────────────────┐
//   │ Link a pull request…                         │   ← type to search; ↑↓ and Enter pick
//   │ ⎇  app#118 Link issues to their PRs   jane · Oct 30 │
//   │ ⎌  www#7   Fix the footer                  Linked │   ← `disabled`: shown, not picked
//   │ ░░░░░░░░░░░░░░░░░░                            │   ← the next page, as it scrolls near
//   └──────────────────────────────────────────────┘
//
// Base UI's Combobox runs the behaviour (keyboard, focus, positioning, right to left), its own
// filtering off (`filter={null}`): the results are what `load` answered.

// What a result is shown as: its key (unique among them), its id in grey before its name, as
// Linear shows an issue's ("xhire#75"), its name, its icon, a quiet hint at its end
// ("jane · Oct 30", "Linked"), and whether it can't be picked.
export type Found = {
	key: string;
	id?: string;
	label: string;
	icon?: ReactNode;
	hint?: string;
	disabled?: boolean;
};

// How long the search waits for the typing to pause before asking `load`.
const SETTLE_MS = 300;

// A page with nothing in it, for while the menu is closed.
const NOTHING = { items: [], next: null, total: null };

export function Lookup<T>({
	trigger,
	"aria-label": label,
	placeholder,
	load,
	foundOf,
	onPick,
	report,
	empty,
	look = "bare",
}: {
	// What the trigger shows: an icon (`bare`), or an icon and words (`row`).
	trigger: ReactNode;
	// How the trigger looks, as Property's do: `bare`, a round icon button in a card's header,
	// the menu under its end; `row`, a line across a sidebar's column ("⎇ Add pull request"),
	// a wash on hover, the menu under its start.
	look?: "bare" | "row";
	// What it does, for screen readers and the trigger's tooltip: "Link a pull request".
	"aria-label": string;
	// The search's words, Linear's: "Link a pull request…".
	placeholder: string;
	// A page of what matches `search` (trimmed; "" for all), from `cursor` on.
	load: (search: string, cursor: string | null) => Promise<CursorPage<T>>;
	// How each result shows.
	foundOf: (item: T) => Found;
	onPick: (item: T) => void;
	// Says why a page couldn't be loaded (a toast).
	report: (message: string) => void;
	// What an empty list says: "No pull request matches."
	empty: string;
}) {
	const [open, setOpen] = useState(false);
	const [query, setQuery] = useState("");
	const search = useSettled(query.trim(), SETTLE_MS);

	// The results, asked for only while open, afresh for each search; never reloaded on their own.
	const [results, more] = usePages({
		load: (cursor) => (open ? load(search, cursor) : Promise.resolve(NOTHING)),
		key: JSON.stringify({ open, search }),
		id: (item) => foundOf(item).key,
		onChange: () => () => {},
		report,
	});
	const items = results.state === "ready" ? results.data.items : [];

	// Closed, it forgets what was typed, as Linear's menus do.
	function openChanged(next: boolean) {
		setOpen(next);
		if (!next) setQuery("");
	}

	// A result picked is handed over; the menu keeps no value of its own (null), so it is ready
	// for the next.
	function picked(item: T | null) {
		if (item !== null) onPick(item);
	}

	return (
		<Combobox.Root
			items={items}
			value={null}
			onValueChange={picked}
			inputValue={query}
			onInputValueChange={setQuery}
			filter={null}
			open={open}
			onOpenChange={openChanged}
			itemToStringLabel={(item: T) => foundOf(item).label}
			isItemEqualToValue={(item: T, other: T) => foundOf(item).key === foundOf(other).key}
		>
			<Combobox.Trigger
				aria-label={label}
				title={label}
				onClick={(event) => event.stopPropagation()}
				className={triggerOf({ look })}
			>
				{trigger}
			</Combobox.Trigger>
			<Combobox.Portal>
				<Combobox.Positioner align={ALIGN[look]} sideOffset={4} className="z-[70]">
					<Combobox.Popup onClick={(event) => event.stopPropagation()} className={popup}>
						<Combobox.Input
							placeholder={placeholder}
							aria-label={placeholder}
							className="h-10 border-hairline border-b bg-transparent px-3 text-body-md text-ink outline-none placeholder:text-faint"
						/>
						<Results results={results} more={more} foundOf={foundOf} empty={empty} />
					</Combobox.Popup>
				</Combobox.Positioner>
			</Combobox.Portal>
		</Combobox.Root>
	);
}

// The list under the search: rows in their shape while the first page loads; why it couldn't be
// loaded (said in its toast too); what an empty one says; then each result, and the next page's
// skeleton, asking for it as it scrolls near.
function Results<T>({
	results,
	more,
	foundOf,
	empty,
}: {
	results: Loaded<Pages<T>>;
	more: (from: string) => void;
	foundOf: (item: T) => Found;
	empty: string;
}) {
	if (results.state === "loading") return <RowsSkeleton />;
	if (results.state === "failed") return <Said text={results.error} />;
	if (results.data.items.length === 0) return <Said text={empty} />;
	return (
		<Combobox.List className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-1">
			{results.data.items.map((item, index) => (
				<Row key={foundOf(item).key} item={item} index={index} found={foundOf(item)} />
			))}
			<More next={results.data.next} onMore={more}>
				<RowsSkeleton />
			</More>
		</Combobox.List>
	);
}

// One result: its icon, its id and name, and its hint at its end, each in its own column so names
// line up; one that can't be picked is shown greyed.
function Row<T>({ item, index, found }: { item: T; index: number; found: Found }) {
	return (
		<Combobox.Item
			value={item}
			index={index}
			disabled={found.disabled === true}
			className="grid cursor-pointer grid-cols-[1rem_1fr_auto] items-center gap-2.5 rounded-sm px-2 py-1.5 outline-none select-none data-disabled:cursor-default data-disabled:opacity-60 data-highlighted:bg-hairline-soft"
		>
			<span className="flex size-4 items-center justify-center text-body">{found.icon}</span>
			<span className="flex min-w-0 items-center gap-2">
				<Id id={found.id} />
				<span dir="auto" className="truncate text-start text-body-sm text-ink">
					{found.label}
				</span>
			</span>
			<Hint hint={found.hint} />
		</Combobox.Item>
	);
}

// A result's id, in grey before its name, its digits lined up: "xhire#75"; nothing without one.
function Id({ id }: { id: string | undefined }) {
	if (id === undefined) return null;
	return <span className="shrink-0 text-body-sm text-mute tabular-nums">{id}</span>;
}

// The quiet words at a result's end; nothing without them.
function Hint({ hint }: { hint: string | undefined }) {
	if (hint === undefined) return <span />;
	return <span className="shrink-0 text-body-sm text-mute">{hint}</span>;
}

// A line of grey text under the search: nothing matches, or why nothing could be found.
function Said({ text }: { text: string }) {
	return <p className="px-3 py-2 text-body-sm text-mute">{text}</p>;
}

// Three rows in the shape of a result, while a page loads.
function RowsSkeleton() {
	return (
		<div className="flex flex-col gap-3 px-3 py-2.5">
			<Skeleton className="h-4 w-full" label="Searching" />
			<Skeleton className="h-4 w-5/6" />
			<Skeleton className="h-4 w-4/6" />
		</div>
	);
}

// The trigger, by its look, as Property's (property.tsx): a round icon button, or a sidebar line.
const triggerOf = cva(
	"cursor-pointer transition-colors hover:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link data-popup-open:bg-hairline-soft",
	{
		variants: {
			look: {
				bare: "inline-flex size-7 shrink-0 items-center justify-center rounded-full text-body",
				row: "flex h-8 w-full min-w-0 items-center gap-2 rounded-sm px-2 text-start text-body-sm text-ink",
			},
		},
	},
);

// Where the menu lines up with its trigger: under a header's button's end, under a line's start.
const ALIGN = { bare: "end", row: "start" } as const;

// DESIGN.md's floating surface, as Property's menu, wider for a result's name and hint. Its height
// is fixed (20rem), never the room left under the trigger: a menu that shrank to fit there
// showed a row and a half near the window's foot, and, never overflowing, never flipped. Fixed,
// it opens above the trigger when there's no room below (Base UI's collision avoidance), and
// keeps its size as the results load, its list scrolling within.
const popup =
	"flex h-80 w-[28rem] max-w-[var(--available-width)] flex-col overflow-hidden rounded-md border border-hairline bg-canvas-elevated text-body-md text-ink shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)] outline-none";
