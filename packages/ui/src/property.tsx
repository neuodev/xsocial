import { Combobox } from "@base-ui/react/combobox";
import { cva } from "class-variance-authority";
import { Check, Plus } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useState } from "react";

/**
 * One thing a property can be, as its menu lists it: a status, a priority, a member, a label,
 * each with its icon (a status's circle, a priority's bars, a member's initials).
 */
export type Choice = { value: string; label: string; icon?: ReactNode };

/**
 * How its trigger looks:
 *
 *   chip   (◔ In progress)    a hairline pill holding the icon and the name, in a row of
 *                              properties (the new issue's dialog, a project's page)
 *   bare   ◔                  the icon alone, in a list's row, where the row says the rest
 *   row    ◔ In progress      the icon and the name across its column, a wash on hover, in a
 *                              page's properties sidebar (an issue's page), Linear's
 */
export type PropertyLook = "chip" | "bare" | "row";

/** What `Property` and `PropertySet` take alike. */
type Shared = {
	/** What it can be, in the menu's order. */
	choices: readonly Choice[];
	/** What it is, for screen readers and the trigger's tooltip: "Status", "Assignee". */
	"aria-label": string;
	/** The search's words, Linear's: "Change status…", "Assign to…". */
	placeholder: string;
	/** What the trigger shows: the chosen one's icon and name, or the icon alone (`bare`). */
	trigger: ReactNode;
	/** How the trigger looks (`PropertyLook`). */
	look: PropertyLook;
	/**
	 * Offers to create what is typed when no choice is named so ("Create “Design”"), and is
	 * handed its name; nothing offered without it.
	 */
	create?: (name: string) => void;
	/**
	 * Told what is typed in the search as it changes, and "" as the menu closes, for choices too
	 * many to list at once, fetched by it: a lead's companies, searched among all the org follows.
	 */
	onQuery?: (query: string) => void;
};

/**
 * Linear's property menus, for one thing about an item: its status, its priority, who has it,
 * its labels. A trigger that opens a floating list with a search at its top, each choice with its
 * icon, the chosen ones checked at the end:
 *
 *   (◔ In progress)
 *   ┌──────────────────────────────┐
 *   │ Change status…               │   ← type to filter; ↑↓ and Enter pick
 *   │ ◌  Backlog                   │
 *   │ ○  Todo                      │
 *   │ ◔  In progress            ✓  │
 *   │ + Create “Blocked”           │   ← with `create`, once what is typed names no choice
 *   └──────────────────────────────┘
 *
 * `Property` picks one, and closes; `PropertySet` picks any number (labels), staying open for the
 * next. A click on the trigger stays on it: a row it sits in doesn't open as well. Base UI's
 * Combobox runs the behaviour: keyboard, focus, filtering as you type, positioning.
 */
export function Property({
	value,
	onChange,
	...shared
}: Shared & {
	/** The chosen one's value. */
	value: string;
	/** Handed the value picked, when it differs. */
	onChange: (value: string) => void;
}) {
	const [query, setQuery] = useSearch(shared.onQuery);
	const chosen = shared.choices.find((choice) => choice.value === value) ?? null;
	return (
		<Combobox.Root
			items={shared.choices}
			value={chosen}
			onValueChange={(picked: Choice | null) => {
				if (picked !== null && picked.value !== value) onChange(picked.value);
			}}
			inputValue={query}
			onInputValueChange={setQuery}
			onOpenChange={(open) => {
				if (!open) setQuery("");
			}}
			itemToStringLabel={(choice: Choice) => choice.label}
			isItemEqualToValue={(item: Choice, other: Choice) => item.value === other.value}
		>
			<Menu shared={shared} query={query} onCreated={() => setQuery("")} />
		</Combobox.Root>
	);
}

/** `Property` picking any number of choices (labels, a lead's companies); see `Property`. */
export function PropertySet({
	values,
	onChange,
	...shared
}: Shared & {
	/** The chosen ones' values. */
	values: readonly string[];
	/** Handed every value chosen after each pick. */
	onChange: (values: string[]) => void;
}) {
	const [query, setQuery] = useSearch(shared.onQuery);
	const chosen = shared.choices.filter((choice) => values.includes(choice.value));
	return (
		<Combobox.Root
			multiple
			items={shared.choices}
			value={chosen}
			onValueChange={(picked: Choice[]) => onChange(picked.map((choice) => choice.value))}
			inputValue={query}
			onInputValueChange={setQuery}
			onOpenChange={(open) => {
				if (!open) setQuery("");
			}}
			itemToStringLabel={(choice: Choice) => choice.label}
			isItemEqualToValue={(item: Choice, other: Choice) => item.value === other.value}
		>
			<Menu shared={shared} query={query} onCreated={() => setQuery("")} />
		</Combobox.Root>
	);
}

/** What is typed in the search, and setting it, telling `onQuery` each change. */
function useSearch(onQuery: ((query: string) => void) | undefined) {
	const [query, setQuery] = useState("");

	/** Keeps what is typed, and tells it to whoever fetches the choices. */
	function type(next: string) {
		setQuery(next);
		onQuery?.(next);
	}

	return [query, type] as const;
}

/** The trigger and the list, the same for one choice or many. */
function Menu({
	shared,
	query,
	onCreated,
}: {
	shared: Shared;
	query: string;
	onCreated: () => void;
}) {
	const name = creatable(shared.choices, query, shared.create !== undefined);

	/** Creates what is typed, then empties the search. */
	function create() {
		if (name === null || shared.create === undefined) return;
		shared.create(name);
		onCreated();
	}

	return (
		<>
			<Combobox.Trigger
				aria-label={shared["aria-label"]}
				onClick={(event) => event.stopPropagation()}
				className={trigger({ look: shared.look })}
			>
				{shared.trigger}
			</Combobox.Trigger>
			<Combobox.Portal>
				<Combobox.Positioner align="start" sideOffset={4} className="z-[70]">
					<Combobox.Popup onClick={(event) => event.stopPropagation()} className={popup}>
						<Search placeholder={shared.placeholder} name={name} onCreate={create} />
						<Combobox.Empty className="px-3 py-2 text-body-sm text-mute empty:hidden">
							<Nothing creatable={name !== null} />
						</Combobox.Empty>
						<Combobox.List className={list}>
							{(choice: Choice) => <ChoiceItem key={choice.value} choice={choice} />}
						</Combobox.List>
						<CreateRow name={name} onCreate={create} />
					</Combobox.Popup>
				</Combobox.Positioner>
			</Combobox.Portal>
		</>
	);
}

/** The trigger's classes, by its look. */
const trigger = cva(
	"inline-flex shrink-0 cursor-pointer items-center transition-colors hover:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link data-popup-open:bg-hairline-soft",
	{
		variants: {
			look: {
				chip: "h-7 max-w-56 gap-1.5 rounded-full border border-hairline bg-canvas-elevated px-2.5 text-body-sm text-ink",
				bare: "size-7 justify-center rounded-full text-body",
				row: "h-8 w-full min-w-0 gap-2 rounded-sm px-2 text-start text-body-sm text-ink",
			},
		},
	},
);

/**
 * DESIGN.md's menu (§7): the popover surface, a 0.5px edge, rounded 12px, the menu's lift, 13px
 * text, opening as menus do (styles.css, `.menu-pop`: in over 150ms, out at once).
 */
const popup =
	"menu-pop flex max-h-[min(22rem,var(--available-height))] w-60 flex-col overflow-hidden rounded-md border-half border-popover-edge bg-popover text-ui text-ink shadow-menu outline-none";

/** The choices' list, scrolling within the menu. */
const list = "overflow-y-auto overscroll-contain p-1 empty:hidden";

/** The icon, the name, and the check at the end, each in its own column so names line up. */
const item =
	"grid cursor-pointer grid-cols-[1rem_1fr_1rem] items-center gap-2.5 rounded-sm px-2 py-1.5 outline-none select-none data-highlighted:bg-hairline-soft";

/** The search at the list's top. Enter with nothing matching creates what was typed, when it can. */
function Search({
	placeholder,
	name,
	onCreate,
}: {
	placeholder: string;
	name: string | null;
	onCreate: () => void;
}) {
	/** Enter creates what is typed, when it names no choice and creating is offered. */
	function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
		if (event.key !== "Enter" || name === null) return;
		event.preventDefault();
		onCreate();
	}

	return (
		<Combobox.Input
			placeholder={placeholder}
			aria-label={placeholder}
			onKeyDown={onKeyDown}
			className="h-10 border-hairline border-b bg-transparent px-3 text-body-md text-ink outline-none placeholder:text-faint"
		/>
	);
}

/** One choice: its icon, its name, and a check when chosen. */
function ChoiceItem({ choice }: { choice: Choice }) {
	return (
		<Combobox.Item value={choice} className={item}>
			<span className="flex size-4 items-center justify-center text-body">{choice.icon}</span>
			<span dir="auto" className="truncate text-start">
				{choice.label}
			</span>
			<Combobox.ItemIndicator>
				<Check className="size-4 text-ink" aria-hidden />
			</Combobox.ItemIndicator>
		</Combobox.Item>
	);
}

/** "Create “Design”", once what is typed names no choice and creating is offered. */
function CreateRow({ name, onCreate }: { name: string | null; onCreate: () => void }) {
	if (name === null) return null;
	return (
		<div className="border-hairline border-t p-1">
			<button
				type="button"
				onClick={onCreate}
				className="grid w-full cursor-pointer grid-cols-[1rem_1fr] items-center gap-2.5 rounded-sm px-2 py-1.5 text-start text-body hover:bg-hairline-soft"
			>
				<Plus className="size-4" aria-hidden />
				<span dir="auto" className="truncate">
					Create “{name}”
				</span>
			</button>
		</div>
	);
}

/**
 * What an empty list says: nothing matches, unless what is typed can be created (the row below
 * says so then).
 */
function Nothing({ creatable }: { creatable: boolean }) {
	if (creatable) return null;
	return "Nothing matches.";
}

/**
 * What typing `query` would create: its words, trimmed, when creating is offered and no choice is
 * named so whatever its case; null otherwise.
 *
 * | query        | choices        | offered | creatable |
 * | ------------ | -------------- | ------- | --------- |
 * | " Design "   | Bug            | yes     | "Design"  |
 * | "bug"        | Bug            | yes     | null      |
 * | "  "         | Bug            | yes     | null      |
 * | "Design"     | Bug            | no      | null      |
 */
export function creatable(
	choices: readonly Choice[],
	query: string,
	offered: boolean,
): string | null {
	const name = query.trim();
	if (!offered || name === "") return null;
	const taken = choices.some((choice) => choice.label.toLowerCase() === name.toLowerCase());
	if (taken) return null;
	return name;
}
