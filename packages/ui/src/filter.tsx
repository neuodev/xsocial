import { Menu as Base } from "@base-ui/react/menu";
import { Check, ListFilter, Plus, X } from "lucide-react";
import {
	type KeyboardEvent,
	type ReactNode,
	type RefObject,
	useEffect,
	useRef,
	useState,
} from "react";

import { iconButton } from "@/button";
import { Keycap } from "@/keycap";
import { useLatest } from "@/latest";
import { Tooltip } from "@/tooltip";

// One way a list is narrowed (a tier, a level, a kind): its name and icon, its choices with their
// counts, the one chosen, the one meaning "not narrowed" (`all`), and what picking another does.
export type FilterGroup = {
	label: string;
	icon: ReactNode;
	options: readonly FilterOption[];
	value: string;
	all: string;
	onChange: (value: string) => void;
};

export type FilterOption = { value: string; label: string; count: number | null };

// Linear's filter button, at the end of the toolbar under the panel's bar: a round icon button,
// filled while a filter is applied, opening (pressed, or F anywhere outside a field) a menu with
// "Add Filter…" at its top and every filter under it, each with its icon, opening its choices
// beside it, their counts, the one chosen ticked in its box (`Option`); and "Clear filters" once
// any is applied. Typed into "Add Filter…", the menu lists every choice whose name or filter's
// holds what is typed, as "Status: Active", Enter picking the first.
//
//                       (≡)
//   ┌────────────────────────────┐
//   │ Add Filter…             [F] │
//   │ ────────────────────────── │
//   │ ◔ Status      Active    ▸  │ ┌──────────────────┐
//   │ ▥ Importance            ▸  │ │     Any status 277│
//   │ ◉ Assignee              ▸  │ │ [✓] Active     109│
//   │ ────────────────────────── │ └──────────────────┘
//   │ Clear filters              │
//   └────────────────────────────┘
//
// What is applied shows apart, in Linear's filter bar (`FilterBar`), whose `+` opens the same
// menu (`look` "add": a small ghost +, opening under its start, which F leaves alone so one key
// never opens two menus). Base UI's Menu runs the behaviour: keyboard, focus, submenus,
// positioning, closing on a pick or a click outside.
export function FilterMenu({
	groups,
	look = "button",
}: {
	groups: readonly FilterGroup[];
	look?: "button" | "add";
}) {
	const [open, setOpen] = useState(false);
	const [typed, setTyped] = useState("");
	const field = useRef<HTMLInputElement>(null);
	const narrowed = groups.some((group) => group.value !== group.all);
	useFilterKey(look === "button", () => setOpen(true));

	// Opened, the menu starts afresh, nothing typed; once in place, its field takes the focus.
	function change(next: boolean) {
		setOpen(next);
		if (!next) setTyped("");
	}

	return (
		<Base.Root
			open={open}
			onOpenChange={change}
			onOpenChangeComplete={() => field.current?.focus()}
		>
			<Trigger look={look} narrowed={narrowed} />
			<Base.Portal>
				<Base.Positioner align={ALIGNS[look]} sideOffset={4} className="z-[70] outline-none">
					<Base.Popup className={`${popup} w-48`}>
						<Typed
							field={field}
							typed={typed}
							onType={setTyped}
							onPick={() => pickFirst(groups, typed, () => change(false))}
						/>
						<Rule />
						<Choices groups={groups} typed={typed} />
						<Clear groups={groups} shown={narrowed && typed === ""} />
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.Root>
	);
}

// The menu's trigger: the toolbar's round filter button, with its tooltip and F; or the filter
// bar's small ghost +.
function Trigger({ look, narrowed }: { look: "button" | "add"; narrowed: boolean }) {
	if (look === "add") {
		return (
			<Base.Trigger aria-label="Add a filter" className={iconButton({ size: "sm" })}>
				<Plus aria-hidden="true" />
			</Base.Trigger>
		);
	}
	return (
		<Tooltip label="Filter" keys={["F"]}>
			<Base.Trigger aria-label="Filter" className={triggerOf(narrowed)}>
				<ListFilter aria-hidden="true" />
			</Base.Trigger>
		</Tooltip>
	);
}

// Where the menu opens: under the toolbar's button, its end with the button's; under the bar's
// +, its start with the +'s.
const ALIGNS = { button: "end", add: "start" } as const;

// Linear's filter bar, under the toolbar while any filter is applied: a band of the group grey,
// rounded 12px, inset 8px from the panel's sides and 8px above what follows (a screen sets it
// off from what is above it, as Leads does from the panel's bar), holding each filter applied as Linear's
// segmented chip (its name, "is", its choice, and the ✕ undoing it), then the + adding another
// (the same menu, `FilterMenu`), and at its end "Clear", undoing them all. Nothing while none is.
//
//   ╭ [◔ Status │ is │ Active │ ✕] [◉ Assignee │ is │ omar@acme.com │ ✕]  +        Clear ╮
export function FilterBar({ groups }: { groups: readonly FilterGroup[] }) {
	const applied = groups.filter((group) => group.value !== group.all);
	if (applied.length === 0) return null;
	return (
		<div className="mx-2 mb-2 flex min-h-11 shrink-0 flex-wrap items-center gap-1.5 rounded-md bg-group px-2.5 py-1.5">
			{applied.map((group) => (
				<Applied key={group.label} group={group} />
			))}
			<FilterMenu groups={groups} look="add" />
			<button
				type="button"
				onClick={() => clearAll(groups)}
				className="ms-auto h-7 cursor-pointer rounded-full px-2.5 text-label-sm text-body transition-colors hover:bg-hairline-soft hover:text-ink"
			>
				Clear
			</button>
		</div>
	);
}

// One filter applied, Linear's segmented chip: its icon and name, "is", its choice, and the ✕,
// each a segment of one 24px chip rounded 6px, a hairline between them.
//
//   [◔ Status │ is │ Active │ ✕]
function Applied({ group }: { group: FilterGroup }) {
	const chosen = group.options.find((option) => option.value === group.value);
	if (chosen === undefined) return null;
	return (
		<span className="flex h-6 items-stretch divide-x divide-hairline overflow-hidden rounded-sm border border-hairline text-label-sm [&_svg]:size-3.5">
			<span className="flex items-center gap-1.5 px-2 text-ink">
				<span aria-hidden="true" className="flex text-mute">
					{group.icon}
				</span>
				{group.label}
			</span>
			<span className="flex items-center px-1.5 text-mute">is</span>
			<span dir="auto" className="flex max-w-56 items-center truncate px-2 text-ink">
				{chosen.label}
			</span>
			<button
				type="button"
				aria-label={`Remove the ${group.label} filter`}
				onClick={() => group.onChange(group.all)}
				className="flex cursor-pointer items-center px-1.5 text-mute transition-colors hover:bg-hairline-soft hover:text-ink"
			>
				<X aria-hidden="true" />
			</button>
		</span>
	);
}

// Every filter applied back to its `all`.
function clearAll(groups: readonly FilterGroup[]) {
	for (const group of groups) {
		if (group.value !== group.all) group.onChange(group.all);
	}
}

// Linear's line under a filtered list, centred: how many are hidden by the filters, and "Clear
// Filters ✕", undoing them all; nothing while none is hidden, or nothing is applied.
//
//                     2 leads hidden by filters   Clear Filters ✕
export function HiddenByFilters({
	hidden,
	groups,
}: {
	// What is hidden, counted and named: "2 leads", "1 lead"; null while none is, or unknown.
	hidden: string | null;
	groups: readonly FilterGroup[];
}) {
	if (hidden === null || groups.every((group) => group.value === group.all)) return null;
	return (
		<div className="flex items-center justify-center gap-3 py-6 text-label-sm">
			<span>
				<span className="text-ink">{hidden}</span>
				<span className="text-mute"> hidden by filters</span>
			</span>
			<button
				type="button"
				onClick={() => clearAll(groups)}
				className="flex cursor-pointer items-center gap-1 text-ink transition-colors hover:text-body [&_svg]:size-3.5"
			>
				Clear Filters
				<X aria-hidden="true" />
			</button>
		</div>
	);
}

// Calls `onKey` on F pressed alone, Linear's, while `on`, unless the focus is in a field (an
// input, a text area, rich text), where F is typed. Listened for while on; the latest `onKey` is
// the one called.
function useFilterKey(on: boolean, onKey: () => void) {
	const latest = useLatest(onKey);
	useEffect(() => {
		if (!on) return;
		function keys(event: globalThis.KeyboardEvent) {
			if (event.key.toLowerCase() !== "f" || hasModifier(event) || inField(event.target)) return;
			event.preventDefault();
			latest.current();
		}
		window.addEventListener("keydown", keys);
		return () => window.removeEventListener("keydown", keys);
	}, [on, latest]);
}

function hasModifier(event: globalThis.KeyboardEvent): boolean {
	return event.metaKey || event.ctrlKey || event.altKey || event.shiftKey;
}

// Whether a key goes to something typed in: an input, a text area, or rich text.
function inField(target: EventTarget | null): boolean {
	if (!(target instanceof HTMLElement)) return false;
	return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}

// The filter button: a round icon button edged with the hairline, the icon button's 28px around
// its 14px icon, filled with the hairline grey while a filter is applied, and with the soft grey
// while open.
function triggerOf(narrowed: boolean): string {
	const fill = narrowed ? "bg-hairline text-ink" : "";
	return iconButton({ tone: "outline", className: `data-popup-open:bg-hairline-soft ${fill}` });
}

// DESIGN.md's menu (§7): the popover surface, its edge, rounded 12px, the menu's lift, 13px text
// in the menu's body grey, opening as Linear's does; 192px wide, Linear's filter menu's, and at
// least so for a filter's choices (an email is wider). Its sections (`Section`) hold the rows,
// full-width rules between them.
const popup =
	"menu-pop flex flex-col overflow-hidden rounded-md border border-popover-edge bg-popover text-fg-secondary text-ui shadow-menu outline-none";

// A section's rows, inset 6px from the menu's edges (DESIGN.md: the highlight inset 6px).
function Section({ children }: { children: ReactNode }) {
	return <div className="flex flex-col p-1.5">{children}</div>;
}

// A row, DESIGN.md's menu item: 32px, 14px from the menu's edge before (its section's 6px and its
// own 8px) and 18px after (6px and 12px), a 14px icon in the tertiary grey 10px before its 13px
// label; highlighted in the menu's grey, rounded 8px.
const row =
	"flex h-8 cursor-pointer items-center gap-2.5 rounded-card ps-2 pe-3 outline-none select-none data-highlighted:bg-menu-highlight data-highlighted:text-fg-primary data-popup-open:bg-menu-highlight [&_svg]:size-3.5 [&_svg]:shrink-0";

// "Add Filter…", with its F: what is typed narrows the menu to the choices holding it. Its keys
// stay its own, so typing never jumps the menu's highlight; ↓ moves into the list, Enter picks
// the first choice found, Escape closes the menu.
function Typed({
	field,
	typed,
	onType,
	onPick,
}: {
	field: RefObject<HTMLInputElement | null>;
	typed: string;
	onType: (typed: string) => void;
	onPick: () => void;
}) {
	function keys(event: KeyboardEvent<HTMLInputElement>) {
		if (event.key === "Enter") return onPick();
		if (!["ArrowDown", "ArrowUp", "Escape", "Tab"].includes(event.key)) event.stopPropagation();
	}
	return (
		<div className="flex h-9 items-center gap-2 ps-3.5 pe-3">
			<input
				ref={field}
				aria-label="Add filter"
				autoComplete="off"
				value={typed}
				placeholder="Add Filter…"
				onChange={(event) => onType(event.currentTarget.value)}
				onKeyDown={keys}
				className="min-w-0 flex-1 bg-transparent text-fg-primary text-ui caret-accent placeholder:text-fg-tertiary focus:outline-none"
			/>
			<Keycap>F</Keycap>
		</div>
	);
}

// The menu's list: every filter, each opening its choices; or, with something typed, the choices
// found.
function Choices({ groups, typed }: { groups: readonly FilterGroup[]; typed: string }) {
	if (typed.trim() !== "") return <Found groups={groups} typed={typed} />;
	return (
		<Section>
			{groups.map((group) => (
				<Filter key={group.label} group={group} />
			))}
		</Section>
	);
}

// One filter's row, Linear's: its icon, its name, the choice applied in grey, and the small
// filled caret; pressed or hovered, its choices open beside it.
function Filter({ group }: { group: FilterGroup }) {
	// Base UI hands back the picked value untyped; it is always one of the options' own.
	function pick(picked: unknown) {
		const option = group.options.find((each) => each.value === picked);
		if (option !== undefined && option.value !== group.value) group.onChange(option.value);
	}
	return (
		<Base.SubmenuRoot>
			<Base.SubmenuTrigger className={row}>
				<span aria-hidden="true" className="text-fg-tertiary">
					{group.icon}
				</span>
				<span className="flex-1 truncate">{group.label}</span>
				<span className="truncate text-fg-tertiary">{appliedLabel(group)}</span>
				<Caret />
			</Base.SubmenuTrigger>
			<Base.Portal>
				<Base.Positioner
					side="inline-end"
					align="start"
					sideOffset={4}
					className="z-[70] outline-none"
				>
					<Base.Popup className={`${popup} min-w-48`}>
						<Section>
							<Base.RadioGroup value={group.value} onValueChange={pick}>
								{group.options.map((option) => (
									<Option key={option.value} option={option} />
								))}
							</Base.RadioGroup>
						</Section>
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.SubmenuRoot>
	);
}

// Linear's submenu caret: a small filled triangle pointing at where the choices open, 6px wide,
// in the tertiary grey.
function Caret() {
	return (
		<svg
			aria-hidden="true"
			viewBox="0 0 6 8"
			className="size-2! fill-current text-fg-tertiary rtl:-scale-x-100"
		>
			<path d="M0 0 6 4 0 8Z" />
		</svg>
	);
}

// The name of the choice applied in a filter; none while it is not narrowed.
//
//   Tier at "active" → "Active"; Tier at its `all` → ""
function appliedLabel(group: FilterGroup): string {
	if (group.value === group.all) return "";
	const chosen = group.options.find((option) => option.value === group.value);
	if (chosen === undefined) return "";
	return chosen.label;
}

// One choice, Linear's filter row: DESIGN.md's checkbox at its start (§7: 14px, rounded 3px, a
// 1px edge in the checkbox grey), then its name and its count. The one chosen has its box filled
// with the accent and a white check; another's box shows only while the row is highlighted, so
// the column stays quiet and names line up whether or not one shows.
//
//   [✓] Fresh        3       ← chosen
//   [ ] Active     109       ← highlighted
//       Quiet        0
function Option({ option }: { option: FilterOption }) {
	return (
		<Base.RadioItem value={option.value} closeOnClick className={`group ${row}`}>
			<span className={box}>
				<Base.RadioItemIndicator className="flex">
					<Check aria-hidden="true" className="size-3!" strokeWidth={3} />
				</Base.RadioItemIndicator>
			</span>
			<span dir="auto" className="flex-1 truncate text-start">
				{option.label}
			</span>
			<span className="text-fg-tertiary tabular-nums">{countOf(option.count)}</span>
		</Base.RadioItem>
	);
}

// The option's box: hidden, but shown while its row is highlighted, and filled with the accent,
// a white check in it, while it is the one chosen (Base UI marks the row `data-checked`).
const box =
	"flex size-3.5 shrink-0 items-center justify-center rounded-code border border-check-edge text-on-accent opacity-0 transition-opacity duration-150 group-data-checked:border-accent group-data-checked:bg-accent group-data-checked:opacity-100 group-data-highlighted:opacity-100";

// A choice's count as its row shows it: "1,332"; nothing while counting, or for a choice that
// counts nothing.
function countOf(count: number | null): string {
	if (count === null) return "";
	return count.toLocaleString();
}

// A choice found by what was typed, with its filter.
type Hit = { group: FilterGroup; option: FilterOption };

// The choices whose name, or whose filter's, holds every word typed, whatever their case, in the
// filters' order; "Every …" choices left out, as picking one only undoes a filter.
//
//   "act" → Tier: Active; "tier" → Tier: Fresh, Tier: Active, …; "zzz" → none
function hitsOf(groups: readonly FilterGroup[], typed: string): Hit[] {
	const words = typed
		.toLowerCase()
		.split(/\s+/)
		.filter((word) => word !== "");
	return groups.flatMap((group) =>
		group.options
			.filter((option) => option.value !== group.all)
			.filter((option) => {
				const text = `${group.label} ${option.label}`.toLowerCase();
				return words.every((word) => text.includes(word));
			})
			.map((option) => ({ group, option })),
	);
}

// The choices found, each a row naming its filter and itself, its count after; "No filters
// found" when none is.
function Found({ groups, typed }: { groups: readonly FilterGroup[]; typed: string }) {
	const hits = hitsOf(groups, typed);
	if (hits.length === 0) {
		return (
			<Section>
				<p className="flex h-8 items-center ps-2 text-fg-tertiary">No filters found</p>
			</Section>
		);
	}
	return (
		<Section>
			{hits.map((hit) => (
				<Base.Item
					key={`${hit.group.label}:${hit.option.value}`}
					onClick={() => hit.group.onChange(hit.option.value)}
					className={row}
				>
					<span aria-hidden="true" className="text-fg-tertiary">
						{hit.group.icon}
					</span>
					<span className="flex-1 truncate">
						<span className="text-fg-tertiary">{hit.group.label}: </span>
						{hit.option.label}
					</span>
					<span className="text-fg-tertiary tabular-nums">{countOf(hit.option.count)}</span>
				</Base.Item>
			))}
		</Section>
	);
}

// Enter in "Add Filter…": picks the first choice found, then closes the menu; nothing while none
// is found, or nothing is typed.
function pickFirst(groups: readonly FilterGroup[], typed: string, close: () => void) {
	if (typed.trim() === "") return;
	const first = hitsOf(groups, typed).at(0);
	if (first === undefined) return;
	first.group.onChange(first.option.value);
	close();
}

// "Clear filters", under a hairline, once any filter is applied: every one back to `all`.
function Clear({ groups, shown }: { groups: readonly FilterGroup[]; shown: boolean }) {
	if (!shown) return null;
	return (
		<>
			<Rule />
			<Section>
				<Base.Item onClick={() => clearAll(groups)} className={row}>
					Clear filters
				</Base.Item>
			</Section>
		</>
	);
}

// The rule between the menu's sections, Linear's: edge to edge, in DESIGN.md's menu separator
// (§2 Borders: popover separator).
function Rule() {
	return <Base.Separator className="h-px shrink-0 bg-separator" />;
}
