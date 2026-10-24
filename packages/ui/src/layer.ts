// The Xsocial agent floats above everything in the window, the side peeks and dialogs included:
// working in it never closes them. Its panel and its button carry `AGENT_LAYER`; an overlay that
// closes on a press or a focus outside it (Base UI's `outside-press`, `focus-out`) asks
// `fromAgent` first, and stays open when that press or focus is in the agent.
//
//   a side peek open, the agent pressed  → the peek stays open
//   a side peek open, the board pressed  → the peek closes
//
// The window's layers, bottom to top, each a Tailwind `z-`:
//
// | z  | what                                                                          |
// | -- | ----------------------------------------------------------------------------- |
// | 30 | a side peek and its scrim (peek.tsx)                                          |
// | 40 | a dialog's or a viewer's scrim; the editor's file picker's (dialog.tsx, …)    |
// | 50 | a dialog, a viewer, the editor's file picker                                  |
// | 60 | the agent (agent/panel.tsx)                                                   |
// | 64 | a dialog's scrim, for a dialog opened from the agent (dialog.tsx, `layer`)    |
// | 65 | a dialog opened from the agent: a chat's raw messages                         |
// | 70 | what opens from anything, the agent too: tooltips, menus, popovers, pickers, toasts |
export const AGENT_LAYER = { "data-agent-layer": "" } as const;

// What Base UI says of an overlay about to close: why, and the event that made it.
type Closing = { reason: string; event: Event | undefined };

// Whether an overlay is closing only because of the agent: a press in it, or the focus moving
// into it.
export function fromAgent({ reason, event }: Closing): boolean {
	if (reason === "outside-press") return inAgent(event?.target);
	if (reason === "focus-out" && event instanceof FocusEvent) return inAgent(event.relatedTarget);
	return false;
}

function inAgent(target: EventTarget | null | undefined): boolean {
	return target instanceof Element && target.closest("[data-agent-layer]") !== null;
}
