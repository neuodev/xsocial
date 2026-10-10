import { createContext, useContext } from "react";

// Opens the Xsocial agent's panel (components/agent/panel.tsx) from anywhere in the window. With a
// draft, it opens on a new chat with the draft in the message box, for the user to edit and send:
// "Help me improve my notes about Jane Doe." Without, it opens on the chat the user was in.
export type Ask = (draft?: string) => void;

export const AgentContext = createContext<Ask | null>(null);

// `ask` from the App, which holds the panel; only components inside it can use this.
export function useAgent(): Ask {
	const ask = useContext(AgentContext);
	if (ask === null) throw new Error("useAgent must be used inside the App");
	return ask;
}
