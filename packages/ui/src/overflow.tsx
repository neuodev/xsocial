import { Menu as Base } from "@base-ui/react/menu";
import { Ellipsis } from "lucide-react";
import type { ReactNode } from "react";

// One thing the menu does: its name, its icon, and what pressing it does; `danger` for one that
// destroys (Delete), drawn in the error red; `disabled`, why it can't be done now, for one shown
// greyed with that reason under its name rather than hidden ("It is a ref's file: delete the
// ref instead.").
export type OverflowAction = {
	label: string;
	icon: ReactNode;
	onClick: () => void;
	danger?: boolean;
	disabled?: string;
};

// Linear's "…": a small round button opening a floating list of what can be done to the thing
// beside it (a comment: Edit, Delete), each with its icon. Nothing at all with no action, so a
// thing its viewer can't change shows no button. Base UI's Menu runs the behaviour: keyboard,
// focus, positioning, closing on a pick or a click outside.
//
//   (…)
//   ┌──────────────────┐
//   │ ✎  Edit          │
//   │ 🗑  Delete        │   ← danger, in red
//   └──────────────────┘
export function OverflowMenu({
	label,
	actions,
}: {
	// What it acts on, for screen readers and its tooltip: "Comment actions".
	label: string;
	actions: readonly OverflowAction[];
}) {
	if (actions.length === 0) return null;
	return (
		<Base.Root>
			<Base.Trigger aria-label={label} title={label} className={trigger}>
				<Ellipsis aria-hidden="true" className="size-3.5" />
			</Base.Trigger>
			<Base.Portal>
				<Base.Positioner align="end" sideOffset={4} className="z-[70] outline-none">
					<Base.Popup className={popup}>
						{actions.map((action) => (
							<ActionItem key={action.label} action={action} />
						))}
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.Root>
	);
}

// A 24px circle around a 14px "…", washed on hover and while its list is open, as a small
// `IconButton` is.
const trigger =
	"flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-mute transition-colors hover:bg-hairline-soft hover:text-ink focus-visible:outline-2 focus-visible:outline-link data-popup-open:bg-hairline-soft data-popup-open:text-ink";

const popup =
	"flex min-w-40 flex-col rounded-md border border-hairline bg-canvas-elevated p-1 text-body-md text-ink shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)] outline-none";

function ActionItem({ action }: { action: OverflowAction }) {
	return (
		<Base.Item
			onClick={action.onClick}
			disabled={action.disabled !== undefined}
			className={itemOf(action)}
		>
			<span className="flex size-4 items-center justify-center [&_svg]:size-3.5">
				{action.icon}
			</span>
			<span className="text-start">{action.label}</span>
			<Why action={action} />
		</Base.Item>
	);
}

// Why an action can't be done now, under its name, small and grey, at most a menu's width.
function Why({ action }: { action: OverflowAction }) {
	if (action.disabled === undefined) return null;
	return (
		<span className="col-start-2 max-w-56 text-start text-body-sm text-mute">
			{action.disabled}
		</span>
	);
}

// A row of the list: its icon in a column of its own, so names line up; red for one that
// destroys; greyed, not highlighted, for one that can't be done now.
function itemOf(action: OverflowAction): string {
	const base =
		"grid grid-cols-[1rem_1fr] items-center gap-x-2 rounded-sm px-2 py-1.5 outline-none select-none";
	if (action.disabled !== undefined) return `${base} cursor-default text-faint`;
	const live = `${base} cursor-pointer data-highlighted:bg-hairline-soft`;
	if (action.danger === true) return `${live} text-error`;
	return `${live} text-body`;
}
