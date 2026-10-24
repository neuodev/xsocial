import { listen } from "@tauri-apps/api/event";
import type { AgentSource, Mention } from "@xsocial/ui";

import { api } from "@/api";
import { ProposalInChat } from "@/components/agent/proposal";
import { CHANGED } from "@/hooks/command";
import { toast } from "@/toasts";

// The agent's chats as the window reaches them: the native side's commands, read again on its
// `monitor-changed` event (which an answer arriving, or a tool the agent called, emits), with
// what goes wrong in a toast and a proposal as the window's own card.
export const SOURCE: AgentSource = {
	chats: api.chats,
	startChat: api.startChat,
	chat: api.chat,
	// The window offers no mentions, so there are none to send; the images go as they are.
	sendMessage: ({ chatId, text, proposalId, images }) =>
		api.sendMessage({ chatId, text, proposalId, images }),
	messageImage: api.messageImage,
	deleteChat: api.deleteChat,
	openLink: async (url) => {
		await api.openLink(url);
	},
	onChange: (listener) => {
		const unlisten = listen(CHANGED, () => listener());
		return () => {
			unlisten.then((stop) => stop());
		};
	},
	report: toast,
	Proposal: ProposalInChat,
	// The window has no page beside it to mention.
	useMentions: () => NONE,
};

// The same empty list on every render, so nothing reading it re-renders for a new one.
const NONE: Mention[] = [];
