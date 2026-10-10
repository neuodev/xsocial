import { History, Plus, Sparkles, X } from "lucide-react";
import { useState } from "react";
import { api } from "@/api";
import { Chats } from "@/components/agent/chats";
import { Conversation } from "@/components/agent/conversation";
import { AgentIcon } from "@/components/agent/icon";
import { IconButton } from "@/components/common/button";
import { useCommand } from "@/hooks/command";

// Where the panel stands: open or not, on which chat (null: a new one, created when the user first
// sends), the draft its message box starts with, and the proposal attached to that first message
// (when the user asked to revise one). `draftKey` changes with every new draft, so asking twice
// with the same words still resets the box.
export type AgentState = {
	open: boolean;
	chatId: string | null;
	draft: string;
	proposalId: string | null;
	draftKey: number;
};

export const CLOSED: AgentState = {
	open: false,
	chatId: null,
	draft: "",
	proposalId: null,
	draftKey: 0,
};

// The Xsocial agent's panel: a column on the right of the window, over the screen, on every screen.
// It shows one chat at a time, or the list of chats to pick one from. The agent is Claude with
// every action and all the data the app has (src-tauri/src/assistant.rs).
export function AgentPanel({
	state,
	onChange,
}: {
	state: AgentState;
	onChange: (state: AgentState) => void;
}) {
	const [listing, setListing] = useState(false);
	if (!state.open) return <Launcher onOpen={() => onChange({ ...state, open: true })} />;

	function open(chatId: string | null) {
		setListing(false);
		onChange({ ...state, chatId, draft: "", proposalId: null, draftKey: state.draftKey + 1 });
	}

	return (
		<aside
			aria-label="Xsocial agent"
			className="fixed end-6 bottom-6 z-40 flex h-[min(40rem,calc(100vh-3rem))] w-[min(26rem,calc(100vw-3rem))] flex-col overflow-hidden rounded-lg border border-hairline bg-canvas-elevated shadow-[0_2px_2px_rgba(0,0,0,0.04),0_16px_32px_-8px_rgba(0,0,0,0.16)]"
		>
			<header className="flex items-center gap-2 border-hairline border-b px-4 py-3">
				<Sparkles aria-hidden="true" className="size-4 shrink-0 text-ink" />
				<ChatTitle chatId={listing ? null : state.chatId} listing={listing} />
				<div className="ms-auto flex shrink-0 items-center gap-1">
					<IconButton
						label="New chat"
						icon={<Plus aria-hidden="true" className="size-4" />}
						onClick={() => open(null)}
					/>
					<IconButton
						label="Earlier chats"
						icon={<History aria-hidden="true" className="size-4" />}
						onClick={() => setListing(!listing)}
					/>
					<IconButton
						label="Close"
						icon={<X aria-hidden="true" className="size-4" />}
						onClick={() => onChange({ ...state, open: false })}
					/>
				</div>
			</header>
			<Body
				listing={listing}
				state={state}
				onOpen={open}
				// The draft and the attached proposal belonged to the first message, now sent: the
				// chat it started opens with an empty box.
				onStarted={(chatId) => onChange({ ...state, chatId, draft: "", proposalId: null })}
			/>
		</aside>
	);
}

// The agent's button while its panel is closed: a black circle in the bottom right corner, on
// every screen, which opens the panel where the user left it.
function Launcher({ onOpen }: { onOpen: () => void }) {
	return (
		<button
			type="button"
			aria-label="Ask Xsocial"
			title="Ask Xsocial"
			className="fixed end-6 bottom-6 z-40 flex size-12 cursor-pointer items-center justify-center rounded-full bg-primary text-on-primary shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.16)] transition-colors hover:bg-primary/85"
			onClick={onOpen}
		>
			<AgentIcon />
		</button>
	);
}

// The header's title: the open chat's (the start of its first message), "New chat" before its
// first message, or "Chats" over the list of them.
function ChatTitle({ chatId, listing }: { chatId: string | null; listing: boolean }) {
	if (listing) return <Title text="Chats" />;
	if (chatId === null) return <Title text="New chat" />;
	return <SavedTitle chatId={chatId} />;
}

function SavedTitle({ chatId }: { chatId: string }) {
	const [view] = useCommand(() => api.chat(chatId), chatId);
	if (view.state !== "ready" || view.data === null || view.data.chat.title === null) {
		return <Title text="New chat" />;
	}
	return <Title text={view.data.chat.title} />;
}

function Title({ text }: { text: string }) {
	return (
		<h2 dir="auto" title={text} className="min-w-0 truncate text-label-sm text-ink">
			{text}
		</h2>
	);
}

function Body({
	listing,
	state,
	onOpen,
	onStarted,
}: {
	listing: boolean;
	state: AgentState;
	onOpen: (chatId: string | null) => void;
	onStarted: (chatId: string) => void;
}) {
	if (listing) return <Chats current={state.chatId} onOpen={onOpen} />;
	return (
		<Conversation
			key={`${state.chatId}-${state.draftKey}`}
			chatId={state.chatId}
			draft={state.draft}
			proposalId={state.proposalId}
			onStarted={onStarted}
		/>
	);
}
