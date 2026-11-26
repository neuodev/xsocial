import { Skeleton } from "@xsocial/ui";
import { cva } from "class-variance-authority";
import type { ReactNode } from "react";

// A page's sidebar, Linear's (an issue's page, a project's): cards down the page's right side,
// each a titled group of what the page is about, scrolling on its own beside the page, only up
// and down: a value too wide is cut or wraps, never scrolls the cards sideways. A card's
// fields are a name in grey and, beside it, the value, which opens its menu (pickers.tsx, `row`).
//
//   ┌ Properties ─────────────────────┐
//   │ Status    ◔ In Progress         │
//   │ Priority  ▮▮▯ High              │
//   │ Lead      (j) jane              │
//   │ Dates     🗓 Oct 12 → 🗓 Nov 20  │
//   └─────────────────────────────────┘
//   ┌ Activity ───────────────────────┐
//   │ (j) jane created the project    │
//   └─────────────────────────────────┘
export function Sidebar({ label, children }: { label: string; children: ReactNode }) {
	return (
		<aside aria-label={label} className="w-80 shrink-0 overflow-x-hidden overflow-y-auto">
			<div className="flex flex-col gap-2 p-3">{children}</div>
		</aside>
	);
}

// One card of the sidebar, as Linear's and xhire's (web's common/document.tsx, `PropertyCard`):
// its title over what it holds, on the raised surface a step off the page and edged by its 0.5px
// ring (DESIGN.md §4, `shadow-ring`), never a solid border; what can be done to it (`actions`: an
// idea's "+ new issue" and link) at its title's end. Untitled (`label` alone, for screen
// readers), for what heads itself, as a lead's notes do.
export function Card({
	title,
	label,
	actions,
	children,
}: {
	title?: string;
	label?: string;
	actions?: ReactNode;
	children: ReactNode;
}) {
	return (
		<section
			aria-label={title ?? label}
			className="flex flex-col gap-0.5 rounded-md bg-raised p-2 shadow-ring"
		>
			<CardHeader title={title} actions={actions} />
			{children}
		</section>
	);
}

// A card's title and actions, one row's height; nothing for an untitled card.
function CardHeader({ title, actions }: { title: string | undefined; actions: ReactNode }) {
	if (title === undefined) return null;
	return (
		<header className="flex h-7 items-center gap-1 ps-2">
			<h2 className="me-auto text-label-sm text-body">{title}</h2>
			{actions}
		</header>
	);
}

// The sidebar while its page loads: a card of fields, in their shape.
export function SidebarSkeleton() {
	return (
		<div className="w-80 shrink-0 p-3">
			<div className="flex flex-col gap-3 rounded-md bg-raised p-4 shadow-ring">
				<Skeleton className="h-3.5 w-20" />
				<Skeleton className="h-4 w-48" />
				<Skeleton className="h-4 w-40" />
				<Skeleton className="h-4 w-44" />
			</div>
		</div>
	);
}

// A field of a card: its name in a column of its own, so the values line up, then the value. A
// value of several lines (an issue's pull requests) sets `align` "top": the name then sits on
// its first line, a line's height (32px) tall, rather than in the middle of them all.
//
//   Status   ◔ In Progress          PRs   ⎇ neuodev/xhire#75
//                                         ⎇ neuodev/xhire#69
//                                         ⎇ Add pull request
export function Field({
	name,
	align = "center",
	children,
}: {
	name: string;
	align?: "center" | "top";
	children: ReactNode;
}) {
	return (
		<div
			data-align={align}
			className="grid grid-cols-[5.5rem_minmax(0,1fr)] items-center data-[align=top]:items-start"
		>
			<span className="flex h-8 items-center px-2 text-body-sm text-mute">{name}</span>
			<div className="flex min-w-0 items-center gap-1">{children}</div>
		</div>
	);
}

// A field's value read as text, drawn exactly as a picker's trigger is in its `row` look
// (@xsocial/ui's property.tsx): 32px tall, inset 8px, a 14px icon, 8px, then the text; so its
// icon and text sit where the pickers' do down a card, as every value of Linear's sidebar has
// its icon. A line cut short with "…"; a sentence (`wrap`) runs on to more lines, its icon on
// the first.
//
//   Place    ≡ 1st of 277 leads        ← FieldText
//   Tags     🏷 HR, HR2                 ← a picker
//   Why      ? Replied once and        ← FieldText, wrap
//              reacted once after…
export function FieldText({
	icon,
	wrap = false,
	children,
}: {
	icon: ReactNode;
	wrap?: boolean;
	children: ReactNode;
}) {
	return (
		<span className={fieldText({ wrap })}>
			<span className="flex h-4 w-3.5 shrink-0 items-center justify-center text-body [&_svg]:size-3.5">
				{icon}
			</span>
			<span className={fieldWords({ wrap })}>{children}</span>
		</span>
	);
}

// A text value's row: one line, as tall as a picker's trigger; or, wrapping, at least as tall,
// its lines from the top with the same 8px above the first.
const fieldText = cva("flex w-full min-w-0 gap-2 px-2 text-body-sm text-ink", {
	variants: { wrap: { true: "min-h-8 items-start py-2", false: "h-8 items-center" } },
});

// A text value's words: cut short on one line, or wrapping.
const fieldWords = cva("min-w-0", {
	variants: { wrap: { true: "leading-4", false: "truncate" } },
});
