import { type AgentSource, type Mention, toast } from "@xsocial/ui";
import { useMemo } from "react";

import type { Desktop } from "@/desktop";
import { capture, type Page } from "@/page";
import { isWebPage } from "@/panel/agent/links";
import { ProposalInChat } from "@/panel/agent/proposal";
import { blocked, desktop } from "@/panel/connection";
import { openFromPanel } from "@/panel/opens";
import { activeTab, type Tab, useActiveTab } from "@/panel/tab";

/**
 * The mention that sends the page beside the panel with a message: "@" then "page" in the box
 * attaches it, as a chip with the page's title.
 */
const PAGE_MENTION = "page";

/**
 * How often an open agent reads its chat again, in milliseconds. The desktop window hears of each
 * change as it happens; the panel has no such event, so it asks often enough that the agent's tool
 * calls and answer show as they come, over the app's private channel, which costs next to
 * nothing.
 */
export const REFRESH_EVERY_MS = 1500;

/**
 * The connection whose app was found to work with this extension's version, so the version is
 * checked once per connection rather than on every read.
 */
let checkedConnection: Desktop | null = null;

/**
 * Reaches the app, once it has confirmed it works with this extension's version. Fails, saying
 * what to do, when the app can't be reached or doesn't.
 */
async function reachApp(): Promise<Desktop> {
	const connection = desktop();
	if (checkedConnection === connection) return connection;
	const blockReason = await blocked();
	if (blockReason?.state === "failed") throw new Error(blockReason.error);
	if (blockReason?.state === "outdated") throw new Error(blockReason.advice);
	checkedConnection = connection;
	return connection;
}

/**
 * Opens a link from an answer in a new tab. A LinkedIn page is marked as opened by the agent, so
 * its load counts as Xsocial's visit, and a profile asks first over the day's limit (opens.ts).
 * Anything but a web page is refused, saying so.
 */
async function openLink(url: string): Promise<void> {
	if (!isWebPage(url)) throw new Error(`Only web pages open from a chat: ${url}`);
	await openFromPanel({ url, origin: "agent", placement: "new" });
}

/**
 * Reads the page beside the panel as the message is sent, for a message the user attached it
 * to; null for one they didn't. Fails, saying why, when there is no page or it can't be read, so
 * the message isn't sent without the page it is about.
 */
async function readAttachedPage(mentions: string[]): Promise<Page | null> {
	if (!mentions.includes(PAGE_MENTION)) return null;
	const tab = await activeTab();
	if (tab.id === undefined) throw new Error("There is no page beside the panel to send");
	return capture(tab.id);
}

/** Offers "@page", named by the tab beside the panel, kept current as the user moves between tabs. */
function useMentions(): Mention[] {
	const tab = useActiveTab();
	return useMemo(() => [{ name: PAGE_MENTION, detail: nameTab(tab) }], [tab]);
}

/**
 * Names the page as the composer shows it: its title, else its address; null until the tab is
 * read.
 *
 *     { title: "Jane Doe | LinkedIn", url: "https://…" } → "Jane Doe | LinkedIn"
 *     { title: "", url: "https://example.com/" }        → "https://example.com/"
 */
function nameTab(tab: Tab | null): string | null {
	if (tab === null) return null;
	if (tab.title) return tab.title;
	if (tab.url) return tab.url;
	return null;
}

/**
 * The agent's chats as the panel reaches them: the desktop app's chat tools, read again every
 * REFRESH_EVERY_MS while the agent is open, with what goes wrong in a toast, as in the window. A
 * message the user attached @page to carries the page beside the panel, and any images they
 * attached.
 */
export const SOURCE: AgentSource = {
	chats: async () => (await reachApp()).chats(),
	startChat: async () => (await reachApp()).startChat(),
	chat: async (chatId) => (await reachApp()).chat(chatId),
	chatChanges: async (chatId, since) => (await reachApp()).chatChanges(chatId, since),
	sendMessage: async ({ chatId, text, proposalId, attachments, mentions, images, files }) => {
		const page = await readAttachedPage(mentions);
		return (await reachApp()).sendMessage({
			chatId,
			text,
			proposalId,
			attachments,
			page,
			images,
			files,
		});
	},
	messageImage: async (id) => (await reachApp()).messageImage(id),
	deleteChat: async (chatId) => (await reachApp()).deleteChat(chatId),
	searchReferences: async (search) => (await reachApp()).searchReferences(search),
	openLink,
	openFile: async (file) => (await reachApp()).openMessageFile(file),
	onChange: (listener) => {
		const timer = setInterval(listener, REFRESH_EVERY_MS);
		return () => clearInterval(timer);
	},
	report: toast,
	Proposal: ProposalInChat,
	// The panel has no advanced views: nothing more on a chat.
	ChatActions: () => null,
	// The panel can't move the window to a post or an idea: its cards only show them.
	open: null,
	useMentions,
};
