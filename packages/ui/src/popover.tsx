import { Popover as Base } from "@base-ui/react/popover";
import type { ReactNode } from "react";

import { iconButton } from "@/button";

// A small floating card opened by an icon button, for a few controls about one thing, such as an
// idea's tags: lighter than a dialog, it stays beside what it is about and closes on a click
// outside or Escape. Styled as the menu's list (menu.tsx).
//
//   🏷                      ← the trigger, an icon button
//   ┌──────────────────────┐
//   │ children             │
//   └──────────────────────┘
//
// Base UI runs the behaviour: focus moves in and back, Escape and a click outside close it, and
// it is positioned to stay in the window. `children` mount only while it is open.
//
// A press inside stays inside: React passes a portal's events up the components it sits in, so
// without stopping it, a press in a popover opened from a draggable card would drag the card.
export function Popover({
	label,
	icon,
	size = "md",
	open,
	onOpenChange,
	children,
}: {
	// What the trigger does, for screen readers: "Tags".
	label: string;
	icon: ReactNode;
	// The trigger's size, as an icon button's: `sm` beside small text, such as on a card.
	size?: "sm" | "md";
	open: boolean;
	onOpenChange: (open: boolean) => void;
	children: ReactNode;
}) {
	return (
		<Base.Root open={open} onOpenChange={(next) => onOpenChange(next)}>
			<Base.Trigger
				aria-label={label}
				className={iconButton({ size, className: "data-popup-open:bg-hairline-soft" })}
			>
				{icon}
			</Base.Trigger>
			<Base.Portal>
				<Base.Positioner align="end" sideOffset={4} className="z-[70] outline-none">
					<Base.Popup
						onPointerDown={(event) => event.stopPropagation()}
						className="flex w-64 flex-col rounded-md border border-hairline bg-canvas-elevated p-1 text-body-md text-ink shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)] outline-none"
					>
						{children}
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.Root>
	);
}
