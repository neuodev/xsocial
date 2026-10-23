import { Dialog as Base } from "@base-ui/react/dialog";
import { X } from "lucide-react";
import type { ReactNode } from "react";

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
// so what they load is loaded only when looked at. Base UI runs the behaviour: the focus trap,
// Escape, the scroll lock, and the dialog role named by its title.
//
// `size` is `large` (64rem, the default) for something to read, such as a transcript, and `small`
// (28rem) for a short form, such as joining an org.
export function Dialog({
	open,
	onOpenChange,
	title,
	description,
	size = "large",
	children,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	title: string;
	description?: string;
	size?: "small" | "large";
	children: ReactNode;
}) {
	return (
		<Base.Root open={open} onOpenChange={(next) => onOpenChange(next)}>
			<Base.Portal>
				<Base.Backdrop className="fixed inset-0 z-40 bg-scrim backdrop-blur-sm" />
				<Base.Popup
					data-size={size}
					className="fixed top-1/2 left-1/2 z-50 flex max-h-[85vh] w-[min(64rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-5 shadow-whisper data-[size=small]:w-[min(28rem,calc(100vw-2rem))]"
				>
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

function Description({ text }: { text: string | undefined }) {
	if (text === undefined) return null;
	return <Base.Description className="mt-1 text-body-sm text-mute">{text}</Base.Description>;
}
