import { safe } from "@xsocial/common";
import { type AgentState, CLOSED } from "@xsocial/ui";
import { type Dispatch, type SetStateAction, useEffect, useState } from "react";
import { z } from "zod";

import { recalled } from "@/hooks/remembered";

// The agent's panel's state (open or not, and its chat), the window's, opening at launch as the
// user left it: open if they kept it open when the app closed, on a new chat. Kept as the screen
// and its pages are (remembered.ts), in the webview's storage, read before the first paint so
// the panel never flashes shut first.
//
//   left open, app quit → relaunched: the panel open on a new chat
//   closed, app quit    → relaunched: the panel closed
//
// A `useState` like any other (the setter takes a function too, as `useAsk` gives it), which
// writes down whether the panel is open whenever that changes.
const KEY = "remembered:agent-open";

export function useAgentState(): [AgentState, Dispatch<SetStateAction<AgentState>>] {
	const [agent, setAgent] = useState<AgentState>(() => ({
		...CLOSED,
		open: recalled(KEY, z.boolean(), false),
	}));
	useEffect(() => {
		safe(() => localStorage.setItem(KEY, JSON.stringify(agent.open)));
	}, [agent.open]);
	return [agent, setAgent];
}
