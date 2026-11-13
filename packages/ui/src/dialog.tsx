import { Dialog as Base } from "@base-ui/react/dialog";
import { cva } from "class-variance-authority";
import { ChevronRight, X } from "lucide-react";
import type { ReactNode } from "react";

import { fromAgent } from "@/layer";
import { Tooltip } from "@/tooltip";

// Linear's modal (DESIGN.md §7): a card 126px from the window's top, centred across it, over the
// scrim, on the raised surface (a step above the panel), with the popover's edge, rounded 21px and the modal's lift, coming in
// from 96% scale as it fades in. Its head is a path, Linear's "NEO › New issue": what it is in,
// as a chip, then its title, and the ×; then what it holds, scrolling past the window's height,
// its actions at its foot (Linear's: at the end of the row, the primary last), as a form's own.
//
//   ╭──────────────────────────────────────────────────────────────╮
//   │ (Leads) › Add leads                                      [×] │
//   │                                                              │
//   │ children                                                     │
//   │                                   (○ Add more) (+ Add leads) │
//   ╰──────────────────────────────────────────────────────────────╯
//
// Controlled: the caller holds `open` and its own trigger, and hears `onOpenChange(false)` when
// the user closes it (the ×, Escape, or a click outside). `children` mount only while it is open,
// so what they load is loaded only when looked at. Base UI runs the behaviour: Escape, closing on
// a press outside, and the dialog role named by its title. Not modal to Base UI, so the Xsocial
// agent, floating above it, stays reachable while it is open (layer.ts): its scrim still covers
// the window, a press on it still closes it, but the focus is not held inside it.
//
// `size` is `large` (64rem, the default) for something to read, such as a transcript; `medium`
// (750px, Linear's modal) for a form, such as a new issue or leads to add; and `small` (480px)
// for a short form, such as joining an org.
//
// `layer` is where it opens from (layer.ts): `window` (the default), under the agent, which
// floats above it; `agent`, opened from the agent itself (a chat's raw messages), so over it,
// its scrim dimming the agent too.
export function Dialog({
	open,
	onOpenChange,
	context,
	title,
	description,
	size = "large",
	layer = "window",
	children,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	// What it is in, the chip before its title: "Leads" in "Leads › Add leads"; none for a dialog
	// about the window as a whole.
	context?: string;
	title: string;
	description?: string;
	size?: "small" | "medium" | "large";
	layer?: "window" | "agent";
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
			<Base.Portal>
				<Base.Backdrop className={scrim({ layer })} />
				<Base.Popup data-size={size} className={card({ layer })}>
					<div className="flex h-8 items-center gap-2">
						<Context context={context} />
						<Base.Title className="min-w-0 flex-1 truncate text-body-md text-ink">
							{title}
						</Base.Title>
						<CloseButton />
					</div>
					<Description text={description} />
					<div className="min-h-0 flex-1 overflow-auto">{children}</div>
				</Base.Popup>
			</Base.Portal>
		</Base.Root>
	);
}

// The scrim and the card, each on its layer (layer.ts): under the agent (40, 50), or over it
// (64, 65).
const scrim = cva(
	"fixed inset-0 bg-scrim transition-opacity duration-200 data-[ending-style]:opacity-0 data-[starting-style]:opacity-0",
	{ variants: { layer: { window: "z-40", agent: "z-[64]" } } },
);

// The card: 126px from the top, never taller than the window leaves under it (126px above,
// 34px below: 160px), the widths of its sizes, and Linear's look; it comes in from 96% scale.
const card = cva(
	"fixed top-[126px] left-1/2 flex max-h-[calc(100vh-160px)] w-[min(64rem,calc(100vw-2rem))] -translate-x-1/2 flex-col gap-4 rounded-modal border border-popover-edge bg-raised px-5 py-4 text-fg-primary shadow-modal transition-[opacity,scale] duration-200 ease-out data-[ending-style]:scale-96 data-[ending-style]:opacity-0 data-[starting-style]:scale-96 data-[starting-style]:opacity-0 data-[size=medium]:w-[min(750px,calc(100vw-2rem))] data-[size=small]:w-[min(480px,calc(100vw-2rem))]",
	{ variants: { layer: { window: "z-50", agent: "z-[65]" } } },
);

// The ×, Linear's: a 32px circle around its 16px cross, filled with the menu's highlight grey on
// hover (lighter than the card, as Linear's), and under it, after a moment, "Close" with its key.
//
//   (×)
//   ┌──────────────────┐
//   │ Close  [Escape]  │
//   └──────────────────┘
function CloseButton() {
	return (
		<Tooltip label="Close" keys={["Escape"]} side="bottom">
			<Base.Close
				aria-label="Close"
				className="flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full text-mute transition-colors hover:bg-menu-highlight hover:text-ink [&_svg]:size-4"
			>
				<X aria-hidden="true" />
			</Base.Close>
		</Tooltip>
	);
}

// What it is in, Linear's team chip, then the path's chevron; nothing without one.
//
//   (Leads) ›
function Context({ context }: { context: string | undefined }) {
	if (context === undefined) return null;
	return (
		<>
			<span className="flex h-7 shrink-0 items-center rounded-full border border-popover-edge px-2.5 text-label-sm text-body">
				{context}
			</span>
			<ChevronRight aria-hidden="true" className="size-3.5 shrink-0 text-faint" />
		</>
	);
}

function Description({ text }: { text: string | undefined }) {
	if (text === undefined) return null;
	return <Base.Description className="-mt-2 text-body-sm text-mute">{text}</Base.Description>;
}
