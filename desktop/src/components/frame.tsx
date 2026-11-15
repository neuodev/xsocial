import { quoteSource } from "@xsocial/ui";
import { ChevronRight } from "lucide-react";
import { type ReactNode, useCallback, useState } from "react";
import { createPortal } from "react-dom";

import { type Detail, FrameContext, type PathStep, pathOf, useFrame } from "@/hooks/frame";

// The screen's panel, Linear-style: inset from the window's top and right edges beside the
// sidebar, the strip under it holding the agent's button (app.tsx), a step
// lighter than the canvas (DESIGN.md: cards lift a step off it), with a hairline round its
// rounded edges; a bar on top with the path to what shows, 44px (DESIGN.md's header, as the
// sidebar's top beside it), and below it the screen, scrolling on
// its own.
//
//   sidebar  ┌──────────────────────────────┐
//            │ Content › Refs               │   ← its bar: the screen, its page
//            ├──────────────────────────────┤
//            │ the screen, scrolling        │
//            └──────────────────────────────┘
//
// The path is the screen and its page (`trail`, navigation.ts), and whatever the screen names
// as open in it (a lead's page: "Leads › Jane Doe", `useDetail`); the last in ink, the rest in
// grey. With something open, the steps before it go back to the screen when pressed ("Leads"
// back to the list), lit on hover. A screen may put a control right after the path (`BarLead`),
// pulled 10px back so it follows the path at the path's own 6px (the bar's 16px gap less 10px).
// What opens over the screen (a ref's side peek) opens in it
// (`useFrame`), clipped to its rounded edges. The screen's scroller is keyed by `screen`, so
// each screen and page opens at its top.
export function Frame({
	trail,
	screen,
	children,
}: {
	// The screen, and its page open: ["Content", "Refs"].
	trail: string[];
	// Which screen and page show, so another one starts at its top.
	screen: string;
	children: ReactNode;
}) {
	const [panel, setPanel] = useState<HTMLElement | null>(null);
	const [scroller, setScroller] = useState<HTMLElement | null>(null);
	// What is open on the screen, each a step after the trail (hooks/frame.ts, `useDetail`).
	const [details, setDetails] = useState<Detail[]>([]);
	const [actions, setActions] = useState<HTMLElement | null>(null);
	const [lead, setLead] = useState<HTMLElement | null>(null);
	const [center, setCenter] = useState<HTMLElement | null>(null);
	// The same two functions for the frame's life, as the steps' effects depend on them.
	const name = useCallback(
		(detail: Detail) =>
			setDetails((now) => [...now.filter((each) => each.at !== detail.at), detail]),
		[],
	);
	const unname = useCallback(
		(at: number) => setDetails((now) => now.filter((each) => each.at !== at)),
		[],
	);
	const path = pathOf(trail, details);
	return (
		<main
			ref={setPanel}
			// Text quoted to the agent from the screen (@xsocial/ui's quoting.tsx) is from it, unless
			// what it shows marks an item of its own ("the Content › Refs screen").
			{...quoteSource({ title: `the ${trail.join(" › ")} screen`, kind: null, id: null })}
			className="relative mt-2 me-2 flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-md border border-hairline bg-canvas-elevated shadow-whisper"
		>
			<div className="relative flex h-11 shrink-0 items-center gap-4 border-hairline border-b ps-6 pe-3">
				<div
					ref={setCenter}
					className="pointer-events-none absolute inset-0 flex items-center justify-center empty:hidden"
				/>
				<nav aria-label="Where you are" className="flex min-w-0 items-center gap-1.5">
					{path.map((step, at) => (
						<Crumb
							key={keyOf(path, at)}
							name={step.name}
							first={at === 0}
							last={at === path.length - 1}
							onBack={step.onBack}
						/>
					))}
				</nav>
				<div ref={setLead} className="-ms-2.5 flex min-w-0 items-center gap-1.5 empty:hidden" />
				<div ref={setActions} className="ms-auto flex shrink-0 items-center gap-3" />
			</div>
			<div key={screen} ref={setScroller} className="@container flex-1 overflow-y-auto">
				<FrameContext.Provider value={{ panel, scroller, actions, lead, center, name, unname }}>
					{children}
				</FrameContext.Provider>
			</div>
		</main>
	);
}

// What a screen does, at the bar's right end, Linear-style, while the screen shows: Runs' state
// and Run now.
//
//   Runs                                  Next run Sat 8:00 AM  (Run now)
export function BarActions({ children }: { children: ReactNode }) {
	const { actions } = useFrame();
	if (actions === null) return null;
	return createPortal(children, actions);
}

// A control right after the path, naming what the screen shows and switching it, while the
// screen shows: the Agent screen's chat picker, after a chevron as a step of the path would be.
//
//   Agent › (New chat ▾)
export function BarLead({ children }: { children: ReactNode }) {
	const { lead } = useFrame();
	if (lead === null) return null;
	return createPortal(
		<>
			<Separator first={false} />
			{children}
		</>,
		lead,
	);
}

// A control centred on the bar, whatever the path and the actions beside it, while the screen
// shows: the Browser screen's address field. It sits over the bar's whole width, taking clicks
// only on itself, so the path and the actions under its empty sides stay pressable; the control
// keeps its own width clear of them.
//
//   Browser          [ www.linkedin.com/feed/        ◌ ]          (←) (→) (↻)  (↗)
export function BarCenter({ children }: { children: ReactNode }) {
	const { center } = useFrame();
	if (center === null) return null;
	return createPortal(<div className="pointer-events-auto contents">{children}</div>, center);
}

// A step's key: the path up to it, "Work › Projects › Hiring", one step's alone.
function keyOf(path: PathStep[], at: number): string {
	return path
		.slice(0, at + 1)
		.map((step) => step.name)
		.join(" › ");
}

// One step of the path, after a chevron unless it is the first; the last in ink, the rest in
// grey, a button going back where there is one.
function Crumb({
	name,
	first,
	last,
	onBack,
}: {
	name: string;
	first: boolean;
	last: boolean;
	onBack: (() => void) | null;
}) {
	return (
		<>
			<Separator first={first} />
			<Step name={name} last={last} onBack={onBack} />
		</>
	);
}

// Every step but the last keeps its whole name; the last, what is open (a long issue title), is
// what an ellipsis cuts short when the path is wider than the bar:
//
//   Work › Active › #16 Record a voice note for "The found…
function kept(last: boolean): string {
	if (last) return "";
	return "shrink-0";
}

function Step({
	name,
	last,
	onBack,
}: {
	name: string;
	last: boolean;
	onBack: (() => void) | null;
}) {
	if (onBack !== null) {
		return (
			<button
				type="button"
				dir="auto"
				onClick={onBack}
				className={`cursor-pointer truncate rounded-sm text-label-sm text-mute transition-colors select-none hover:text-ink ${kept(last)}`}
			>
				{name}
			</button>
		);
	}
	return (
		<span
			dir="auto"
			aria-current={last ? "page" : undefined}
			className={`truncate text-label-sm select-none ${last ? "text-ink" : "text-mute"} ${kept(last)}`}
		>
			{name}
		</span>
	);
}

function Separator({ first }: { first: boolean }) {
	if (first) return null;
	return <ChevronRight aria-hidden="true" className="size-3.5 shrink-0 text-faint" />;
}
