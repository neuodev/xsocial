import { type AgentSource, toast } from "@xsocial/ui";

import type { Desktop } from "@/desktop";
import { isWebPage } from "@/panel/agent/links";
import { ProposalInChat } from "@/panel/agent/proposal";
import { blocked, desktop } from "@/panel/connection";
import { updateAdvice } from "@/versions";

// How often an open agent reads its chat again. The desktop window hears of each change as it
// happens; the panel has no such event, so it asks: often enough that the agent's tool calls and
// answer show as they come, over the app's private channel, which costs next to nothing.
export const REFRESH_EVERY = 1500;

// The connection whose app was found to work with this extension's version, so the version is
// checked once per connection rather than on every read.
let checked: Desktop | null = null;

// The app, once it has confirmed it works with this extension's version; fails, saying what to
// do, when it cannot be reached or does not.
async function app(): Promise<Desktop> {
	const connection = desktop();
	if (checked === connection) return connection;
	const stop = await blocked();
	if (stop?.state === "failed") throw new Error(stop.error);
	if (stop?.state === "outdated") throw new Error(updateAdvice(stop.versions));
	checked = connection;
	return connection;
}

// Opens a link from an answer in a new tab; anything but a web page is refused, saying so.
async function openLink(url: string): Promise<void> {
	if (!isWebPage(url)) throw new Error(`Only web pages open from a chat: ${url}`);
	await chrome.tabs.create({ url });
}

// The agent's chats as the panel reaches them: the desktop app's chat tools, read again every
// REFRESH_EVERY while the agent is open, with what goes wrong in a toast, as in the window.
export const SOURCE: AgentSource = {
	chats: async () => (await app()).chats(),
	startChat: async () => (await app()).startChat(),
	chat: async (chatId) => (await app()).chat(chatId),
	sendMessage: async (message) => (await app()).sendMessage(message),
	deleteChat: async (chatId) => (await app()).deleteChat(chatId),
	openLink,
	onChange: (listener) => {
		const timer = setInterval(listener, REFRESH_EVERY);
		return () => clearInterval(timer);
	},
	report: toast,
	Proposal: ProposalInChat,
};
