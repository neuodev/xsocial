import { Dialog as Base } from "@base-ui/react/dialog";
import { X } from "lucide-react";
import type { ReactNode } from "react";

import { iconButton } from "@/button";
import { fromAgent } from "@/layer";

// A file looked at whole, over the window: Linear's preview. Most of the window, the scrim at full
// strength around it (AGENTS.md, Design), so it never blends into what is under it, in dark mode
// too. Its bar names the file and says what it is (its size and type), holds the caller's actions
// (Download) and ×; the file fills the rest, centred.
//
//   ┌──────────────────────────────────────────────────────────────┐
//   │ deck.pdf  2.4 MB · application/pdf           [⤓]  [×]       │
//   ├──────────────────────────────────────────────────────────────┤
//   │                                                              │
//   │                 (the image, the video, the PDF)              │
//   │                                                              │
//   └──────────────────────────────────────────────────────────────┘
//
// Controlled, as `Dialog` is: the caller holds `open` and hears `onOpenChange(false)` when the user
// closes it (×, Escape, or a click on the scrim). `children` mount only while it is open, so a
// file is loaded only when looked at. Like `Dialog`, not modal to Base UI, so the Xsocial agent,
// floating above it, stays reachable, and working in it never closes it (layer.ts).
export function Viewer({
	open,
	onOpenChange,
	title,
	detail,
	actions,
	children,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	// The file's name.
	title: string;
	// What it is, in grey after its name: "2.4 MB · application/pdf".
	detail: string;
	// What its bar holds before ×.
	actions: ReactNode;
	children: ReactNode;
}) {
	return (
		<Base.Root
			open={open}
			onOpenChange={(next, details) => {
				if (!next && fromAgent(details)) return details.cancel();
				onOpenChange(next);
			}}
			modal={false}
		>
			<Base.Portal>
				<Base.Backdrop className="fixed inset-0 z-40 bg-scrim" />
				<Base.Popup className="fixed inset-6 z-50 flex flex-col overflow-hidden rounded-md border border-hairline bg-canvas-elevated shadow-whisper outline-none">
					<div className="flex h-12 shrink-0 items-center gap-2 border-hairline border-b px-4">
						<div className="flex min-w-0 flex-1 items-baseline gap-2">
							<Base.Title dir="auto" className="truncate text-label-sm text-ink">
								{title}
							</Base.Title>
							<span className="shrink-0 text-body-sm text-mute">{detail}</span>
						</div>
						{actions}
						<Base.Close aria-label="Close" className={iconButton()}>
							<X aria-hidden="true" className="size-4" />
						</Base.Close>
					</div>
					<div className="flex min-h-0 flex-1 items-center justify-center overflow-auto bg-canvas">
						{children}
					</div>
				</Base.Popup>
			</Base.Portal>
		</Base.Root>
	);
}
