import { ChevronRight } from "lucide-react";
import { type ReactNode, useState } from "react";
import { createPortal } from "react-dom";

import { type Detail, FrameContext, useFrame } from "@/hooks/frame";

// The screen's panel, Linear-style: inset from the window's edges beside the sidebar, a step
// lighter than the canvas (DESIGN.md: cards lift a step off it), with a hairline round its
// rounded edges; a bar on top with the path to what shows, and below it the screen, scrolling on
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
// back to the list), lit on hover. What opens over the screen (an idea's side peek) opens in it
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
	const [detail, setDetail] = useState<Detail | null>(null);
	const [actions, setActions] = useState<HTMLElement | null>(null);
	const path = detail === null ? trail : [...trail, detail.name];
	return (
		<main
			ref={setPanel}
			className="relative my-2 me-2 flex min-w-0 flex-1 flex-col overflow-hidden rounded-md border border-hairline bg-canvas-elevated shadow-whisper"
		>
			<div className="flex h-12 shrink-0 items-center gap-4 border-hairline border-b ps-6 pe-3">
				<nav aria-label="Where you are" className="flex min-w-0 items-center gap-1.5">
					{path.map((name, at) => (
						<Crumb
							key={path.slice(0, at + 1).join(" › ")}
							name={name}
							first={at === 0}
							last={at === path.length - 1}
							onBack={backOf(detail, at === path.length - 1)}
						/>
					))}
				</nav>
				<div ref={setActions} className="ms-auto flex shrink-0 items-center gap-3" />
			</div>
			<div key={screen} ref={setScroller} className="@container flex-1 overflow-y-auto">
				<FrameContext.Provider value={{ panel, scroller, actions, name: setDetail }}>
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

// What pressing a step does: going back from what is open, for a step before it; nothing for the
// last step, or with nothing open.
function backOf(detail: Detail | null, last: boolean): (() => void) | null {
	if (detail === null || last) return null;
	return detail.onBack;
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
				className="cursor-pointer truncate rounded-sm text-label-sm text-mute transition-colors select-none hover:text-ink"
			>
				{name}
			</button>
		);
	}
	return (
		<span
			dir="auto"
			aria-current={last ? "page" : undefined}
			className={`truncate text-label-sm select-none ${last ? "text-ink" : "text-mute"}`}
		>
			{name}
		</span>
	);
}

function Separator({ first }: { first: boolean }) {
	if (first) return null;
	return <ChevronRight aria-hidden="true" className="size-3.5 shrink-0 text-faint" />;
}
