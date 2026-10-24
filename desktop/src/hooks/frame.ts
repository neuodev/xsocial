import { createContext, useContext } from "react";

// The window's panel, where each screen shows (components/frame.tsx), for what lives in it:
// `panel`, which a side peek opens in, over the screen and within its rounded edges; `scroller`,
// which scrolls the screen (the window itself never scrolls). Each null until it mounts.
export type Frame = { panel: HTMLElement | null; scroller: HTMLElement | null };

export const FrameContext = createContext<Frame>({ panel: null, scroller: null });

// The panel, for any component on a screen, however deep: an idea's side peek, the leads list
// coming back to where it was scrolled.
export function useFrame(): Frame {
	return useContext(FrameContext);
}
