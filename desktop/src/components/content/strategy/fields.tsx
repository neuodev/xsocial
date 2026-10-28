import { type Format, IconButton, Menu, type MenuAction, Select, TextEditor } from "@xsocial/ui";
import { Plus, X } from "lucide-react";
import { createContext, Fragment, type ReactNode, useContext, useState } from "react";

import { numberText, textOf, typed, wholeOf, withWord } from "@/components/content/strategy/form";

// The fields a strategy is edited with, Linear-style: no boxes. A section is a heading over its
// properties; a property is a row, its name small and grey on the left and its value on the
// right, edited where it shows, a soft fill on hover; a list's items are rows, × on hover.
//
//   Positioning
//   Who it's for, what they'd use instead, and what only you do.
//   One-liner      Payroll for teams of 5–200 in Egypt and the Gulf.
//   Category       payroll software
//   Alternatives   spreadsheets · free, until the first fine              ×
//                  + Add an alternative
//
// Each reads whether the strategy shown is the user's to edit (`Editing`): one that is not shows
// its values as text, with nothing to add or remove.

// Whether the strategy shown may be edited: the user's own, or the org's for one of its admins.
export const Editing = createContext(true);

function useEditing(): boolean {
	return useContext(Editing);
}

// Whether a property sits inside a list's item, where its name takes a narrower column.
const Nested = createContext(false);

// Whether a text heads a list's item (an audience's or a pillar's name), outside any property:
// its words then line up with the property names under it, its 8px of padding and its hover
// fill reaching out left of them (`-ms-2`) instead.
//
//   │ In-house tech recruiters      heading the item
//   │ Roles      (CTO) (VP Eng)
const Heading = createContext(false);

// A text's start: pulled 8px left when it heads an item, so its words, not its fill, line up.
function headingEdge(heading: boolean): string {
	if (heading) return "-ms-2";
	return "";
}

// A part of the strategy: its heading, a line of what it is for, and its properties, a hairline
// above it parting it from the one before.
export function Section({
	title,
	help,
	children,
}: {
	title: string;
	help: string;
	children: ReactNode;
}) {
	return (
		<section className="flex flex-col gap-3 border-hairline border-t pt-6 first:border-t-0 first:pt-0">
			<div className="flex flex-col gap-0.5">
				<h3 className="text-label-sm text-ink">{title}</h3>
				<p className="text-body-sm text-mute">{help}</p>
			</div>
			<div className="flex flex-col gap-1">{children}</div>
		</section>
	);
}

// A property: its name on the left, small and grey, with a line of help under it when it needs
// one; its value on the right.
export function Field({
	name,
	help,
	children,
}: {
	name: string;
	help?: string;
	children: ReactNode;
}) {
	const nested = useContext(Nested);
	return (
		<div className={`grid items-start gap-3 ${columnsOf(nested)}`}>
			<div className="flex min-h-8 flex-col justify-center py-1">
				<span className="text-body-sm text-mute">{name}</span>
				<Help help={help} />
			</div>
			<Heading.Provider value={false}>
				<div className="flex min-w-0 flex-col gap-0.5">{children}</div>
			</Heading.Provider>
		</div>
	);
}

// A property's columns: its name's, then its value's; the name's narrower inside a list's item.
function columnsOf(nested: boolean): string {
	if (nested) return "grid-cols-[6.5rem_1fr]";
	return "grid-cols-[10rem_1fr]";
}

function Help({ help }: { help: string | undefined }) {
	if (help === undefined) return null;
	return <span className="text-body-sm text-faint">{help}</span>;
}

// The rich field each kind of text is edited in (editor/field.tsx): one line, or a post's lines
// and lists, still kept as plain text.
const FORMATS: Record<"one" | "many", Format> = { one: "line", many: "post" };

// A text that may be unset, edited where it shows: on one line, or growing with its lines.
// Read only, the text itself, or "Empty". Another member's typing in it (the strategy written
// live, live.ts) shows as they type, even while it is typed in here (`follows`).
export function Text({
	value,
	onChange,
	label,
	placeholder,
	lines = "one",
}: {
	value: string | null;
	onChange: (value: string | null) => void;
	label: string;
	placeholder: string;
	lines?: "one" | "many";
}) {
	const edge = headingEdge(useContext(Heading));
	if (!useEditing()) return <Shown text={value} />;
	return (
		<div
			className={`min-w-0 rounded-sm px-2 py-1.5 transition-colors focus-within:bg-hairline-soft hover:bg-hairline-soft ${edge}`}
		>
			<TextEditor
				value={textOf(value)}
				onChange={(text) => onChange(typed(text))}
				label={label}
				placeholder={placeholder}
				format={FORMATS[lines]}
				follows
			/>
		</div>
	);
}

// A text that must be there (a pillar's name, a trait), as `Text`, kept as typed.
export function RequiredText({
	value,
	onChange,
	label,
	placeholder,
}: {
	value: string;
	onChange: (value: string) => void;
	label: string;
	placeholder: string;
}) {
	return (
		<Text
			value={value}
			onChange={(text) => onChange(textOf(text))}
			label={label}
			placeholder={placeholder}
		/>
	);
}

// A read-only text: itself, or "Empty" in grey.
function Shown({ text }: { text: string | null }) {
	const edge = headingEdge(useContext(Heading));
	if (text === null || text.trim() === "") {
		return <p className={`px-2 py-1.5 text-body-md text-faint ${edge}`}>Empty</p>;
	}
	return (
		<p dir="auto" className={`whitespace-pre-wrap px-2 py-1.5 text-body-md text-ink ${edge}`}>
			{text}
		</p>
	);
}

// A whole number that may be unset, typed where it shows, with what it counts after it: "40 %".
export function Whole({
	value,
	onChange,
	label,
	unit,
	min,
	max,
}: {
	value: number | null;
	onChange: (value: number | null) => void;
	label: string;
	unit: string;
	min: number;
	max: number;
}) {
	if (!useEditing()) return <Shown text={wholeText(value, unit)} />;
	return (
		<span className="flex h-8 w-fit items-center gap-1.5 rounded-sm px-2 transition-colors focus-within:bg-hairline-soft hover:bg-hairline-soft">
			<input
				type="number"
				inputMode="numeric"
				aria-label={label}
				min={min}
				max={max}
				value={numberText(value)}
				placeholder="–"
				onChange={(event) => onChange(wholeOf(event.currentTarget.value))}
				className="w-12 bg-transparent text-body-md text-ink tabular-nums placeholder:text-faint focus-visible:outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none"
			/>
			<span className="text-body-sm text-mute">{unit}</span>
		</span>
	);
}

function wholeText(value: number | null, unit: string): string | null {
	if (value === null) return null;
	return `${value} ${unit}`;
}

// One of a few values, picked from a select as wide as its row, Linear-style: the chosen one's
// name and a chevron, or "Empty"; its list checks the chosen one, and Clear, under it, unsets it.
// Read only, the chosen one's name.
//
//   Purpose   Demand ▾
//             ┌ Awareness ┐
//             │ Trust     │
//             │ ✓ Demand  │
//             │ ───────── │
//             │ Clear     │
//             └───────────┘
export function Choice<T extends string>({
	options,
	value,
	onChange,
	label,
	required = false,
}: {
	options: readonly { value: T; label: string }[];
	value: T | null;
	onChange: (value: T | null) => void;
	label: string;
	// Always one of them (an example is done right or wrong): no Clear.
	required?: boolean;
}) {
	if (!useEditing()) return <Shown text={labelOf(options, value)} />;
	return (
		<Menu
			look="row"
			aria-label={label}
			value={chosenOf(value)}
			options={options}
			placeholder="Empty"
			onChange={(picked) => onChange(pickedOf(options, picked))}
			actions={clearing(value, required, () => onChange(null))}
		/>
	);
}

// The select's value: the chosen one's, or "" for none, which names no option.
function chosenOf(value: string | null): string {
	if (value === null) return "";
	return value;
}

// The option a picked value names; none for one no option has.
function pickedOf<T extends string>(
	options: readonly { value: T; label: string }[],
	picked: string,
): T | null {
	const found = options.find((option) => option.value === picked);
	if (found === undefined) return null;
	return found.value;
}

// The chosen option's name, to show read only; none while nothing is chosen.
function labelOf<T extends string>(
	options: readonly { value: T; label: string }[],
	value: T | null,
): string | null {
	const found = options.find((option) => option.value === value);
	if (found === undefined) return null;
	return found.label;
}

// Clear, under the list, once something is chosen, unless one must always be.
function clearing(value: string | null, required: boolean, clear: () => void): MenuAction[] {
	if (value === null || required) return [];
	return [{ label: "Clear", onClick: clear }];
}

// Any number of a few values, picked from a select with a search box, each checked in its list;
// it shows the first chosen and how many more ("Text +1"). Read only, the chosen ones' names.
export function Choices<T extends string>({
	options,
	values,
	onToggle,
	label,
}: {
	options: readonly { value: T; label: string }[];
	values: readonly T[];
	onToggle: (value: T) => void;
	label: string;
}) {
	if (!useEditing()) return <Shown text={labelsOf(options, values)} />;
	return (
		<Select
			aria-label={label}
			values={values}
			options={options}
			placeholder="Empty"
			clearable
			onChange={(picked) => toggledBetween(options, values, picked).forEach(onToggle)}
		/>
	);
}

// The values that went in or out between `before` and `after`, each once: before [text, image],
// after [text, video] → [image, video].
function toggledBetween<T extends string>(
	options: readonly { value: T; label: string }[],
	before: readonly T[],
	after: readonly string[],
): T[] {
	return options
		.map((option) => option.value)
		.filter((value) => before.includes(value) !== after.includes(value));
}

// The chosen options' names, to show read only: "Text, Document"; none while none is chosen.
function labelsOf<T extends string>(
	options: readonly { value: T; label: string }[],
	values: readonly T[],
): string | null {
	const chosen = options.filter((option) => values.includes(option.value));
	if (chosen.length === 0) return null;
	return chosen.map((option) => option.label).join(", ");
}

// Words as small chips, each taken off with × on hover, and where to type one more, Enter adding
// what is typed.
//
//   (game-changer) (delve) Add a word…
export function Words({
	values,
	onChange,
	label,
	placeholder,
}: {
	values: readonly string[];
	onChange: (values: string[]) => void;
	label: string;
	placeholder: string;
}) {
	const editing = useEditing();
	const [typing, setTyping] = useState("");
	if (!editing && values.length === 0) return <Shown text={null} />;
	return (
		<div className="flex min-h-8 flex-wrap items-center gap-1 rounded-sm px-1 py-0.5 transition-colors focus-within:bg-hairline-soft hover:bg-hairline-soft">
			{values.map((word) => (
				<Word
					key={word}
					word={word}
					onRemove={() => onChange(values.filter((each) => each !== word))}
				/>
			))}
			<AddWord
				typing={typing}
				onType={setTyping}
				onAdd={() => {
					onChange(withWord(values, typing));
					setTyping("");
				}}
				label={label}
				placeholder={placeholder}
			/>
		</div>
	);
}

// A word's chip, 8px either side of the word, as wide as the word needs: its × takes no room of
// its own, showing over the chip's right end on hover or focus.
//
//   ( Technical Recruiter )   at rest
//   ( Technical Recrui  × )   hovered
function Word({ word, onRemove }: { word: string; onRemove: () => void }) {
	return (
		<span className="group/word relative flex h-6 items-center rounded-sm border border-hairline bg-canvas-elevated px-2 text-body-sm text-ink">
			<span dir="auto">{word}</span>
			<RemoveWord word={word} onRemove={onRemove} />
		</span>
	);
}

// The ×, over the chip's last 20px on its own background (a 6px fade into the word before it),
// so the word it covers doesn't show through.
function RemoveWord({ word, onRemove }: { word: string; onRemove: () => void }) {
	if (!useEditing()) return null;
	return (
		<button
			type="button"
			aria-label={`Take off "${word}"`}
			onClick={onRemove}
			className="absolute end-0.5 flex size-4 cursor-pointer items-center justify-center rounded-sm bg-canvas-elevated text-faint opacity-0 shadow-[-6px_0_6px_var(--color-canvas-elevated)] transition-opacity hover:text-ink focus-visible:opacity-100 group-hover/word:opacity-100"
		>
			<X aria-hidden="true" className="size-3" />
		</button>
	);
}

// Where a word is typed, Enter adding it.
function AddWord({
	typing,
	onType,
	onAdd,
	label,
	placeholder,
}: {
	typing: string;
	onType: (text: string) => void;
	onAdd: () => void;
	label: string;
	placeholder: string;
}) {
	if (!useEditing()) return null;
	return (
		<input
			aria-label={label}
			value={typing}
			placeholder={placeholder}
			onChange={(event) => onType(event.currentTarget.value)}
			onKeyDown={(event) => {
				if (event.key !== "Enter") return;
				event.preventDefault();
				onAdd();
			}}
			onBlur={onAdd}
			className="h-6 min-w-28 flex-1 bg-transparent px-1 text-body-md text-ink placeholder:text-faint focus-visible:outline-none"
		/>
	);
}

// An item of a list: its properties one under another, a hairline down its side 12px left of
// them (a heading text's fill reaching 8px of it, 4px off the line), × to take it off showing as
// it is hovered.
//
//   │ Payroll without fear                                                  ×
//   │ Purpose     [Trust]
//   │ Share       40 % of posts
export function Item({
	label,
	onRemove,
	children,
}: {
	label: string;
	onRemove: () => void;
	children: ReactNode;
}) {
	return (
		<div className="group/item relative flex items-start gap-1 border-hairline border-s-2 py-0.5 ps-3">
			<Nested.Provider value={true}>
				<Heading.Provider value={true}>
					<div className="flex min-w-0 flex-1 flex-col gap-0.5">{children}</div>
				</Heading.Provider>
			</Nested.Provider>
			<RemoveItem label={label} onRemove={onRemove} />
		</div>
	);
}

function RemoveItem({ label, onRemove }: { label: string; onRemove: () => void }) {
	if (!useEditing()) return null;
	return (
		<span className="opacity-0 transition-opacity focus-within:opacity-100 group-hover/item:opacity-100">
			<IconButton
				label={`Remove ${label}`}
				size="sm"
				icon={<X aria-hidden="true" />}
				onClick={onRemove}
			/>
		</span>
	);
}

// The rows of a list, one component each, from `row`. Keyed by place: a trait or a situation has
// no id of its own, and every row is controlled, showing its item's values, so a row reused for
// the next item once one is removed shows that item.
export function Rows<T>({
	items,
	row,
}: {
	items: readonly T[];
	row: (item: T, at: number) => ReactNode;
}) {
	return (
		<div className="flex flex-col gap-2">
			{items.map((item, at) => (
				// biome-ignore lint/suspicious/noArrayIndexKey: controlled rows, keyed by place (above).
				<Fragment key={at}>{row(item, at)}</Fragment>
			))}
		</div>
	);
}

// "+ Add a pillar", in grey: adds an item to a list, while there is room for one.
export function Add({ label, room, onAdd }: { label: string; room: boolean; onAdd: () => void }) {
	if (!useEditing() || !room) return null;
	return (
		<button
			type="button"
			onClick={onAdd}
			className="flex h-8 w-fit cursor-pointer items-center gap-1.5 rounded-sm px-2 text-body-md text-faint transition-colors hover:bg-hairline-soft hover:text-ink"
		>
			<Plus aria-hidden="true" className="size-3.5" />
			{label}
		</button>
	);
}

// What a list shows read only while it holds nothing: "Empty", in grey.
export function NoneYet({ items }: { items: readonly unknown[] }) {
	if (useEditing() || items.length > 0) return null;
	return <Shown text={null} />;
}
