import type { ChatView } from "@xsocial/common";
import { History, SquarePen } from "lucide-react";
import { type ComponentType, type KeyboardEvent, type ReactNode, useState } from "react";

import { Chats } from "@/agent/chats";
import { Conversation } from "@/agent/conversation";
import { AgentIcon } from "@/agent/icon";
import { OpenChatContext, useOpenChat } from "@/agent/opened";
import { ChatPicker } from "@/agent/picker";
import { isMac, isShortcut, keysOf } from "@/agent/shortcut";
import { type AgentSource, type Loaded, SourceProvider, useSource } from "@/agent/source";
import { IconButton } from "@/button";

// Whether this computer is a Mac, for ⌘N (Ctrl+N elsewhere) and the keys New chat's tooltip shows.
const MAC = isMac(navigator.userAgent);

// Which chat the agent shows (null: a new one, created when the user first sends), the draft its
// message box starts with (what it references in it, as markers: reference.ts), and the proposal
// attached to that first message (when the user asked to revise one). `draftKey` changes with
// every new draft, so asking twice with the same words still resets the box.
export type AgentView = {
	chatId: string | null;
	draft: string;
	proposalId: string | null;
	draftKey: number;
};

export const NEW_CHAT: AgentView = {
	chatId: null,
	draft: "",
	proposalId: null,
	draftKey: 0,
};

// How the agent is laid out in the box it is given:
// - "column": narrow, everything edge to edge, the box to write in under the messages, the
//   earlier chats a list in its place (the extension's side panel);
// - "page": a whole screen, Linear-style: a new chat opens on a heading, the box and examples in
//   the middle; a chat's messages sit in a centred column of reading width over the box; the
//   earlier chats drop down from the chat's name (the window's Agent screen).
export type AgentLayout = "column" | "page";

// The agent's header, as the app draws it:
// - `title`: what is open (the chat's title, "Chats" over the list of them, null for a new chat
//   or one without a title yet), for a column's header;
// - `picker`: the open chat's name dropping down the earlier chats (picker.tsx), for a page's;
// - `actions`: the agent's buttons (New chat, and in a column Earlier chats), the app's after;
// - `onNew`: opens a new chat, for anything else in the app's header to do so (the window's
//   "Agent", at the start of its bar's path).
export type AgentBarProps = {
	title: string | null;
	picker: ReactNode;
	actions: ReactNode;
	onNew: () => void;
};

// The Xsocial agent: Claude with every action and all the data the desktop app has
// (src-tauri/src/assistant.rs), the same chats in the desktop window and the extension's panel.
// A header (`Bar`), then one chat, or in a column the list of chats to pick one from. It fills the
// box it is put in, which each app sizes, laid out for it by `layout`: the whole side panel in
// Chrome, a whole screen in the window, whose header is the window's own bar.
export function Agent({
	source,
	view,
	onChange,
	actions,
	layout = "column",
	Bar = ColumnBar,
}: {
	source: AgentSource;
	view: AgentView;
	onChange: (view: AgentView) => void;
	actions?: ReactNode;
	layout?: AgentLayout;
	Bar?: ComponentType<AgentBarProps>;
}) {
	return (
		<SourceProvider value={source}>
			<Shell view={view} onChange={onChange} actions={actions} layout={layout} Bar={Bar} />
		</SourceProvider>
	);
}

// The agent inside its source (`Agent`): the header, and the chat or the list under it.
function Shell({
	view,
	onChange,
	actions,
	layout,
	Bar,
}: {
	view: AgentView;
	onChange: (view: AgentView) => void;
	actions: ReactNode;
	layout: AgentLayout;
	Bar: ComponentType<AgentBarProps>;
}) {
	const [listing, setListing] = useState(false);
	// The chat open, read once here for the header's title and the conversation (opened.ts).
	const opened = useOpenChat(view.chatId);
	const title = titleOf(opened);

	function open(chatId: string | null) {
		setListing(false);
		onChange({
			chatId,
			draft: "",
			proposalId: null,
			draftKey: view.draftKey + 1,
		});
	}

	return (
		<NewChatKey onNew={() => open(null)}>
			<Bar
				title={listing ? "Chats" : title}
				picker={<ChatPicker title={title} current={view.chatId} onOpen={open} />}
				onNew={() => open(null)}
				actions={
					<>
						<OpenChatActions chatId={view.chatId} listing={listing} />
						<NewChat fresh={view.chatId === null && !listing} onNew={() => open(null)} />
						<EarlierChats layout={layout} onToggle={() => setListing(!listing)} />
						{actions}
					</>
				}
			/>
			<OpenChatContext.Provider value={opened}>
				<Body
					listing={listing}
					view={view}
					layout={layout}
					onOpen={open}
					// The draft and what it was about (a proposal, an idea, a post) belonged to the first
					// message, now sent: the chat it started opens with an empty box.
					onStarted={(chatId) => onChange({ ...view, chatId, draft: "", proposalId: null })}
				/>
			</OpenChatContext.Provider>
		</NewChatKey>
	);
}

// ⌘N (Ctrl+N off a Mac) pressed with the focus anywhere in the agent, its message box above all,
// starts a new chat, as New chat does: the chat open, or the list of chats, gives way to an empty
// one, its box focused. Only within the agent: elsewhere ⌘N stays the screen's own. A box of no
// layout of its own (`contents`), so the agent's parts stay laid out by what holds them; keys
// pressed in a part drawn elsewhere (the window's bar, through a portal) reach it all the same.
function NewChatKey({ onNew, children }: { onNew: () => void; children: ReactNode }) {
	function keys(event: KeyboardEvent<HTMLDivElement>) {
		if (!isShortcut(event, MAC, "n")) return;
		event.preventDefault();
		onNew();
	}
	return (
		// biome-ignore lint/a11y/noStaticElementInteractions: a shortcut for what the agent holds; New chat is its button.
		<div onKeyDown={keys} className="contents">
			{children}
		</div>
	);
}

/**
 * The open chat's title (the start of its first message) once it loads; null for a new chat, or
 * one without a title yet.
 */
function titleOf(opened: Loaded<ChatView | null>): string | null {
	if (opened.state !== "ready" || opened.data === null) return null;
	return opened.data.chat.title;
}

// The app's own buttons on the chat open (the source's `ChatActions`); none on a new chat, which
// has nothing yet, or over the list of chats.
function OpenChatActions({ chatId, listing }: { chatId: string | null; listing: boolean }) {
	const { ChatActions } = useSource();
	if (chatId === null || listing) return null;
	return <ChatActions chatId={chatId} />;
}

// Starts a new chat, as ⌘N in the agent does (`NewChatKey`); not shown on a new chat already,
// where it would change nothing.
function NewChat({ fresh, onNew }: { fresh: boolean; onNew: () => void }) {
	if (fresh) return null;
	return (
		<IconButton
			label="New chat"
			keys={keysOf(MAC, "n")}
			icon={<SquarePen aria-hidden="true" className="size-4" />}
			onClick={onNew}
		/>
	);
}

// Shows the earlier chats in place of the open one, in a column; a page has its picker instead.
function EarlierChats({ layout, onToggle }: { layout: AgentLayout; onToggle: () => void }) {
	if (layout === "page") return null;
	return (
		<IconButton
			label="Earlier chats"
			icon={<History aria-hidden="true" className="size-4" />}
			onClick={onToggle}
		/>
	);
}

// The header of the agent in a column: its mark, what is open ("New chat" until it has a title),
// and the buttons at the end. 48px tall (`h-12`), as the window's bar beside it (frame.tsx), so
// docked, their lines under them meet; its 32px buttons centred in it.
//
//   ↖ Which leads posted today?              ✎ ⟲ ✕
function ColumnBar({ title, actions }: AgentBarProps) {
	const text = title === null ? "New chat" : title;
	return (
		<header className="flex h-12 shrink-0 items-center gap-2 border-hairline border-b px-4">
			<AgentIcon className="size-4 shrink-0 text-ink" />
			<h2 dir="auto" title={text} className="min-w-0 truncate text-label-sm text-ink">
				{text}
			</h2>
			<div className="ms-auto flex shrink-0 items-center gap-1">{actions}</div>
		</header>
	);
}

function Body({
	listing,
	view,
	layout,
	onOpen,
	onStarted,
}: {
	listing: boolean;
	view: AgentView;
	layout: AgentLayout;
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
			layout={layout}
			onStarted={onStarted}
		/>
	);
}
