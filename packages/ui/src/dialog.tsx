import { Dialog as Base } from "@base-ui/react/dialog";
import { cva } from "class-variance-authority";
import { X } from "lucide-react";
import type { ReactNode } from "react";

import { fromAgent } from "@/layer";

// A modal card over the window, dimmed by the scrim token and blurred so the card stands out in
// either theme, for a look at something too large for its place, such as a proposal's
// transcript:
//
//   ┌──────────────────────────────────────────────┐
//   │ Transcript                               [×] │
//   │ What the AI engine was given and did.        │
//   │ ┌──────────────────────────────────────────┐ │
//   │ │ children, scrolling past the window's    │ │
//   │ │ height                                    │ │
//   │ └──────────────────────────────────────────┘ │
//   └──────────────────────────────────────────────┘
//
// Controlled: the caller holds `open` and its own trigger, and hears `onOpenChange(false)` when
// the user closes it (the ×, Escape, or a click outside). `children` mount only while it is open,
// so what they load is loaded only when looked at. Base UI runs the behaviour: Escape, closing on
// a press outside, and the dialog role named by its title. Not modal to Base UI, so the Xsocial
// agent, floating above it, stays reachable while it is open (layer.ts): its scrim still covers
// the window, a press on it still closes it, but the focus is not held inside it.
//
// `size` is `large` (64rem, the default) for something to read, such as a transcript; `medium`
// (40rem) for a form with a row of properties, such as a new issue; and `small` (28rem) for a
// short form, such as joining an org.
//
// `layer` is where it opens from (layer.ts): `window` (the default), under the agent, which
// floats above it; `agent`, opened from the agent itself (a chat's raw messages), so over it,
// its scrim dimming the agent too.
export function Dialog({
	open,
	onOpenChange,
	title,
	description,
	size = "large",
	layer = "window",
	children,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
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
					<div className="flex items-start gap-3">
						<div className="min-w-0 flex-1">
							<Base.Title className="text-heading-md text-ink">{title}</Base.Title>
							<Description text={description} />
						</div>
						<Base.Close
							aria-label="Close"
							className="flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full text-mute hover:bg-hairline-soft hover:text-ink [&_svg]:size-4"
						>
							<X aria-hidden="true" />
						</Base.Close>
					</div>
					<div className="min-h-0 flex-1 overflow-auto">{children}</div>
				</Base.Popup>
			</Base.Portal>
		</Base.Root>
	);
}

// The scrim and the card, each on its layer (layer.ts): under the agent (40, 50), or over it
// (64, 65), opened from it.
const scrim = cva("fixed inset-0 bg-scrim backdrop-blur-sm", {
	variants: { layer: { window: "z-40", agent: "z-[64]" } },
});

const card = cva(
	"fixed top-1/2 left-1/2 flex max-h-[85vh] w-[min(64rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-5 shadow-whisper data-[size=medium]:w-[min(40rem,calc(100vw-2rem))] data-[size=small]:w-[min(28rem,calc(100vw-2rem))]",
	{ variants: { layer: { window: "z-50", agent: "z-[65]" } } },
);

function Description({ text }: { text: string | undefined }) {
	if (text === undefined) return null;
	return <Base.Description className="mt-1 text-body-sm text-mute">{text}</Base.Description>;
}
