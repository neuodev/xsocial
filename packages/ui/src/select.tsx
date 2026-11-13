import { Combobox } from "@base-ui/react/combobox";
import { cx } from "class-variance-authority";
import { Check, ChevronDown, Search, X } from "lucide-react";

import { CHEVRON, SELECT } from "@/input";

// A choice in a Select.
export type Option = { value: string; label: string };

type Props = {
	// The chosen options' values; none chosen when empty.
	values: readonly string[];
	options: readonly Option[];
	onChange(values: string[]): void;
	// Shown while nothing is chosen, e.g. "Every lead".
	placeholder: string;
	// Offers a way back to "none chosen" once something is.
	clearable?: boolean;
	className?: string;
	"aria-label": string;
};

// DESIGN.md's text-input that opens a floating list of options with a search box at its top,
// as xhire's (xhire/web/src/components/common/select.tsx), where any number of options can be
// chosen: each click checks or unchecks one, and the list stays open for the next. Base UI's
// Combobox runs the behaviour: keyboard, focus, filtering as you type, positioning, right to left.
export function Select({
	values,
	options,
	onChange,
	placeholder,
	clearable,
	className,
	"aria-label": label,
}: Props) {
	const chosen = options.filter((option) => values.includes(option.value));
	return (
		<Combobox.Root
			multiple
			items={options}
			value={chosen}
			onValueChange={(picked: Option[]) => onChange(picked.map((option) => option.value))}
			itemToStringLabel={(option: Option) => option.label}
			isItemEqualToValue={(item: Option, selected: Option) => item.value === selected.value}
		>
			<div className={cx("relative", className)}>
				<Combobox.Trigger aria-label={label} className={trigger}>
					<span
						data-clearable={clearable === true && chosen.length > 0}
						className="flex min-w-0 flex-1 items-center data-[clearable=true]:pe-6"
					>
						<Chosen options={chosen} placeholder={placeholder} />
					</span>
					<ChevronDown className={CHEVRON} aria-hidden />
				</Combobox.Trigger>
				<Clear show={clearable === true && chosen.length > 0} />
			</div>
			<Combobox.Portal>
				<Combobox.Positioner align="end" sideOffset={4} className="z-[70]">
					<Combobox.Popup className={popup}>
						<SearchBox />
						<Combobox.Empty className="px-3 py-2 text-body-sm text-mute empty:hidden">
							Nothing matches.
						</Combobox.Empty>
						<Combobox.List className={list}>
							{(option: Option) => <OptionItem key={option.value} option={option} />}
						</Combobox.List>
					</Combobox.Popup>
				</Combobox.Positioner>
			</Combobox.Portal>
		</Combobox.Root>
	);
}

// DESIGN.md's select (input.ts, `SELECT`), as wide as where it sits.
const trigger = `${SELECT} w-full text-start`;

// DESIGN.md's menu (§7): the popover surface, a 0.5px edge, rounded 12px, the menu's lift,
// opening as menus do (styles.css, `.menu-pop`).
const popup =
	"menu-pop flex max-h-[min(24rem,var(--available-height))] w-(--anchor-width) min-w-56 flex-col overflow-hidden rounded-md border-half border-popover-edge bg-popover text-ui text-ink shadow-menu outline-none";

const list = "overflow-y-auto overscroll-contain p-1 empty:hidden";

// A fixed first column for the check mark, so labels line up whether or not it shows.
const item =
	"grid cursor-pointer grid-cols-[1rem_1fr] items-center gap-2 rounded-sm px-2 py-1.5 outline-none select-none data-highlighted:bg-hairline-soft";

// What the closed field says. Labels can be names in any script, so they take their own
// direction; the count after the first name stays at the end of the field.
//
// | chosen                           | shows                 |
// | -------------------------------- | --------------------- |
// | none                             | the placeholder       |
// | Shreef Entsar                    | `Shreef Entsar`       |
// | Shreef Entsar, karim-elgazar     | `Shreef Entsar +1`    |
// | three                            | `Shreef Entsar +2`    |
function Chosen({ options, placeholder }: { options: Option[]; placeholder: string }) {
	const first = options.at(0);
	if (first === undefined) return <span className="truncate text-body">{placeholder}</span>;
	return (
		<span className="flex min-w-0 items-center gap-1.5">
			<span dir="auto" className="truncate">
				{first.label}
			</span>
			<More count={options.length - 1} />
		</span>
	);
}

function More({ count }: { count: number }) {
	if (count === 0) return null;
	return (
		<span className="shrink-0 rounded-full bg-hairline-soft px-1.5 text-eyebrow text-body">
			+{count}
		</span>
	);
}

// The search box at the top of the open list: what is typed filters the options by label.
function SearchBox() {
	return (
		<div className="flex items-center gap-2 border-hairline border-b px-3">
			<Search className="size-4 shrink-0 text-mute" aria-hidden />
			<Combobox.Input
				placeholder="Search…"
				aria-label="Search"
				className="h-9 min-w-0 flex-1 bg-transparent text-body-md text-ink outline-none placeholder:text-faint"
			/>
		</div>
	);
}

function OptionItem({ option }: { option: Option }) {
	return (
		<Combobox.Item value={option} className={item}>
			<Combobox.ItemIndicator className="col-start-1">
				<Check className="size-4" aria-hidden />
			</Combobox.ItemIndicator>
			<span dir="auto" className="col-start-2 truncate text-start">
				{option.label}
			</span>
		</Combobox.Item>
	);
}

// Goes back to "none chosen", inside the field's end.
function Clear({ show }: { show: boolean }) {
	if (!show) return null;
	return (
		<Combobox.Clear
			aria-label="Clear the choice"
			className="absolute inset-y-0 end-8 my-auto flex size-6 items-center justify-center rounded-sm text-mute hover:bg-hairline-soft hover:text-ink"
		>
			<X className="size-3.5" aria-hidden />
		</Combobox.Clear>
	);
}
