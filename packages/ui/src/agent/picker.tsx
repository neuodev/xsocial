import { Popover } from "@base-ui/react/popover";
import type { Chat } from "@xsocial/common";
import { cva } from "class-variance-authority";
import { ChevronDown, Trash2 } from "lucide-react";
import { useState } from "react";

import { byDay, type ChatDay, clockOf } from "@/agent/days";
import { attempt, useLoad, useSource } from "@/agent/source";
import { IconButton } from "@/button";
import { Skeleton } from "@/skeleton";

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
				<Popover.Positioner align="start" sideOffset={4} className="z-50 outline-none">
					<Popover.Popup className="flex max-h-96 w-96 flex-col overflow-y-auto rounded-md border border-hairline bg-canvas-elevated p-1 text-body-md text-ink shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)] outline-none">
						<History current={current} onOpen={pick} />
					</Popover.Popup>
				</Popover.Positioner>
			</Popover.Portal>
		</Popover.Root>
	);
}

// The earlier chats, by day; their shape while they load, and "No history" before the first.
function History({
	current,
	onOpen,
}: {
	current: string | null;
	onOpen: (chatId: string | null) => void;
}) {
	const source = useSource();
	const chats = useLoad(() => source.chats());
	if (chats.state === "loading") return <HistorySkeleton />;
	if (chats.state === "failed") return <Quiet text="Could not load the chats." />;
	if (chats.data.length === 0) return <Quiet text="No history" />;
	return (
		<>
			{byDay(chats.data, Date.now()).map((day) => (
				<DayGroup key={day.key} day={day} current={current} onOpen={onOpen} />
			))}
		</>
	);
}

// A line in grey in place of the chats: none yet, or they could not load (reported already).
function Quiet({ text }: { text: string }) {
	return <p className="px-2.5 py-2 text-body-md text-mute">{text}</p>;
}

// One day's chats under its name, small and grey.
//
//   Today
//   What did my leads post today?        6:02 PM
function DayGroup({
	day,
	current,
	onOpen,
}: {
	day: ChatDay;
	current: string | null;
	onOpen: (chatId: string | null) => void;
}) {
	return (
		<section aria-label={day.label} className="flex flex-col">
			<h3 className="px-2.5 pt-2 pb-1 text-body-sm text-mute">{day.label}</h3>
			<ul className="flex flex-col">
				{day.chats.map((chat) => (
					<ChatRow key={chat.id} chat={chat} current={chat.id === current} onOpen={onOpen} />
				))}
			</ul>
		</section>
	);
}

// A chat's row: the open one on the soft grey, the others washed with it on hover or while
// focused from the keyboard.
const row = cva("group flex items-center gap-1 rounded-sm pe-1 transition-colors", {
	variants: {
		current: {
			true: "bg-hairline-soft",
			false: "hover:bg-hairline-soft has-[:focus-visible]:bg-hairline-soft",
		},
	},
});

// "What did my leads post today?  6:02 PM", the row opening the chat, its bin beside it on hover
// or focus. Deleting the chat open opens a new chat in its place.
function ChatRow({
	chat,
	current,
	onOpen,
}: {
	chat: Chat;
	current: boolean;
	onOpen: (chatId: string | null) => void;
}) {
	const source = useSource();

	async function remove() {
		const removed = await attempt(source, () => source.deleteChat(chat.id));
		if (removed && current) onOpen(null);
	}

	return (
		<li className={row({ current })}>
			<button
				type="button"
				aria-current={current ? "true" : undefined}
				className="flex h-8 min-w-0 flex-1 cursor-pointer items-center gap-3 ps-2.5 text-start focus-visible:outline-none"
				onClick={() => onOpen(chat.id)}
			>
				<ChatTitle chat={chat} />
				<time
					dateTime={new Date(chat.updatedAt).toISOString()}
					className="shrink-0 text-body-sm text-faint tabular-nums"
				>
					{clockOf(chat.updatedAt)}
				</time>
			</button>
			<span className="flex shrink-0 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
				<IconButton
					label="Delete this chat"
					size="sm"
					icon={<Trash2 aria-hidden="true" />}
					onClick={remove}
				/>
			</span>
		</li>
	);
}

function ChatTitle({ chat }: { chat: Chat }) {
	if (chat.title === null) {
		return <span className="min-w-0 flex-1 truncate text-mute">New chat</span>;
	}
	return (
		<span dir="auto" className="min-w-0 flex-1 truncate">
			{chat.title}
		</span>
	);
}

// The list's shape while it loads: a day's name, then a few rows.
function HistorySkeleton() {
	return (
		<div className="flex flex-col gap-2 px-2.5 py-2">
			<span className="sr-only">Loading the chats</span>
			<Skeleton className="h-3 w-12" />
			<Skeleton className="h-4 w-4/5" />
			<Skeleton className="h-4 w-3/5" />
		</div>
	);
}
