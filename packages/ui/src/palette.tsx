import { Dialog as Base } from "@base-ui/react/dialog";
import { ArrowDown, ArrowRight, ArrowUp, CornerDownLeft, Search } from "lucide-react";
import { type ReactNode, useEffect, useId, useRef, useState } from "react";

import { Keycap } from "@/keycap";

// One thing the palette offers: what it is (`title`), where it belongs, after a dash (`detail`:
// "Ideas — Content"), and its 16px icon.
export type PaletteItem = { id: string; title: string; detail: string | null; icon: ReactNode };

// The palette's groups, each under its name, in order: "Recents", "Pages".
export type PaletteSection = { title: string; items: readonly PaletteItem[] };

// What Tab does with what is typed, named at the palette's foot: "Ask Xsocial".
export type PaletteAsk = { label: string; onAsk: () => void };

// A command palette, Cloudflare's spotlight in DESIGN.md's tokens: a card high on the window over
// the full scrim, the search on its top line with Esc at its end, what it offers under it by
// group, and at its foot the keys that work it. The caller holds what is typed (`query`) and
// what it offers for it (`sections`), so it can search anything, as it likes, and hears which
// was picked (`onPick`).
//
//   ┌──────────────────────────────────────────────────────────────┐
//   │ 🔍 Search pages, leads, ideas…                         [Esc] │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Recents                                                      │
//   │ ▢ Ideas — Content                                         →  │ ← highlighted
//   │ ▢ Leads                                                      │
//   │ Pages                                                        │
//   │ ▢ To review — Activity                                       │
//   ├──────────────────────────────────────────────────────────────┤
//   │ [↑] [↓] to navigate  [↵] to select        Ask Xsocial [Tab]  │
//   └──────────────────────────────────────────────────────────────┘
//
// ↑ and ↓ move the highlight through every group (past the last, back to the first), as the
// pointer does over a row; ↵ picks the highlighted one, as a click does; Tab hands what is typed
// to `ask`; Esc, or a press outside, closes it. The first is highlighted as what it offers
// changes. A combobox to screen readers, its options read as they are highlighted.
export function Palette({
	open,
	onOpenChange,
	query,
	onQuery,
	placeholder,
	sections,
	onPick,
	ask,
	empty,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	query: string;
	onQuery: (query: string) => void;
	placeholder: string;
	sections: readonly PaletteSection[];
	onPick: (item: PaletteItem) => void;
	ask: PaletteAsk | null;
	// What it says when it offers nothing for what is typed.
	empty: string;
}) {
	const input = useRef<HTMLInputElement>(null);
	return (
		<Base.Root open={open} onOpenChange={onOpenChange}>
			<Base.Portal>
				<Base.Backdrop className="fixed inset-0 z-40 bg-scrim" />
				<Base.Popup
					initialFocus={input}
					aria-label={placeholder}
					className="fixed top-[12vh] left-1/2 z-50 flex max-h-[76vh] w-[min(40rem,calc(100vw-2rem))] -translate-x-1/2 flex-col overflow-hidden rounded-lg border border-hairline bg-canvas-elevated shadow-[0_2px_2px_rgba(0,0,0,0.04),0_16px_32px_-8px_rgba(0,0,0,0.16)]"
				>
					<Body
						input={input}
						query={query}
						onQuery={onQuery}
						placeholder={placeholder}
						sections={sections}
						onPick={onPick}
						ask={ask}
						empty={empty}
					/>
				</Base.Popup>
			</Base.Portal>
		</Base.Root>
	);
}

// The palette open: the search, what it offers, and its foot. Mounted only while it is open, so
// the highlight starts afresh on the first each time.
function Body({
	input,
	query,
	onQuery,
	placeholder,
	sections,
	onPick,
	ask,
	empty,
}: {
	input: React.RefObject<HTMLInputElement | null>;
	query: string;
	onQuery: (query: string) => void;
	placeholder: string;
	sections: readonly PaletteSection[];
	onPick: (item: PaletteItem) => void;
	ask: PaletteAsk | null;
	empty: string;
}) {
	const list = useId();
	const items = sections.flatMap((section) => section.items);
	const [wanted, setWanted] = useState<string | null>(null);
	// The highlighted one: the one last moved to, while it is still offered; else the first.
	const highlighted = items.find((item) => item.id === wanted) ?? items.at(0) ?? null;
	const optionId = (item: PaletteItem) => `${list}-${item.id}`;

	// The highlighted row kept in sight as ↑ and ↓ move it past the list's edge.
	useEffect(() => {
		if (highlighted === null) return;
		document.getElementById(`${list}-${highlighted.id}`)?.scrollIntoView({ block: "nearest" });
	}, [highlighted, list]);

	function keys(event: React.KeyboardEvent<HTMLInputElement>) {
		const step = STEPS.get(event.key);
		if (step !== undefined) {
			event.preventDefault();
			const at = highlighted === null ? 0 : items.indexOf(highlighted);
			setWanted(items.at(stepped(at, items.length, step))?.id ?? null);
			return;
		}
		if (event.key === "Enter" && highlighted !== null) {
			event.preventDefault();
			onPick(highlighted);
			return;
		}
		if (event.key === "Tab" && !event.shiftKey && ask !== null) {
			event.preventDefault();
			ask.onAsk();
		}
	}

	return (
		<>
			<label className="flex h-12 shrink-0 items-center gap-3 border-hairline border-b px-5">
				<Search aria-hidden="true" className="size-5 shrink-0 text-mute" />
				<input
					ref={input}
					value={query}
					onChange={(event) => onQuery(event.target.value)}
					onKeyDown={keys}
					placeholder={placeholder}
					role="combobox"
					aria-expanded="true"
					aria-controls={list}
					aria-activedescendant={highlighted === null ? undefined : optionId(highlighted)}
					aria-autocomplete="list"
					className="min-w-0 flex-1 bg-transparent text-body-lg text-ink placeholder:text-faint focus-visible:outline-none"
				/>
				<Keycap>Esc</Keycap>
			</label>
			<Offered
				list={list}
				sections={sections}
				highlighted={highlighted}
				onHighlight={(item) => setWanted(item.id)}
				onPick={onPick}
				empty={empty}
				query={query}
			/>
			<Foot ask={ask} />
		</>
	);
}

// How far each key moves the highlight.
const STEPS = new Map([
	["ArrowDown", 1],
	["ArrowUp", -1],
]);

// Where the highlight goes from `at` in a list `count` long, `step` on: past the last, back to
// the first; before the first, on to the last; nowhere in an empty list (0).
//
// | at | count | step | to |
// | -- | ----- | ---- | -- |
// | 0  | 5     | 1    | 1  |
// | 4  | 5     | 1    | 0  |
// | 0  | 5     | -1   | 4  |
// | 0  | 0     | 1    | 0  |
export function stepped(at: number, count: number, step: number): number {
	if (count === 0) return 0;
	return (((at + step) % count) + count) % count;
}

// What it offers, by group, at most 22rem tall (about eight 36px rows with their groups' names;
// half the window, when that is less), scrolling past it; or why there is nothing.
function Offered({
	list,
	sections,
	highlighted,
	onHighlight,
	onPick,
	empty,
	query,
}: {
	list: string;
	sections: readonly PaletteSection[];
	highlighted: PaletteItem | null;
	onHighlight: (item: PaletteItem) => void;
	onPick: (item: PaletteItem) => void;
	empty: string;
	query: string;
}) {
	const shown = sections.filter((section) => section.items.length > 0);
	if (shown.length === 0) {
		return (
			<p id={list} className="px-5 py-10 text-center text-body-sm text-mute">
				{empty} “{query.trim()}”
			</p>
		);
	}
	return (
		<div id={list} role="listbox" className="max-h-[min(22rem,50vh)] min-h-0 overflow-y-auto p-2">
			{shown.map((section) => (
				<Section
					key={section.title}
					list={list}
					section={section}
					highlighted={highlighted}
					onHighlight={onHighlight}
					onPick={onPick}
				/>
			))}
		</div>
	);
}

// A group: its name in the muted grey, then its rows.
function Section({
	list,
	section,
	highlighted,
	onHighlight,
	onPick,
}: {
	list: string;
	section: PaletteSection;
	highlighted: PaletteItem | null;
	onHighlight: (item: PaletteItem) => void;
	onPick: (item: PaletteItem) => void;
}) {
	const heading = `${list}-${section.title}`;
	return (
		// biome-ignore lint/a11y/useSemanticElements: a listbox's group of options, which a <fieldset> (for form controls) is not.
		<div role="group" aria-labelledby={heading} className="flex flex-col">
			<p id={heading} className="px-3 pt-3 pb-1.5 text-label-sm text-mute">
				{section.title}
			</p>
			{section.items.map((item) => (
				<Row
					key={item.id}
					id={`${list}-${item.id}`}
					item={item}
					highlighted={item.id === highlighted?.id}
					onHighlight={() => onHighlight(item)}
					onPick={() => onPick(item)}
				/>
			))}
		</div>
	);
}

// A row: its icon, its title in ink, and where it belongs after a dash in the muted grey; the
// highlighted one on the soft grey, an arrow at its end.
//
//   ▢ Ideas — Content                                            →
function Row({
	id,
	item,
	highlighted,
	onHighlight,
	onPick,
}: {
	id: string;
	item: PaletteItem;
	highlighted: boolean;
	onHighlight: () => void;
	onPick: () => void;
}) {
	const fill = highlighted ? "bg-hairline-soft" : "";
	return (
		<div
			id={id}
			role="option"
			aria-selected={highlighted}
			tabIndex={-1}
			onPointerMove={onHighlight}
			onClick={onPick}
			onKeyDown={() => {}}
			className={`flex h-9 shrink-0 cursor-pointer items-center gap-3 rounded-sm px-3 text-mute ${fill}`}
		>
			<span aria-hidden="true" className="flex size-4 shrink-0 items-center justify-center">
				{item.icon}
			</span>
			<span className="min-w-0 flex-1 truncate text-body-md">
				<span className="text-ink">{item.title}</span>
				<Detail detail={item.detail} />
			</span>
			<Arrow shown={highlighted} />
		</div>
	);
}

function Detail({ detail }: { detail: string | null }) {
	if (detail === null) return null;
	return <span className="text-mute"> — {detail}</span>;
}

function Arrow({ shown }: { shown: boolean }) {
	if (!shown) return null;
	return <ArrowRight aria-hidden="true" className="size-4 shrink-0 text-mute" />;
}

// The keys that work it, on the canvas under the card, as Cloudflare's: ↑ ↓ to navigate, ↵ to
// select; and at its end Tab and what it does with what is typed, when it does something.
function Foot({ ask }: { ask: PaletteAsk | null }) {
	return (
		<div className="flex h-11 shrink-0 items-center gap-4 border-hairline border-t bg-canvas px-5 text-body-sm text-mute">
			<span className="flex items-center gap-1.5">
				<Keycap>
					<ArrowUp aria-hidden="true" className="size-3" />
				</Keycap>
				<Keycap>
					<ArrowDown aria-hidden="true" className="size-3" />
				</Keycap>
				to navigate
			</span>
			<span className="flex items-center gap-1.5">
				<Keycap>
					<CornerDownLeft aria-hidden="true" className="size-3" />
				</Keycap>
				to select
			</span>
			<AskKey ask={ask} />
		</div>
	);
}

function AskKey({ ask }: { ask: PaletteAsk | null }) {
	if (ask === null) return null;
	return (
		<span className="ms-auto flex items-center gap-1.5">
			{ask.label}
			<Keycap>Tab</Keycap>
		</span>
	);
}
