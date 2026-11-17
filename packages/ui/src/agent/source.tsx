import {
	type Attachment,
	type Chat,
	type ChatChanges,
	type ChatSince,
	type ChatView,
	type Message,
	type MessageImage,
	type ReferableKind,
	type ReferencePage,
	safe,
} from "@xsocial/common";
import {
	type ComponentType,
	createContext,
	useContext,
	useEffect,
	useMemo,
	useRef,
	useState,
} from "react";

import type { FileToSend } from "@/agent/files";
import { coalesced } from "@/coalesce";
import { useLatest } from "@/latest";
import { onRetry } from "@/retry";

// An idea or a post a message references, as the app reads it when the message is sent and
// keeps its snapshot (`Attachment`) with it (`AttachmentRef` in packages/core/src/messages.rs).
export type AttachmentRef = { kind: ReferableKind; id: string };

// Where the agent's UI gets its chats, and what it does with what goes wrong: the one thing that
// differs between the desktop window (its commands, its `monitor-changed` event, its toasts) and
// the extension's panel (the app's MCP chat tools, read again on a timer, a notice). Everything
// else about the agent looks and works the same in both.
export type AgentSource = {
	// The chats, the latest written in first.
	chats: () => Promise<Chat[]>;
	startChat: () => Promise<Chat>;
	// A chat with its messages; null for an unknown id (deleted, perhaps from the other app). Read
	// once as it opens; after, only what changed (`chatChanges`).
	chat: (id: string) => Promise<ChatView | null>;
	// What changed in a chat since it was last read (`since`: the last message read, the tool
	// calls read while running): one or two messages as each answer and tool call comes, not the
	// whole chat again; null for a chat deleted meanwhile.
	chatChanges: (id: string, since: ChatSince) => Promise<ChatChanges | null>;
	// Writes in a chat, its references as markers in its text (reference.ts), with the names of
	// the mentions among them (`useMentions`), for the source to send what they refer to:
	// ["page"] sends the page beside the extension's panel; and the images the user attached,
	// shrunk to send (images.ts), which the agent sees. The agent's answer arrives later, which
	// `onChange` tells of.
	sendMessage: (message: {
		chatId: string;
		text: string;
		proposalId: string | null;
		// The ideas and posts it references, which the app reads and keeps with it as they stand.
		attachments: AttachmentRef[];
		mentions: string[];
		images: MessageImage[];
		// The files sent with it (any but images), in the order its text names them
		// (`@[Q3 deck.pdf](file:0)`, files.ts), which the app keeps with it for the agent to read.
		files: FileToSend[];
	}) => Promise<Message>;
	// An image sent with a message, by the id its message lists: its type and bytes, to show it.
	messageImage: (id: string) => Promise<MessageImage>;
	deleteChat: (id: string) => Promise<boolean>;
	// What "@" offers in the message box for what was typed after it: what holds its words, of
	// `kind` only, a page of 10 from `from` ("@leads jane"), or of every kind for none, as one page
	// (5 ideas and 5 posts, then 3 of each other kind once a word is typed).
	searchReferences: (search: {
		query: string;
		kind: ReferableKind | null;
		from: string | null;
	}) => Promise<ReferencePage>;
	// Opens a link from an answer in the browser.
	openLink: (url: string) => Promise<void>;
	// Opens a file sent with a message of the chat (by its id, from the message's `files`) in the
	// system's own app for it, on this computer; the app keeps it there first when it was sent
	// from another.
	openFile: (file: { chatId: string; fileId: string }) => Promise<void>;
	// Calls `listener` whenever the chats may have changed (an answer arriving, a tool the agent
	// called changing something); returns the function that stops it.
	onChange: (listener: () => void) => () => void;
	// Shows an error not tied to one part of the screen, in full: why a chat could not load, or a
	// message could not be sent.
	report: (error: string) => void;
	// A proposal a message carries, as its card in the app it is shown in.
	Proposal: ComponentType<{ proposalId: string }>;
	// Opens what a message references or a tool made (a post, an idea) where the app shows it: the
	// window's Content, on its draft's page or its idea's peek. Null where the app can't (the
	// extension's panel), whose cards then only show it.
	open: ((attachment: Attachment) => void) | null;
	// The app's own buttons on an open chat, in the agent's header before its own: the window's
	// Raw messages (with its advanced setting on); the extension's panel adds none.
	ChatActions: ComponentType<{ chatId: string }>;
	// A hook: what the user can attach to a message by typing "@" and picking it (mentions.ts),
	// kept current as what they refer to changes. The extension's panel offers "@page", the page
	// open beside it, which it sends with the message; the window offers none.
	useMentions: () => Mention[];
};

// Something a message can mention: its name, what follows "@" in the menu ("page"), and what it
// refers to now, which its chip shows ("Jane Doe | LinkedIn"); null while that is not known.
export type Mention = { name: string; detail: string | null };

const SourceContext = createContext<AgentSource | null>(null);

export const SourceProvider = SourceContext.Provider;

// The source the `Agent` around this component was given.
export function useSource(): AgentSource {
	const source = useContext(SourceContext);
	if (source === null) throw new Error("useSource must be used inside an Agent");
	return source;
}

// What a load has come to: on its way, failed (reported already), or its answer.
export type Loaded<T> =
	| { state: "loading" }
	| { state: "failed"; error: string }
	| { state: "ready"; data: T };

const LOADING = { state: "loading" } as const;

// Loads `load`'s answer, and loads it again whenever the source says something changed. A failure
// is reported once, in full, by the source; the part of the screen only shows its content is
// missing. Read again after a failure, it reports again only once it has loaded in between, so a
// panel that reads every second while the app is closed does not raise one error a second.
// Changes said while it loads bring one more load after it, not one each (coalesce.ts): an answer
// being written changes its chat every second or two.
//
// `key` names the inputs: `useLoad(() => source.chat(chatId), chatId)`. A new key loads afresh and
// shows loading meanwhile, rather than the previous key's answer.
export function useLoad<T>(load: () => Promise<T>, key = ""): Loaded<T> {
	const source = useSource();
	const [answer, setAnswer] = useState<{ key: string; loaded: Loaded<T> } | null>(null);

	// The latest `load` and source, so `reload` stays the same function across renders.
	const latestLoad = useLatest(load);
	const latestSource = useLatest(source);
	const failed = useRef(false);

	const reload = useMemo(
		() =>
			coalesced(async () => {
				const result = await safe(() => latestLoad.current());
				const error = result.error();
				if (error) {
					if (!failed.current) latestSource.current.report(error.message);
					failed.current = true;
					return setAnswer({ key, loaded: { state: "failed", error: error.message } });
				}
				failed.current = false;
				setAnswer({ key, loaded: { state: "ready", data: result.unwrap() } });
			}),
		[key, latestLoad, latestSource],
	);

	// Loaded at once and again on each change; and when the user asks to try again (retry.ts),
	// once it failed: as loading meanwhile, so the press shows it was heard.
	useEffect(() => {
		reload();
		const stopChanges = source.onChange(() => reload());
		const stopRetry = onRetry(() => {
			if (!failed.current) return;
			setAnswer(null);
			reload();
		});
		return () => {
			stopChanges();
			stopRetry();
		};
	}, [reload, source]);

	if (answer === null || answer.key !== key) return LOADING;
	return answer.loaded;
}

/**
 * Shows the failure of a command as the app's toast (`source.report`), once it settles; true when
 * it worked, false once the toast said why it didn't.
 *
 *   const removed = await toastFailure(source, source.deleteChat(chat.id));
 */
export async function toastFailure(source: AgentSource, command: Promise<unknown>) {
	const result = await safe(command);
	const error = result.error();
	if (error) source.report(error.message);
	return error === undefined;
}
