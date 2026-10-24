import { cva } from "class-variance-authority";
import { X } from "lucide-react";

import { Agent, type AgentView, NEW_CHAT } from "@/agent/agent";
import { AgentIcon } from "@/agent/icon";
import type { AgentSource } from "@/agent/source";
import { IconButton } from "@/button";

// Where the panel stands: open or not, and the chat it shows.
export type AgentState = AgentView & { open: boolean };

export const CLOSED: AgentState = { ...NEW_CHAT, open: false };

// The Xsocial agent, within reach on every screen, Linear-style: "↖ Agent", a quiet button the
// app places at its foot's right end (the window's 40px strip under its panel, the extension's
// under its view), always shown, which opens the agent and closes it again. Open, the agent is a
// column floating in the bottom right corner just over that strip, where the user left it. The
// same in the desktop window and the extension's side panel, both holding `state` so other parts
// of them can open it (on a draft, or a proposal to revise).
//
//   ┌──────────────┐
//   │ the agent    │
//   └──────────────┘
//          ↖ Agent    ← in ink while it is open
export function AgentPanel({
	source,
	state,
	onChange,
}: {
	source: AgentSource;
	state: AgentState;
	onChange: (state: AgentState) => void;
}) {
	return (
		<>
			<Launcher open={state.open} onToggle={() => onChange({ ...state, open: !state.open })} />
			<Column source={source} state={state} onChange={onChange} />
		</>
	);
}

// The agent open, floating over the screen, its edges on the window's panel's: 8px in from the
// right edge and 40px up, on the top of the 40px strip that holds its button, as the panel's
// foot is; 26rem wide and 40rem tall, less where the window is smaller (its height less the 40px
// under it and 8px over it, the panel's own top: 48px = 3rem). Nothing while it is closed.
function Column({
	source,
	state,
	onChange,
}: {
	source: AgentSource;
	state: AgentState;
	onChange: (state: AgentState) => void;
}) {
	if (!state.open) return null;
	return (
		<aside
			aria-label="Xsocial agent"
			className="fixed end-2 bottom-10 z-40 flex h-[min(40rem,calc(100vh-3rem))] w-[min(26rem,calc(100vw-1rem))] flex-col overflow-hidden rounded-lg border border-hairline bg-canvas-elevated shadow-[0_2px_2px_rgba(0,0,0,0.04),0_16px_32px_-8px_rgba(0,0,0,0.16)]"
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

// The agent's button, Linear's: its mark and "Agent", on no fill, where the app puts it; in the
// muted grey, in ink on hover and while the agent is open, which pressing it again closes.
//
//   ↖ Agent
const launcher = cva(
	"flex h-8 cursor-pointer items-center gap-1.5 rounded-sm px-2 text-label-sm transition-colors hover:text-ink focus-visible:outline-2 focus-visible:outline-link",
	{ variants: { open: { true: "text-ink", false: "text-mute" } } },
);

function Launcher({ open, onToggle }: { open: boolean; onToggle: () => void }) {
	return (
		<button
			type="button"
			aria-expanded={open}
			title={open ? "Close the agent" : "Ask Xsocial"}
			className={launcher({ open })}
			onClick={onToggle}
		>
			<AgentIcon className="size-4" />
			Agent
		</button>
	);
}
