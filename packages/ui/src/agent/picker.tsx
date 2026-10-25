import { Popover } from "@base-ui/react/popover";
import { ChevronDown } from "lucide-react";
import { useState } from "react";

import { History } from "@/agent/chats";

// The chat open, and the earlier ones, as one control, Linear-style: a button naming the chat
// ("New chat" until it has a title), which drops down the chats by day, the latest first, to
// pick one, or to delete one (its bin showing on hover). "No history" before the first.
//
//   (New chat ▾)
//   ┌──────────────────────────────────┐
//   │ Today                            │
//   │ What did my leads post today?  6:02 PM │
//   │ Which proposals are waiting… 🗑  9:14 AM │  ← hovered
//   │ Yesterday                        │
//   │ Help me write notes about…  1:00 PM │
//   └──────────────────────────────────┘
//
// A popover rather than a menu, so a row's bin is a button of its own, reached with Tab. Base UI
// runs it: focus moves in and back, Escape or a click outside closes it. The chats load each time
// it opens, so they are never stale.
export function ChatPicker({
	title,
	current,
	onOpen,
}: {
	// The open chat's title; null for a new chat, or one without a title yet.
	title: string | null;
	current: string | null;
	onOpen: (chatId: string | null) => void;
}) {
	const [open, setOpen] = useState(false);
	const shown = title === null ? "New chat" : title;

	// Picking a chat, or deleting the one open, closes the list on what then shows.
	function pick(chatId: string | null) {
		setOpen(false);
		onOpen(chatId);
	}

	return (
		<Popover.Root open={open} onOpenChange={(next) => setOpen(next)}>
			<Popover.Trigger
				aria-label={`${shown}, earlier chats`}
				className="flex h-8 max-w-80 cursor-pointer items-center gap-1.5 rounded-sm px-2.5 text-label-sm text-ink transition-colors hover:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link data-popup-open:bg-hairline-soft"
			>
				<span dir="auto" className="min-w-0 truncate">
					{shown}
				</span>
				<ChevronDown aria-hidden="true" className="size-4 shrink-0 text-mute" />
			</Popover.Trigger>
			<Popover.Portal>
				<Popover.Positioner align="start" sideOffset={4} className="z-[70] outline-none">
					<Popover.Popup className="flex max-h-96 w-96 flex-col overflow-y-auto rounded-md border border-hairline bg-canvas-elevated p-1 text-body-md text-ink shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)] outline-none">
						<History current={current} onOpen={pick} />
					</Popover.Popup>
				</Popover.Positioner>
			</Popover.Portal>
		</Popover.Root>
	);
}
