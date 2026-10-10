import { createContext, useContext } from "react";

// What to open the agent's panel with: a draft for the message box, and a proposal to attach to
// the message (shown as its card, and given to the agent in full) when the user asks to revise
// one.
export type AskRequest = { draft: string; proposalId: string | null };

// Opens the Xsocial agent's panel (components/agent/panel.tsx) from anywhere in the window. With a
// request, it opens on a new chat with the draft in the message box and the proposal attached,
// for the user to edit and send: "Help me improve my notes about Jane Doe." Without, it opens on
// the chat the user was in.
export type Ask = (request?: AskRequest) => void;

export const AgentContext = createContext<Ask | null>(null);

// `ask` from the App, which holds the panel; only components inside it can use this.
export function useAgent(): Ask {
	const ask = useContext(AgentContext);
	if (ask === null) throw new Error("useAgent must be used inside the App");
	return ask;
}
