import { Menu as Base } from "@base-ui/react/menu";
import { Check, ChevronDown } from "lucide-react";
import type { ReactNode } from "react";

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

// A ghost pill naming the chosen option that opens a floating list to pick one other, with a
// check on the chosen one, and any `actions` below a hairline:
//
//   (Acme ▾)
//   ┌──────────────────────┐
//   │ ✓ Acme               │
//   │   Neuodev            │
//   │ ──────────────────── │
//   │   Join or create…    │
//   └──────────────────────┘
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
				<ChevronDown className="size-4 shrink-0 text-mute" aria-hidden />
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

const trigger =
	"flex h-8 cursor-pointer items-center transition-colors enabled:hover:bg-hairline-soft disabled:cursor-default disabled:text-faint data-popup-open:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link";

const TRIGGERS: Record<Look, string> = {
	pill: `${trigger} max-w-56 gap-1.5 rounded-full border border-hairline bg-canvas-elevated ps-4 pe-3 text-button-md text-ink`,
	row: `${trigger} w-full gap-2 rounded-sm px-2 text-label-sm text-ink`,
};

const ALIGNS: Record<Look, "start" | "end"> = { pill: "end", row: "start" };

const popup =
	"flex flex-col rounded-md border border-hairline bg-canvas-elevated p-1 text-body-md text-ink shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)] outline-none";

// The list's width: at least 12rem under a pill; a row's own width (Base UI's `--anchor-width`),
// and never under 12rem, so a row narrowed to its icon (the collapsed sidebar's org, 32px) opens
// a list its names fit in, rather than one word a line.
const POPUPS: Record<Look, string> = {
	pill: "min-w-48",
	row: "w-(--anchor-width) min-w-48",
};

// A fixed first column for the check mark, so labels line up whether or not it shows.
const item =
	"grid cursor-pointer grid-cols-[1rem_1fr] items-center gap-2 rounded-sm px-2 py-1.5 outline-none select-none data-highlighted:bg-hairline-soft";

function OptionItem({ option }: { option: Option }) {
	return (
		<Base.RadioItem value={option.value} closeOnClick className={item}>
			<Base.RadioItemIndicator className="col-start-1">
				<Check className="size-4" aria-hidden />
			</Base.RadioItemIndicator>
			<span dir="auto" className="col-start-2 truncate text-start">
				{option.label}
			</span>
		</Base.RadioItem>
	);
}

// The actions below the options, after a hairline; nothing when there are none.
function Actions({ actions }: { actions: readonly MenuAction[] }) {
	if (actions.length === 0) return null;
	return (
		<>
			<Base.Separator className="mx-1 my-1 h-px bg-hairline" />
			{actions.map((action) => (
				<ActionItem key={action.label} action={action} />
			))}
		</>
	);
}

function ActionItem({ action }: { action: MenuAction }) {
	return (
		<Base.Item onClick={action.onClick} className={item}>
			<span className="col-start-2 text-start text-body">{action.label}</span>
		</Base.Item>
	);
}
