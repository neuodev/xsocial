import { useLatest } from "@xsocial/ui";
import { createContext, useContext, useEffect } from "react";

// What a screen names as open in it, at the end of the panel's path, and how to go back from it
// to the screen, which the steps before it in the path do when pressed: a lead's page, "Leads ›
// Jane Doe", back to the list. With no name, nothing is added to the path, and every step of it
// goes back, its last included: the Agent screen's "Agent", to a new chat (`useBack`).
export type Detail = { name: string | null; onBack: () => void };

// The window's panel, where each screen shows (components/frame.tsx), for what lives in it:
// `panel`, which a side peek opens in, over the screen and within its rounded edges; `scroller`,
// which scrolls the screen (the window itself never scrolls), each null until it mounts;
// `actions`, the bar's right end, where a screen puts what it does (Runs' Run now), through
// `BarActions` (components/frame.tsx); `lead`, right after the path, where a screen puts a control
// naming what it shows (the Agent screen's chat picker), through `BarLead`; and `name`, which names
// what is open on the screen at the end of the path (`useDetail`), null for nothing.
export type Frame = {
	panel: HTMLElement | null;
	scroller: HTMLElement | null;
	actions: HTMLElement | null;
	lead: HTMLElement | null;
	name: (detail: Detail | null) => void;
};

export const FrameContext = createContext<Frame>({
	panel: null,
	scroller: null,
	actions: null,
	lead: null,
	name: () => undefined,
});

// The panel, for any component on a screen, however deep: an idea's side peek, the leads list
// coming back to where it was scrolled.
export function useFrame(): Frame {
	return useContext(FrameContext);
}

// Names `detail` at the end of the panel's path while the component calling it shows, the steps
// before it going back with `onBack`: a lead's page, by the lead's name. Taken off as it goes.
//
//   useDetail(profile.name, onBack);   // the bar: Leads › Jane Doe, "Leads" going back
export function useDetail(detail: string | null, onBack: () => void) {
	const { name } = useFrame();
	// The latest `onBack`, so a new one each render doesn't name the detail again, forever.
	const back = useLatest(onBack);
	useEffect(() => {
		if (detail === null) name(null);
		else name({ name: detail, onBack: () => back.current() });
		return () => name(null);
	}, [name, detail, back]);
}

// Makes the whole path go back with `onBack` while the component calling it shows, naming nothing
// after it: the Agent screen's "Agent", opening a new chat. Taken off as it goes.
//
//   useBack(onNew);   // the bar: Agent › (New chat ▾), "Agent" opening a new chat
export function useBack(onBack: () => void) {
	const { name } = useFrame();
	// The latest `onBack`, so a new one each render doesn't set it again, forever.
	const back = useLatest(onBack);
	useEffect(() => {
		name({ name: null, onBack: () => back.current() });
		return () => name(null);
	}, [name, back]);
}
