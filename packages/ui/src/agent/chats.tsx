import type { Chat } from "@xsocial/common";
import { cva } from "class-variance-authority";
import { Trash2 } from "lucide-react";
import { useState } from "react";

import { byDay, type ChatDay, clockOf } from "@/agent/days";
import { toastFailure, useLoad, useSource } from "@/agent/source";
import { IconButton } from "@/button";
import { Skeleton } from "@/skeleton";
import { Unavailable } from "@/unavailable";

/**
 * The chats with the agent in a column (the agent's floating panel, the extension's side panel),
 * in place of the open one: the same list the page's chat picker drops down (picker.tsx), filling
 * the column and scrolling in it.
 */
export function Chats({
	current,
	onOpen,
}: {
	/** The chat open, if one is. */
	current: string | null;
	/** Opens a chat; null opens a new one. */
	onOpen: (chatId: string | null) => void;
}) {
	return (
		<div className="flex flex-1 flex-col overflow-y-auto p-1">
			<History current={current} onOpen={onOpen} />
		</div>
	);
}

/**
 * The earlier chats by day, Linear-style: each day's name small and grey over its chats, each a
 * compact row with its time at the end and its bin on hover; their shape while they load, and
 * "No history" before the first.
 *
 *   Today
 *   What did my leads post today?        6:02 PM
 *   Which proposals are waiting…    🗑   9:14 AM   ← hovered
 *   Yesterday
 *   Help me write notes about…           1:00 PM
 *
 * Deleting a chat is optimistic: it leaves the list at once (a new chat opening in its place if
 * it was open); refused, a toast says why and it is listed again.
 */
export function History({
	current,
	onOpen,
}: {
	/** The chat open, if one is. */
	current: string | null;
	/** Opens a chat; null opens a new one. */
	onOpen: (chatId: string | null) => void;
}) {
	const source = useSource();
	const chats = useLoad(() => source.chats());

	/** The chats deleted, hidden from then on; one refused is taken out again. */
	const [gone, setGone] = useState<ReadonlySet<string>>(new Set());

	/** Hides `chat` at once, opening a new chat if it was open, then deletes it. */
	async function remove(chat: Chat) {
		setGone((ids) => new Set(ids).add(chat.id));
		if (chat.id === current) onOpen(null);
		const removed = await toastFailure(source, source.deleteChat(chat.id));
		if (!removed) setGone((ids) => without(ids, chat.id));
	}

	if (chats.state === "loading") return <HistorySkeleton />;
	if (chats.state === "failed") return <Unavailable what="the chats" />;
	const shown = chats.data.filter((chat) => !gone.has(chat.id));
	if (shown.length === 0) return <Quiet text="No history" />;
	return (
		<>
			{byDay(shown, Date.now()).map((day) => (
				<DayGroup key={day.key} day={day} current={current} onOpen={onOpen} onRemove={remove} />
			))}
		</>
	);
}

/**
 * `ids` but `id`.
 *
 *   {a, b, c} without b → {a, c}
 */
function without(ids: ReadonlySet<string>, id: string): ReadonlySet<string> {
	const left = new Set(ids);
	left.delete(id);
	return left;
}

/** A line in grey in place of the chats: none yet. */
function Quiet({ text }: { text: string }) {
	return <p className="px-2.5 py-2 text-body-md text-mute">{text}</p>;
}

/**
 * One day's chats under its name, small and grey.
 *
 *   Today
 *   What did my leads post today?        6:02 PM
 */
function DayGroup({
	day,
	current,
	onOpen,
	onRemove,
}: {
	/** The day's name and its chats. */
	day: ChatDay;
	/** The chat open, if one is. */
	current: string | null;
	/** Opens a chat; null opens a new one. */
	onOpen: (chatId: string | null) => void;
	/** Deletes a chat. */
	onRemove: (chat: Chat) => void;
}) {
	return (
		<section aria-label={day.label} className="flex flex-col">
			<h3 className="px-2.5 pt-2 pb-1 text-body-sm text-mute">{day.label}</h3>
			<ul className="flex flex-col">
				{day.chats.map((chat) => (
					<ChatRow
						key={chat.id}
						chat={chat}
						current={chat.id === current}
						onOpen={onOpen}
						onRemove={onRemove}
					/>
				))}
			</ul>
		</section>
	);
}

/**
 * A chat's row: the open one on the soft grey, the others washed with it on hover or while
 * focused from the keyboard.
 */
const row = cva("group flex items-center gap-1 rounded-sm pe-1 transition-colors", {
	variants: {
		current: {
			true: "bg-hairline-soft",
			false: "hover:bg-hairline-soft has-[:focus-visible]:bg-hairline-soft",
		},
	},
});

/**
 * "What did my leads post today?  6:02 PM", the row opening the chat, its bin beside it on hover
 * or focus. Deleting the chat open opens a new chat in its place.
 */
function ChatRow({
	chat,
	current,
	onOpen,
	onRemove,
}: {
	chat: Chat;
	/** Whether it is the chat open. */
	current: boolean;
	/** Opens a chat; null opens a new one. */
	onOpen: (chatId: string | null) => void;
	/** Deletes a chat. */
	onRemove: (chat: Chat) => void;
}) {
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
					onClick={() => onRemove(chat)}
				/>
			</span>
		</li>
	);
}

/**
 * The chat's title, read in its own direction (an Arabic one right to left) but lined up on the
 * row's left edge like every other title (`text-left`, not `text-start`, which in an Arabic one
 * is its right, against the time), cut short with "…" past the row's width.
 *
 *   I want you to work with me on the…   21:14
 *   عايز تعليق ساخر: طب عرفوا ولا لسه    14:47
 */
function ChatTitle({ chat }: { chat: Chat }) {
	if (chat.title === null) {
		return <span className="min-w-0 flex-1 truncate text-mute">New chat</span>;
	}
	return (
		<span dir="auto" className="min-w-0 flex-1 truncate text-left">
			{chat.title}
		</span>
	);
}

/** The list's shape while it loads: a day's name, then a few rows. */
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
