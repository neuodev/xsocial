import { Combobox } from "@base-ui/react/combobox";
import { Check, ChevronDown, Search, X } from "lucide-react";

// A choice in a Select.
export type Option = { value: string; label: string };

type Props = {
	value: string | null;
	options: readonly Option[];
	onChange(value: string | null): void;
	// Shown while nothing is chosen, e.g. "Every lead".
	placeholder: string;
	// Offers a way back to "none chosen" once something is.
	clearable?: boolean;
	className?: string;
	"aria-label": string;
};

// DESIGN.md's text-input that opens a floating list of options with a search box at its top,
// as xhire's (xhire/web/src/components/common/select.tsx). Base UI's Combobox runs the behaviour:
// keyboard, focus, filtering as you type, positioning, right to left.
export function Select({
	value,
	options,
	onChange,
	placeholder,
	clearable,
	className,
	"aria-label": label,
}: Props) {
	const chosen = options.find((option) => option.value === value) ?? null;
	return (
		<Combobox.Root
			items={options}
			value={chosen}
			onValueChange={(option: Option | null) => onChange(option === null ? null : option.value)}
			itemToStringLabel={(option: Option) => option.label}
			isItemEqualToValue={(item: Option, selected: Option) => item.value === selected.value}
		>
			<div className={["relative", className].filter(Boolean).join(" ")}>
				<Combobox.Trigger aria-label={label} className={trigger}>
					<span
						data-clearable={clearable === true && chosen !== null}
						className="flex min-w-0 flex-1 items-center data-[clearable=true]:pe-6"
					>
						<Combobox.Value>
							{(option: Option | null) => <Chosen option={option} placeholder={placeholder} />}
						</Combobox.Value>
					</span>
					<ChevronDown className="size-4 shrink-0 text-mute" aria-hidden />
				</Combobox.Trigger>
				<Clear show={clearable === true && chosen !== null} />
			</div>
			<Combobox.Portal>
				<Combobox.Positioner align="end" sideOffset={4} className="z-50">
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

const trigger =
	"flex h-8 w-full items-center gap-2 rounded-sm border border-hairline bg-canvas-elevated px-3 text-start text-body-md text-ink hover:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link";

const popup =
	"flex max-h-[min(24rem,var(--available-height))] w-(--anchor-width) min-w-56 flex-col overflow-hidden rounded-md border border-hairline bg-canvas-elevated text-body-md text-ink shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)] outline-none";

const list = "overflow-y-auto overscroll-contain p-1 empty:hidden";

// A fixed first column for the check mark, so labels line up whether or not it shows.
const item =
	"grid cursor-pointer grid-cols-[1rem_1fr] items-center gap-2 rounded-sm px-2 py-1.5 outline-none select-none data-highlighted:bg-hairline-soft";

// The choice in the closed field, or the placeholder while there is none. Labels can be names in
// any script, so they take their own direction.
function Chosen({ option, placeholder }: { option: Option | null; placeholder: string }) {
	if (option === null) return <span className="truncate text-body">{placeholder}</span>;
	return (
		<span dir="auto" className="truncate">
			{option.label}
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
