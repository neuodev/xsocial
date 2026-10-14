import { History, Plus, Sparkles } from "lucide-react";
import { type ReactNode, useState } from "react";

import { Chats } from "@/agent/chats";
import { Conversation } from "@/agent/conversation";
import { type AgentSource, SourceProvider, useLoad, useSource } from "@/agent/source";
import { IconButton } from "@/button";

// Which chat the agent shows (null: a new one, created when the user first sends), the draft its
// message box starts with, and the proposal attached to that first message (when the user asked to
// revise one). `draftKey` changes with every new draft, so asking twice with the same words still
// resets the box.
export type AgentView = {
	chatId: string | null;
	draft: string;
	proposalId: string | null;
	draftKey: number;
};

export const NEW_CHAT: AgentView = { chatId: null, draft: "", proposalId: null, draftKey: 0 };

// The Xsocial agent: Claude with every action and all the data the desktop app has
// (src-tauri/src/assistant.rs), the same chats in the desktop window and the extension's panel.
// A header (the chat's title, a new chat, the earlier chats, then the app's own `actions`), then
// one chat, or the list of chats to pick one from. It fills the box it is put in, which each app
// sizes: a floating column in the window, the whole side panel in Chrome.
export function Agent({
	source,
	view,
	onChange,
	actions,
}: {
	source: AgentSource;
	view: AgentView;
	onChange: (view: AgentView) => void;
	actions?: ReactNode;
}) {
	const [listing, setListing] = useState(false);

	function open(chatId: string | null) {
		setListing(false);
		onChange({ chatId, draft: "", proposalId: null, draftKey: view.draftKey + 1 });
	}

	return (
		<SourceProvider value={source}>
			<header className="flex items-center gap-2 border-hairline border-b px-4 py-3">
				<Sparkles aria-hidden="true" className="size-4 shrink-0 text-ink" />
				<ChatTitle chatId={view.chatId} listing={listing} />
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
					{actions}
				</div>
			</header>
			<Body
				listing={listing}
				view={view}
				onOpen={open}
				// The draft and the attached proposal belonged to the first message, now sent: the
				// chat it started opens with an empty box.
				onStarted={(chatId) => onChange({ ...view, chatId, draft: "", proposalId: null })}
			/>
		</SourceProvider>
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
	const source = useSource();
	const view = useLoad(() => source.chat(chatId), chatId);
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
	view,
	onOpen,
	onStarted,
}: {
	listing: boolean;
	view: AgentView;
	onOpen: (chatId: string | null) => void;
	onStarted: (chatId: string) => void;
}) {
	if (listing) return <Chats current={view.chatId} onOpen={onOpen} />;
	return (
		<Conversation
			key={`${view.chatId}-${view.draftKey}`}
			chatId={view.chatId}
			draft={view.draft}
			proposalId={view.proposalId}
			onStarted={onStarted}
		/>
	);
}
