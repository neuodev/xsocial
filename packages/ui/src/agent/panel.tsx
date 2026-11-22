import { cva } from "class-variance-authority";
import { X } from "lucide-react";
import { type AnimationEvent, type ReactNode, useEffect, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";

import { Agent, type AgentView, NEW_CHAT } from "@/agent/agent";
import { dragged, keyed, MAX_WIDTH, MIN_WIDTH, widthWithin } from "@/agent/dock";
import { AgentIcon } from "@/agent/icon";
import { isMac, isShortcut, keysOf } from "@/agent/shortcut";
import type { AgentSource } from "@/agent/source";
import { IconButton } from "@/button";
import { useLatest } from "@/latest";
import { AGENT_LAYER } from "@/layer";
import { type Presence, usePresence } from "@/presence";
import { Tooltip } from "@/tooltip";

// Where the panel stands: open or not, and the chat it shows.
export type AgentState = AgentView & { open: boolean };

export const CLOSED: AgentState = { ...NEW_CHAT, open: false };

// Where the open agent stands: floating in the bottom right corner (the extension's side panel,
// too narrow to dock in), or docked, Zed-style (the window, always), as a column of its own at its right,
// the height of the screen beside it, in `slot` (the window's, app.tsx), `width` pixels wide,
// which dragging its left edge changes (`onResize`, kept within dock.ts's bounds).
export type AgentPlacement =
	| { kind: "floating" }
	| {
			kind: "docked";
			slot: HTMLElement | null;
			width: number;
			onResize: (width: number) => void;
	  };

const FLOATING: AgentPlacement = { kind: "floating" };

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
//
// Docked (`placement`), it stands instead in the window's slot at its right, beside the screen,
// its button where it was.
export function AgentPanel({
	source,
	state,
	onChange,
	placement = FLOATING,
}: {
	source: AgentSource;
	state: AgentState;
	onChange: (state: AgentState) => void;
	placement?: AgentPlacement;
}) {
	const toggle = () => onChange({ ...state, open: !state.open });
	useShortcut(toggle);
	return (
		<>
			<Launcher open={state.open} onToggle={toggle} />
			<Placed placement={placement} open={state.open}>
				<Chat source={source} state={state} onChange={onChange} />
			</Placed>
		</>
	);
}

// The open agent where `placement` puts it, coming in as it opens and going out as it closes
// (presence.ts); nothing once it has gone, or docked before the window's slot is there to hold it.
function Placed({
	placement,
	open,
	children,
}: {
	placement: AgentPlacement;
	open: boolean;
	children: ReactNode;
}) {
	const { presence, onLeft } = usePresence(open);
	if (presence === "gone") return null;
	if (placement.kind === "floating") {
		return (
			<Column presence={presence} onLeft={onLeft}>
				{children}
			</Column>
		);
	}
	if (placement.slot === null) return null;
	return createPortal(
		<Docked
			width={placement.width}
			onResize={placement.onResize}
			presence={presence}
			onLeft={onLeft}
		>
			{children}
		</Docked>,
		placement.slot,
	);
}

// The agent on the screen: open, or leaving, playing its closing animation (out of reach of the
// keyboard and pointer meanwhile: `inert`).
type Shown = Exclude<Presence, "gone">;

// The agent itself, its Close button closing it wherever it stands.
function Chat({
	source,
	state,
	onChange,
}: {
	source: AgentSource;
	state: AgentState;
	onChange: (state: AgentState) => void;
}) {
	return (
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
// under it and 8px over it, the panel's own top: 44px = 2.75rem). It rises into place from its
// bottom right corner as it opens, and sinks back as it closes (styles.css); with reduced motion,
// at once.
const column = cva(
	"fixed end-2 bottom-9 z-[60] flex h-[min(40rem,calc(100vh-2.75rem))] w-[min(26rem,calc(100vw-1rem))] origin-bottom-right flex-col overflow-hidden rounded-lg border border-hairline bg-canvas-elevated shadow-[0_2px_2px_rgba(0,0,0,0.04),0_16px_32px_-8px_rgba(0,0,0,0.16)] motion-reduce:[animation-duration:1ms]",
	{ variants: { presence: { open: "animate-agent-rise", leaving: "animate-agent-sink" } } },
);

function Column({
	presence,
	onLeft,
	children,
}: {
	presence: Shown;
	onLeft: (event: AnimationEvent) => void;
	children: ReactNode;
}) {
	return (
		<aside
			{...AGENT_LAYER}
			aria-label="Xsocial agent"
			inert={presence === "leaving"}
			onAnimationEnd={onLeft}
			className={column({ presence })}
		>
			{children}
		</aside>
	);
}

// The agent docked, Zed-style: a column of the window's own at its right, as the screen's panel
// is, its top and foot on the panel's (8px from the window's top, on the strip holding the
// agent's button, which runs under both), 8px from the window's right edge, `width` pixels wide
// (kept within dock.ts's bounds for the window as it is), with the handle on its left edge that
// resizes it. Not over anything: the screen beside it narrows to make room. The handle lies over
// the screen panel's own 8px right margin (the slot's `-ms-2`), so the two panels stand the
// handle's 8px apart, as Linear's do, not the margin's and the handle's 16px.
//
//   ┌ the screen ──────────┐┃┌ the agent ──┐
//   │                      │┃│             │   ┃ the handle, 8px, dragged or keyed (← →)
//   └──────────────────────┘┃└─────────────┘
//                                  (↖ Agent)
//
// It comes in from the window's right edge as it opens: its slot widens from the handle's 8px,
// which the margin it lies over leaves taking no room, to its full width, the handle's 8px, the
// agent's and the 8px right of it (416 → 8 + 416 + 8 = 432px), clipping the agent, held at its
// width against the slot's right edge, so it slides in rather than squeezes; closing, the slot
// narrows back to 8px (styles.css). Resizing it changes the width at once, with no animation.
const slot = cva(
	"-ms-2 flex shrink-0 justify-end overflow-hidden motion-reduce:[animation-duration:1ms]",
	{ variants: { presence: { open: "animate-agent-widen", leaving: "animate-agent-narrow" } } },
);

function Docked({
	width,
	onResize,
	presence,
	onLeft,
	children,
}: {
	width: number;
	onResize: (width: number) => void;
	presence: Shown;
	onLeft: (event: AnimationEvent) => void;
	children: ReactNode;
}) {
	const shown = widthWithin(width, useWindowWidth());
	return (
		<div
			inert={presence === "leaving"}
			onAnimationEnd={onLeft}
			style={{ width: HANDLE + shown + GAP }}
			className={slot({ presence })}
		>
			<Handle width={shown} onResize={onResize} />
			<aside
				{...AGENT_LAYER}
				aria-label="Xsocial agent"
				style={{ width: shown }}
				className="mt-2 me-2 flex shrink-0 flex-col overflow-hidden rounded-md border border-hairline bg-canvas-elevated shadow-whisper"
			>
				{children}
			</aside>
		</div>
	);
}

// The docked agent's handle's width (`w-2`) and the gap right of the agent (`me-2`), in pixels.
const HANDLE = 8;
const GAP = 8;

// The window's width in pixels, read again as the window is resized, so the docked agent keeps
// within the bounds a narrower window leaves (60% of it at most).
function useWindowWidth(): number {
	return useSyncExternalStore(
		(changed) => {
			window.addEventListener("resize", changed);
			return () => window.removeEventListener("resize", changed);
		},
		() => window.innerWidth,
	);
}

// The docked agent's left edge, to resize it: dragged, the width follows the pointer
// (leftwards wider); focused, ← widens and → narrows it a step. 8px to grab, between the screen's
// panel and the agent, a 1px line in the link's colour showing on hover, focus or while dragged;
// the pointer a column-resize one throughout the drag, wherever it goes. Each width kept within
// bounds before it is given (`onResize`).
function Handle({ width, onResize }: { width: number; onResize: (width: number) => void }) {
	const resize = (to: number) => onResize(widthWithin(to, window.innerWidth));

	function drag(event: React.PointerEvent<HTMLDivElement>) {
		event.preventDefault();
		const from = event.clientX;
		const was = width;
		const move = (moved: PointerEvent) => resize(dragged({ was, from, to: moved.clientX }));
		const stop = () => {
			window.removeEventListener("pointermove", move);
			window.removeEventListener("pointerup", stop);
			document.body.style.removeProperty("cursor");
		};
		document.body.style.cursor = "col-resize";
		window.addEventListener("pointermove", move);
		window.addEventListener("pointerup", stop);
	}

	function key(event: React.KeyboardEvent<HTMLDivElement>) {
		const next = keyed(width, event.key);
		if (next === null) return;
		event.preventDefault();
		resize(next);
	}

	return (
		// biome-ignore lint/a11y/useSemanticElements: a focusable separator, as ARIA's window splitter is; <hr> takes no focus.
		<div
			role="separator"
			aria-orientation="vertical"
			aria-label="Resize the agent"
			aria-valuenow={width}
			aria-valuemin={MIN_WIDTH}
			aria-valuemax={MAX_WIDTH}
			tabIndex={0}
			onPointerDown={drag}
			onKeyDown={key}
			className="group flex w-2 shrink-0 cursor-col-resize justify-center outline-none"
		>
			<span className="mt-2 w-px bg-transparent transition-colors group-hover:bg-link group-focus-visible:bg-link group-active:bg-link" />
		</div>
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
