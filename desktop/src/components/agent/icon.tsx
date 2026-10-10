import { Sparkles } from "lucide-react";

// The Xsocial agent's mark, in its launcher and on the buttons that open it. One place to change
// it; a file of its own, so a card that opens the agent need not import the panel.
export function AgentIcon() {
	return <Sparkles aria-hidden="true" className="size-5" />;
}
