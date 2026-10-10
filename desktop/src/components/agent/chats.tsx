import { Trash2 } from "lucide-react";

import { api, attempt, type Chat } from "@/api";
import { IconButton } from "@/components/common/button";
import { Skeleton } from "@/components/common/skeleton";
import { Unavailable } from "@/components/common/unavailable";
import { ago } from "@/format";
import { useCommand } from "@/hooks/command";

// The chats with the agent, the latest written in first: one to pick, or to delete.
export function Chats({
	current,
	onOpen,
}: {
	current: string | null;
	onOpen: (chatId: string | null) => void;
}) {
	const [chats] = useCommand(api.chats);
	if (chats.state === "loading") {
		return <Skeleton className="m-4 h-24" label="Loading the chats" />;
	}
	if (chats.state === "failed") return <Unavailable what="the chats" />;
	if (chats.data.length === 0) {
		return <p className="p-4 text-body-md text-mute">No chats yet.</p>;
	}
	return (
		<ul className="flex flex-1 flex-col overflow-y-auto p-2">
			{chats.data.map((chat) => (
				<ChatItem key={chat.id} chat={chat} current={chat.id === current} onOpen={onOpen} />
			))}
		</ul>
	);
}

// "Which leads posted today? · 5 min. ago", the open one on the soft grey.
function ChatItem({
	chat,
	current,
	onOpen,
}: {
	chat: Chat;
	current: boolean;
	onOpen: (chatId: string | null) => void;
}) {
	const background = current ? "bg-hairline-soft" : "hover:bg-hairline-soft";

	async function remove() {
		await attempt(() => api.deleteChat(chat.id));
		if (current) onOpen(null);
	}

	return (
		<li className={`flex items-center gap-2 rounded-sm ${background}`}>
			<button
				type="button"
				className="min-w-0 flex-1 cursor-pointer px-3 py-2 text-start"
				onClick={() => onOpen(chat.id)}
			>
				<span dir="auto" className="block truncate text-body-md text-ink">
					<Title chat={chat} />
				</span>
				<span className="text-body-sm text-mute">{ago(chat.updatedAt, Date.now())}</span>
			</button>
			<IconButton
				label="Delete this chat"
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={remove}
			/>
		</li>
	);
}

function Title({ chat }: { chat: Chat }) {
	if (chat.title === null) return <span className="text-mute">New chat</span>;
	return <>{chat.title}</>;
}
