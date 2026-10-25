import { safe } from "@xsocial/common";
import { FIRST_AGENT_WIDTH } from "@xsocial/ui";
import { useSyncExternalStore } from "react";
import { z } from "zod";

// How wide the agent's panel is, docked, Zed-style, as a column at the window's right beside the
// screen (@xsocial/ui, agent/panel.tsx): as wide as its edge was last dragged. It is this
// window's alone, with no bearing on the org or Claude, so it stays in the webview's storage, as
// the theme does (theme.ts), read before the first paint.
const KEY = "agent-width";

const WidthSchema = z.number().int().positive();

const listeners = new Set<() => void>();
let current = storedWidth();

// The saved width in pixels, or the first one (26rem) when there is none, or what is saved is no
// width. The panel keeps it within its bounds for the window as it is.
//
// | stored   | width |
// | -------- | ----- |
// | nothing  | 416   |
// | `"520"`  | 520   |
// | `"wide"` | 416   |
function storedWidth(): number {
	const read = safe(() => localStorage.getItem(KEY));
	if (read.errored()) return FIRST_AGENT_WIDTH;
	const parsed = WidthSchema.safeParse(Number(read.unwrap()));
	if (!parsed.success) return FIRST_AGENT_WIDTH;
	return parsed.data;
}

// Sets the width as its edge is dragged, and remembers it for the next launch.
export function setDockWidth(width: number) {
	safe(() => localStorage.setItem(KEY, String(width)));
	current = width;
	notify();
}

// The width, re-rendering whenever it changes.
export function useDockWidth(): number {
	return useSyncExternalStore(subscribe, () => current);
}

function notify() {
	for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
	listeners.add(listener);
	return () => listeners.delete(listener);
}
