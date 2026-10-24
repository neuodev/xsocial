import { type ReactNode, useState } from "react";

import { FrameContext } from "@/hooks/frame";

// The screen's panel, Linear-style: inset from the window's edges beside the sidebar, a step
// lighter than the canvas (DESIGN.md: cards lift a step off it), with a hairline round its
// rounded edges; a bar on top naming the screen, and below it the screen, scrolling on its own.
//
//   sidebar  ┌──────────────────────────────┐
//            │ Content                      │   ← its bar
//            ├──────────────────────────────┤
//            │ the screen, scrolling        │
//            └──────────────────────────────┘
//
// What opens over the screen (an idea's side peek) opens in it (`useFrame`), clipped to its
// rounded edges. The screen's scroller is keyed by `screen`, so each screen opens at its top.
export function Frame({
	title,
	screen,
	children,
}: {
	// The screen's name, in its bar: "Content".
	title: string;
	// Which screen shows, so another one starts at its top.
	screen: string;
	children: ReactNode;
}) {
	const [panel, setPanel] = useState<HTMLElement | null>(null);
	const [scroller, setScroller] = useState<HTMLElement | null>(null);
	return (
		<main
			ref={setPanel}
			className="relative my-2 me-2 flex min-w-0 flex-1 flex-col overflow-hidden rounded-md border border-hairline bg-canvas-elevated shadow-whisper"
		>
			<div className="flex h-12 shrink-0 items-center border-hairline border-b px-6">
				<p className="truncate text-label-sm text-ink">{title}</p>
			</div>
			<div key={screen} ref={setScroller} className="@container flex-1 overflow-y-auto">
				<FrameContext.Provider value={{ panel, scroller }}>{children}</FrameContext.Provider>
			</div>
		</main>
	);
}
