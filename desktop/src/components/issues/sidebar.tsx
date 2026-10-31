import { Skeleton } from "@xsocial/ui";
import type { ReactNode } from "react";

// A page's sidebar, Linear's (an issue's page, a project's): cards down the page's right side,
// each a titled group of what the page is about, scrolling on its own beside the page. A card's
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
		<aside aria-label={label} className="w-80 shrink-0 overflow-y-auto">
			<div className="flex flex-col gap-2 p-3">{children}</div>
		</aside>
	);
}

// One card of the sidebar: its title in grey over what it holds, lifted barely a step off the
// page, as the comment box is (thread.tsx); what can be done to it (`actions`: an idea's "+ new
// issue" and link) at its title's end.
export function Card({
	title,
	actions,
	children,
}: {
	title: string;
	actions?: ReactNode;
	children: ReactNode;
}) {
	return (
		<section
			aria-label={title}
			className="flex flex-col gap-0.5 rounded-md border border-hairline bg-hairline-soft/50 p-2"
		>
			<header className="flex h-7 items-center gap-1 ps-2">
				<h2 className="me-auto text-label-sm text-mute">{title}</h2>
				{actions}
			</header>
			{children}
		</section>
	);
}

// The sidebar while its page loads: a card of fields, in their shape.
export function SidebarSkeleton() {
	return (
		<div className="w-80 shrink-0 p-3">
			<div className="flex flex-col gap-3 rounded-md border border-hairline p-4">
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
