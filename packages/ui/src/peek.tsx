import { Dialog as Base } from "@base-ui/react/dialog";
import { X } from "lucide-react";
import type { ReactNode } from "react";

import { iconButton } from "@/button";
import { fromAgent } from "@/layer";

// A page about one thing, opened beside where it was opened from: Notion's side peek. A panel
// along the right edge of `container`, top to bottom, over the screen it holds: an app's screen
// panel, positioned and clipping (`relative overflow-hidden`), so the peek stays within its
// rounded edges and leaves the app's sidebar as it is. A click outside it closes it, and a click
// on another card closes it and opens that card's; × and Escape close it too (Escape closes what
// is open inside it first, such as a popover, whose clicks count as inside). Its bar and its page
// share one left edge, Notion-style. Its bar is as tall as the panel's own (3rem, an app's
// screen bar), with the same hairline under it, so the two bars read as one, side by side, their
// contents on one line.
//
// It stands above the screen it covers, softly: the screen behind takes a light veil (a quarter
// of DESIGN.md's scrim, without a dialog's blur, so it stays readable), and its left edge casts
// a wide, faint shadow (low-alpha black, as DESIGN.md keeps shadows). The veil lets clicks
// through, to the board, which close the peek or open another card.
//
//   ┌ screen ─────────────┬ peek ─────────────────────┐
//   │ Content             │ actions             [×]   │
//   ├─────────────────────┼───────────────────────────┤
//   │                     │ children                  │
//   └─────────────────────┴───────────────────────────┘
//
// Its body is a column, so what it holds can fill its height (an editor, whose empty space under
// the text then takes a click). Base UI runs it as a non-modal dialog, named by `title` for
// screen readers.
export function SidePeek({
	open,
	onOpenChange,
	title,
	actions,
	container,
	children,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	// What it opens in, along its right edge: the app's screen panel; null until that mounts.
	container: HTMLElement | null;
	// What it shows, for screen readers: an idea's first line.
	title: string;
	// What its top bar holds before ×: what it is in, its tags, remove.
	actions: ReactNode;
	children: ReactNode;
}) {
	return (
		<Base.Root
			open={open}
			onOpenChange={(next, details) => {
				// Working in the agent, which floats above it, never closes it (layer.ts).
				if (!next && fromAgent(details)) return details.cancel();
				onOpenChange(next);
			}}
			modal={false}
		>
			<Base.Portal container={container}>
				<div
					aria-hidden="true"
					className="pointer-events-none absolute inset-0 z-30 bg-scrim opacity-25"
				/>
				<Base.Popup className="absolute inset-y-0 end-0 z-30 flex w-[min(44rem,calc(100%-4rem))] flex-col border-hairline border-s bg-canvas-elevated shadow-[-1px_0_0_rgba(0,0,0,0.04),-24px_0_48px_-24px_rgba(0,0,0,0.12)] outline-none">
					<Base.Title className="sr-only">{title}</Base.Title>
					<div className="flex h-12 shrink-0 items-center gap-2 border-hairline border-b px-8">
						<div className="flex min-w-0 flex-1 items-center gap-2">{actions}</div>
						<Base.Close aria-label="Close" className={iconButton()}>
							<X aria-hidden="true" className="size-4" />
						</Base.Close>
					</div>
					<div className="flex flex-1 flex-col overflow-y-auto px-8 pt-6 pb-10">{children}</div>
				</Base.Popup>
			</Base.Portal>
		</Base.Root>
	);
}
