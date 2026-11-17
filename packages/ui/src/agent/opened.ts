import { type ChatChanges, type ChatSince, type ChatView, safe } from "@xsocial/common";
import { createContext, useContext, useEffect, useMemo, useRef, useState } from "react";
import { filter, last, map } from "remeda";

import { type AgentSource, type Loaded, useSource } from "@/agent/source";
import { coalesced } from "@/coalesce";
import { useLatest } from "@/latest";
import { onRetry } from "@/retry";

const LOADING = { state: "loading" } as const;

/** No chat open: a new one, created as its first message is sent. */
const NO_CHAT = { state: "ready", data: null } as const;

/**
 * What a reader of `view` already has, to read only what changed since: its last message, and
 * its tool calls still running, which a tool's end changes in place.
 *
 *   [m1, t2 running, t3 done] → { after: "t3", refresh: ["t2"] }
 *   []                        → { after: null, refresh: [] }
 */
export function sinceOf(view: ChatView): ChatSince {
	const lastMessage = last(view.messages);
	return {
		after: lastMessage === undefined ? null : lastMessage.id,
		refresh: map(
			filter(view.messages, (message) => message.toolStatus === "running"),
			(message) => message.id,
		),
	};
}

/**
 * `view` with `changes` merged in: each message read again in its place, as it stands now; each
 * new one after the last, in order; the chat (its title) and whether Claude is answering as they
 * stand now.
 *
 *   [m1, t2 running] + { t2 done, m3 } → [m1, t2 done, m3]
 */
export function merged(view: ChatView, changes: ChatChanges): ChatView {
	const changedById = new Map(changes.messages.map((message) => [message.id, message]));
	const kept = map(view.messages, (message) => changedById.get(message.id) ?? message);
	const keptIds = new Set(view.messages.map((message) => message.id));
	const added = filter(changes.messages, (message) => !keptIds.has(message.id));
	return { chat: changes.chat, messages: [...kept, ...added], answering: changes.answering };
}

/**
 * The chat open, `chatId` (null for a new chat: nothing to load), read whole as it opens, then
 * kept up to date as the source says something changed: only what changed since is read
 * (`chatChanges`), the answer's or the tool call's one or two messages, merged into what was
 * read, rather than the whole chat again with every tool the agent calls. A failure is reported
 * once, in full, by the source, as `useLoad` does; read again after one, the chat is read whole.
 */
export function useOpenChat(chatId: string | null): Loaded<ChatView | null> {
	const source = useSource();
	const key = chatId ?? "";
	const [opened, setOpened] = useState<{
		key: string;
		loaded: Loaded<ChatView | null>;
	} | null>(null);

	// The latest of each, so `reload` stays the same function across renders and reads what it
	// had when it runs, not when it was made.
	const latestOpened = useLatest(opened);
	const latestSource = useLatest(source);
	const failed = useRef(false);

	const reload = useMemo(
		() =>
			coalesced(async () => {
				if (chatId === null) return setOpened({ key, loaded: NO_CHAT });
				const had = viewOf(latestOpened.current, key);
				const result = await safe(() => readOpened({ source: latestSource.current, chatId, had }));
				const error = result.error();
				if (error) {
					if (!failed.current) latestSource.current.report(error.message);
					failed.current = true;
					return setOpened({ key, loaded: { state: "failed", error: error.message } });
				}
				failed.current = false;
				setOpened({ key, loaded: { state: "ready", data: result.unwrap() } });
			}),
		[chatId, key, latestOpened, latestSource],
	);

	// Read at once and again on each change; and when the user asks to try again (retry.ts), once
	// it failed: as loading meanwhile, so the press shows it was heard.
	useEffect(() => {
		reload();
		const stopChanges = source.onChange(() => reload());
		const stopRetry = onRetry(() => {
			if (!failed.current) return;
			setOpened(null);
			reload();
		});
		return () => {
			stopChanges();
			stopRetry();
		};
	}, [reload, source]);

	if (opened === null || opened.key !== key) return LOADING;
	return opened.loaded;
}

/** The chat read for `key` when it is the one open and loaded; null otherwise. */
function viewOf(
	opened: { key: string; loaded: Loaded<ChatView | null> } | null,
	key: string,
): ChatView | null {
	if (opened === null || opened.key !== key) return null;
	if (opened.loaded.state !== "ready") return null;
	return opened.loaded.data;
}

/**
 * The chat as it stands now: read whole when nothing of it was read (`had` null), else what
 * changed since merged into `had`; null for a chat deleted meanwhile.
 */
async function readOpened({
	source,
	chatId,
	had,
}: {
	source: AgentSource;
	chatId: string;
	had: ChatView | null;
}): Promise<ChatView | null> {
	if (had === null) return source.chat(chatId);
	const changes = await source.chatChanges(chatId, sinceOf(had));
	if (changes === null) return null;
	return merged(had, changes);
}

/**
 * The chat open, as the agent read it (`useOpenChat`, in agent.tsx's `Shell`), for its parts to
 * share one read of it: its title in the header, its messages in the conversation.
 */
export const OpenChatContext = createContext<Loaded<ChatView | null>>(LOADING);

/** The chat open, as the agent read it. */
export function useOpenedChat(): Loaded<ChatView | null> {
	return useContext(OpenChatContext);
}
