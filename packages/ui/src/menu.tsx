import { Menu as Base } from "@base-ui/react/menu";
import { Check, ChevronDown } from "lucide-react";
import type { ReactNode } from "react";

import { CHEVRON, SELECT } from "@/input";
import type { Option } from "@/select";

// Something to do from the menu's foot, below its options, e.g. "Join or create an org".
export type MenuAction = { label: string; onClick(): void };

type Props = {
	// The chosen option's value.
	value: string;
	options: readonly Option[];
	onChange(value: string): void;
	// What it picks, for screen readers: "Org", "Role of jane@acme.com".
	"aria-label": string;
	actions?: readonly MenuAction[];
	disabled?: boolean;
	// What the pill says while no option is chosen, e.g. "Assign to…" for a menu that does
	// something with what is picked rather than show a setting.
	placeholder?: string;
	// How its trigger looks: a `pill`, as wide as what it names, its list opening under its end;
	// or a `row`, as wide as where it sits, like a sidebar's rows (its hover filling it), the
	// chevron right after the name, Linear-style, and its list as wide as it, above or below.
	//
	//   pill  (Acme ▾)
	//   row   [A] Acme ▾
	look?: Look;
	// What shows before the name, in a row: an org's mark, in line with the sidebar's icons.
	icon?: ReactNode;
};

type Look = "pill" | "row";

// Linear's select naming the chosen option (input.ts, `SELECT`) that opens a floating list to
// pick one other, with a check on the chosen one, and any `actions` below a hairline:
//
//   ( Acme ⌄ )
//   ┌──────────────────┐
//   │ Acme           ✓ │
//   │ Neuodev          │
//   │ ──────────────── │
//   │ Join or create…  │
//   └──────────────────┘
//
// For one choice of a few, where a row of pills would not fit (the header) or would repeat on
// every row (a member's role). Picking the chosen one again changes nothing. Base UI's Menu runs
// the behaviour: keyboard, focus, positioning, closing on a pick or a click outside.
export function Menu({
	value,
	options,
	onChange,
	"aria-label": label,
	actions = [],
	disabled = false,
	placeholder,
	look = "pill",
	icon,
}: Props) {
	const chosen = options.find((option) => option.value === value);
	// Base UI hands back the picked value untyped; it is always one of the options' own.
	function pick(picked: unknown) {
		const option = options.find((each) => each.value === picked);
		if (option !== undefined && option.value !== value) onChange(option.value);
	}
	return (
		<Base.Root>
			<Base.Trigger aria-label={label} disabled={disabled} className={TRIGGERS[look]}>
				{icon}
				<span dir="auto" className="min-w-0 truncate text-start">
					{chosen?.label ?? placeholder}
				</span>
				<ChevronDown className={CHEVRONS[look]} aria-hidden />
			</Base.Trigger>
			<Base.Portal>
				<Base.Positioner align={ALIGNS[look]} sideOffset={4} className="z-[70] outline-none">
					<Base.Popup className={`${popup} ${POPUPS[look]}`}>
						<Base.RadioGroup value={value} onValueChange={pick}>
							{options.map((option) => (
								<OptionItem key={option.value} option={option} />
							))}
						</Base.RadioGroup>
						<Actions actions={actions} />
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.Root>
	);
}

// A row's trigger: as wide as where it sits, washed grey on hover and while open, over 150ms.
const row =
	"flex h-8 w-full cursor-pointer items-center gap-2 rounded-sm px-2 text-label-sm text-ink transition-colors duration-150 enabled:hover:bg-hairline-soft disabled:cursor-default disabled:text-faint data-popup-open:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link";

// The `pill` look is Linear's select (input.ts, `SELECT`): "( Member ⌄ )".
const TRIGGERS: Record<Look, string> = {
	pill: `${SELECT} max-w-56`,
	row,
};

// The chevron: the select's 9px one; a row's, the size of its 13px text.
const CHEVRONS: Record<Look, string> = {
	pill: CHEVRON,
	row: "size-4 shrink-0 text-mute",
};

const ALIGNS: Record<Look, "start" | "end"> = { pill: "end", row: "start" };

// DESIGN.md's menu (§7): the popover surface, a 0.5px edge, rounded 12px, the menu's lift, 13px
// text, opening as Linear's does (styles.css's `.menu-pop`: in over 150ms, out at once).
const popup =
	"menu-pop flex flex-col rounded-md border border-popover-edge bg-popover p-1 text-fg-primary text-ui shadow-menu outline-none";

// The list's width: at least 8rem under a pill, compact as Linear's; a row's own width (Base
// UI's `--anchor-width`), and never under 12rem, so a row narrowed to its icon (the collapsed
// sidebar's org, 32px) opens a list its names fit in, rather than one word a line.
const POPUPS: Record<Look, string> = {
	pill: "min-w-32",
	row: "w-(--anchor-width) min-w-48",
};

// A compact row, Linear's: 28px, its label then the check mark in a fixed last column, so labels
// line up whether or not it shows; highlighted in the menu's grey, rounded 8px inside the edge.
const item =
	"grid h-7 cursor-pointer grid-cols-[1fr_1rem] items-center gap-3 rounded-card ps-3 pe-2 outline-none select-none data-highlighted:bg-menu-highlight";

function OptionItem({ option }: { option: Option }) {
	return (
		<Base.RadioItem value={option.value} closeOnClick className={item}>
			<span dir="auto" className="col-start-1 truncate text-start">
				{option.label}
			</span>
			<Base.RadioItemIndicator className="col-start-2">
				<Check className="size-3.5" aria-hidden />
			</Base.RadioItemIndicator>
		</Base.RadioItem>
	);
}

// The actions below the options, after a hairline; nothing when there are none.
function Actions({ actions }: { actions: readonly MenuAction[] }) {
	if (actions.length === 0) return null;
	return (
		<>
			<Base.Separator className="mx-1 my-1 h-px bg-popover-edge" />
			{actions.map((action) => (
				<ActionItem key={action.label} action={action} />
			))}
		</>
	);
}

function ActionItem({ action }: { action: MenuAction }) {
	return (
		<Base.Item onClick={action.onClick} className={item}>
			<span className="col-start-1 text-start text-fg-secondary">{action.label}</span>
		</Base.Item>
	);
}
