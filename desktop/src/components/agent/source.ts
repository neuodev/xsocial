import { ChatIdSchema } from "@xsocial/common";
import type { AgentSource, Mention } from "@xsocial/ui";

import { api } from "@/api";
import { ALL_BUT_EVERYTHING } from "@/changes";
import { ProposalInChat } from "@/components/agent/proposal";
import { RawMessages } from "@/components/agent/raw";
import { onChanged } from "@/hooks/pages";
import { show } from "@/showing";
import { toast } from "@/toasts";

// The agent's chats as the window reaches them: the native side's commands, read again on its
// `monitor-changed` event (which an answer arriving, or a tool the agent called, emits), with
// what goes wrong in a toast and a proposal as the window's own card.
export const SOURCE: AgentSource = {
	chats: api.chats,
	startChat: api.startChat,
	// The agent's UI passes a chat's id as a plain string: branded here, where it enters the window.
	chat: (id) => api.chat(ChatIdSchema.parse(id)),
	// The window offers no mentions, so there are none to send; the ideas and posts referenced,
	// the images and the files go as they are.
	sendMessage: ({ chatId, text, proposalId, attachments, images, files }) =>
		api.sendMessage({ chatId, text, proposalId, attachments, images, files }),
	messageImage: api.messageImage,
	deleteChat: (id) => api.deleteChat(ChatIdSchema.parse(id)),
	searchReferences: api.searchReferences,
	openLink: async (url) => {
		await api.openLink(url);
	},
	openFile: async ({ chatId, fileId }) => {
		await api.openMessageFile({ chatId: ChatIdSchema.parse(chatId), fileId });
	},
	// The agent's loaders show the chats alone (a proposal's card loads itself): every other
	// change, the extension recording a lead's activity, leaves them.
	onChange: (listener) => onChanged(listener, NOT_CHATS),
	report: toast,
	Proposal: ProposalInChat,
	// A chat's raw messages, with the advanced setting on.
	ChatActions: RawMessages,
	// A card's post or idea, opened in Content (showing.ts).
	open: show,
	// The window has no page beside it to mention.
	useMentions: () => NONE,
};

// The same empty list on every render, so nothing reading it re-renders for a new one.
const NONE: Mention[] = [];

// Every topic but the chats (and "everything", which no list skips).
const NOT_CHATS = ALL_BUT_EVERYTHING.filter((topic) => topic !== "chats");
