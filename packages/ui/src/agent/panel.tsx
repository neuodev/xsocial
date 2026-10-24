import { cva } from "class-variance-authority";
import { X } from "lucide-react";
import { useEffect } from "react";

import { Agent, type AgentView, NEW_CHAT } from "@/agent/agent";
import { AgentIcon } from "@/agent/icon";
import { isMac, isShortcut, keysOf } from "@/agent/shortcut";
import type { AgentSource } from "@/agent/source";
import { IconButton } from "@/button";
import { useLatest } from "@/latest";
import { AGENT_LAYER } from "@/layer";
import { Tooltip } from "@/tooltip";

// Where the panel stands: open or not, and the chat it shows.
export type AgentState = AgentView & { open: boolean };

export const CLOSED: AgentState = { ...NEW_CHAT, open: false };

// Whether this computer is a Mac, for the shortcut and the keys its tooltip shows.
const MAC = isMac(navigator.userAgent);

// The Xsocial agent, within reach on every screen, Linear-style: "↖ Agent", a small button the
// app places at its foot's right end (the window's 36px strip under its panel, the extension's
// under its view), always shown, which opens the agent and closes it again, as ⌘J (Ctrl+J off a
// Mac) does from anywhere. Open, the agent is a column floating in the bottom right corner on
// that strip, where the user left it. The same in the desktop window and the extension's side
// panel, both holding `state` so other parts of them can open it (on a draft, or a proposal to
// revise).
//
//   ┌──────────────┐
//   │ the agent    │
//   └──────────────┘
//        (↖ Agent)    ← filled while it is open
export function AgentPanel({
	source,
	state,
	onChange,
}: {
	source: AgentSource;
	state: AgentState;
	onChange: (state: AgentState) => void;
}) {
	const toggle = () => onChange({ ...state, open: !state.open });
	useShortcut(toggle);
	return (
		<>
			<Launcher open={state.open} onToggle={toggle} />
			<Column source={source} state={state} onChange={onChange} />
		</>
	);
}

// Calls `onPress` on ⌘J (Ctrl+J off a Mac) wherever the focus is, typing in a field included,
// and keeps the browser from doing its own with it (Ctrl+J is the downloads in Chrome off a Mac).
// Listened for once; the latest `onPress` is the one called, so it acts on the panel as it is now.
function useShortcut(onPress: () => void) {
	const latest = useLatest(onPress);
	useEffect(() => {
		function keys(event: KeyboardEvent) {
			if (!isShortcut(event, MAC)) return;
			event.preventDefault();
			latest.current();
		}
		window.addEventListener("keydown", keys);
		return () => window.removeEventListener("keydown", keys);
	}, [latest]);
}

// The agent open, floating over the screen and above every other overlay (a side peek, a dialog:
// `z-[60]`, over their `z-50`; working in it closes none of them, layer.ts), its edges on the
// window's panel's: 8px in from the
// right edge and 36px up, on the top of the 36px strip that holds its button, as the panel's
// foot is; 26rem wide and 40rem tall, less where the window is smaller (its height less the 36px
// under it and 8px over it, the panel's own top: 44px = 2.75rem). Nothing while it is closed.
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
			{...AGENT_LAYER}
			aria-label="Xsocial agent"
			className="fixed end-2 bottom-9 z-[60] flex h-[min(40rem,calc(100vh-2.75rem))] w-[min(26rem,calc(100vw-1rem))] flex-col overflow-hidden rounded-lg border border-hairline bg-canvas-elevated shadow-[0_2px_2px_rgba(0,0,0,0.04),0_16px_32px_-8px_rgba(0,0,0,0.16)]"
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

// The agent's button, Linear's to the pixel: its 14px mark, 6px, then "Agent" in the 12px body
// type, 28px tall with 6px corners, 10px before the mark and 12px after the word, where the app
// puts it. At rest in the muted grey on no fill; on hover, and while the agent is open (which
// pressing it again closes), in ink on the soft grey (dark #1f1f1f on the #0a0a0a canvas).
//
//    ↖ Agent      at rest
//   (↖ Agent)     hovered, or open
const launcher = cva(
	"flex h-7 cursor-pointer items-center gap-1.5 rounded-sm ps-2.5 pe-3 text-body-sm transition-colors hover:bg-hairline-soft hover:text-ink focus-visible:outline-2 focus-visible:outline-link",
	{ variants: { open: { true: "bg-hairline-soft text-ink", false: "text-mute" } } },
);

// The button, its tooltip naming what it does with the shortcut that does the same:
// "Ask Xsocial ⌘ J", or "Close Xsocial ⌘ J" while the agent is open.
function Launcher({ open, onToggle }: { open: boolean; onToggle: () => void }) {
	return (
		<Tooltip label={open ? "Close Xsocial" : "Ask Xsocial"} keys={keysOf(MAC)}>
			<button
				{...AGENT_LAYER}
				type="button"
				aria-expanded={open}
				className={launcher({ open })}
				onClick={onToggle}
			>
				<AgentIcon className="size-3.5" />
				Agent
			</button>
		</Tooltip>
	);
}
