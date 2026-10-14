import { Sparkles, X } from "lucide-react";

import { Agent, type AgentView, NEW_CHAT } from "@/agent/agent";
import type { AgentSource } from "@/agent/source";
import { IconButton } from "@/button";

// Where the panel stands: open or not, and the chat it shows.
export type AgentState = AgentView & { open: boolean };

export const CLOSED: AgentState = { ...NEW_CHAT, open: false };

// The Xsocial agent's mark, on its launcher and on the buttons that open it.
export function AgentIcon() {
	return <Sparkles aria-hidden="true" className="size-5" />;
}

// The Xsocial agent, within reach on every screen: a round button in the bottom right corner,
// which opens the agent in a column over the screen, where the user left it. The same in the
// desktop window and the extension's side panel, both holding `state` so other parts of them can
// open it (on a draft, or a proposal to revise).
export function AgentPanel({
	source,
	state,
	onChange,
}: {
	source: AgentSource;
	state: AgentState;
	onChange: (state: AgentState) => void;
}) {
	if (!state.open) return <Launcher onOpen={() => onChange({ ...state, open: true })} />;
	return (
		<aside
			aria-label="Xsocial agent"
			className="fixed end-6 bottom-6 z-40 flex h-[min(40rem,calc(100vh-3rem))] w-[min(26rem,calc(100vw-3rem))] flex-col overflow-hidden rounded-lg border border-hairline bg-canvas-elevated shadow-[0_2px_2px_rgba(0,0,0,0.04),0_16px_32px_-8px_rgba(0,0,0,0.16)]"
		>
			<Agent
				source={source}
				view={state}
				onChange={(view) => onChange({ ...view, open: true })}
				actions={
					<IconButton
						label="Close"
						icon={<X aria-hidden="true" className="size-4" />}
						onClick={() => onChange({ ...state, open: false })}
					/>
				}
			/>
		</aside>
	);
}

// The agent's button while its panel is closed: a black circle in the bottom right corner.
function Launcher({ onOpen }: { onOpen: () => void }) {
	return (
		<button
			type="button"
			aria-label="Ask Xsocial"
			title="Ask Xsocial"
			className="fixed end-6 bottom-6 z-40 flex size-12 cursor-pointer items-center justify-center rounded-full bg-primary text-on-primary shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.16)] transition-colors hover:bg-primary/85"
			onClick={onOpen}
		>
			<AgentIcon />
		</button>
	);
}
