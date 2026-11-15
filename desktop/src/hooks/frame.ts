import { useLatest } from "@xsocial/ui";
import { createContext, useContext, useEffect, useState } from "react";

// What a screen names as open in it, at the end of the panel's path, and how to go back from it
// to the screen, which the steps before it in the path do when pressed: a lead's page, "Leads ›
// Jane Doe", back to the list. With no name, nothing is added to the path, and every step of it
// goes back, its last included: the Agent screen's "Agent", to a new chat (`useBack`).
//
// What is open within what is open names itself after it, each a step of the path, in the
// order they nest: a project's page, its Issues tab, an issue opened there:
//
//   Work › Projects › Hiring › Issues › #15 Evaluate…
//
// `at` is the step's place in that order: a page renders before what it holds, so a step taken
// as its page first renders comes before those of the pages inside it (`useDetail`).
export type Detail = { name: string | null; onBack: () => void; at: number };

// The next step's place: one more each time a page naming itself first renders.
let placed = 0;

// The window's panel, where each screen shows (components/frame.tsx), for what lives in it:
// `panel`, which a side peek opens in, over the screen and within its rounded edges; `scroller`,
// which scrolls the screen (the window itself never scrolls), each null until it mounts;
// `actions`, the bar's right end, where a screen puts what it does (Runs' Run now), through
// `BarActions` (components/frame.tsx); `lead`, right after the path, where a screen puts a control
// naming what it shows (the Agent screen's chat picker), through `BarLead`; `center`, the bar's
// middle, where a screen puts a control centred on the bar (the Browser screen's address field),
// through `BarCenter`; `name`, which names what is open on the screen as a step of the path
// (`useDetail`), and `unname`, which takes the step at a place off.
export type Frame = {
	panel: HTMLElement | null;
	scroller: HTMLElement | null;
	actions: HTMLElement | null;
	lead: HTMLElement | null;
	center: HTMLElement | null;
	name: (detail: Detail) => void;
	unname: (at: number) => void;
};

export const FrameContext = createContext<Frame>({
	panel: null,
	scroller: null,
	actions: null,
	lead: null,
	center: null,
	name: () => undefined,
	unname: () => undefined,
});

// A step of the path as the bar draws it: its name, and what pressing it does (none for the
// last of a named path).
export type PathStep = { name: string; onBack: (() => void) | null };

// The path the bar shows: the screen's trail, then each step open in it, in the order they nest
// (`at`). Pressing a step goes back to it: what is open after it goes (the next step's
// `onBack`); the last does nothing. A step with no name (`useBack`) adds nothing, but is still
// what the step before it goes back by: every step of "Agent" opens a new chat.
//
// | trail             | steps (in order)                       | path, and what pressing does                                   |
// | ----------------- | -------------------------------------- | -------------------------------------------------------------- |
// | Leads             | none                                   | Leads (nothing)                                                |
// | Leads             | Jane Doe, back to the list             | Leads (to the list) › Jane Doe (nothing)                       |
// | Work, Projects    | Hiring → list; Issues → Overview;      | Work, Projects (to the list) › Hiring (to Overview) ›          |
// |                   | #15 → back to the project's issues     | Issues (to its issues) › #15 (nothing)                         |
// | Agent             | no name, to a new chat                 | Agent (a new chat)                                             |
export function pathOf(trail: string[], details: Detail[]): PathStep[] {
	const ordered = [...details].sort((a, b) => a.at - b.at);
	const first = ordered.at(0);
	const steps: PathStep[] = trail.map((name) => ({
		name,
		onBack: first === undefined ? null : first.onBack,
	}));
	ordered.forEach((detail, place) => {
		if (detail.name === null) return;
		const next = ordered.at(place + 1);
		steps.push({ name: detail.name, onBack: next === undefined ? null : next.onBack });
	});
	return steps;
}

// The panel, for any component on a screen, however deep: a ref's side peek, the leads list
// coming back to where it was scrolled.
export function useFrame(): Frame {
	return useContext(FrameContext);
}

// Names `detail` at the end of the panel's path while the component calling it shows, the steps
// before it going back with `onBack`: a lead's page, by the lead's name. Taken off as it goes.
//
//   useDetail(profile.name, onBack);   // the bar: Leads › Jane Doe, "Leads" going back
//
// Null names nothing (a project's Overview tab, which is the project's page itself).
export function useDetail(detail: string | null, onBack: () => void) {
	const { name, unname } = useFrame();
	// Its place among the path's steps, taken as it first renders, before what it holds.
	const [at] = useState(() => {
		placed += 1;
		return placed;
	});
	// The latest `onBack`, so a new one each render doesn't name the detail again, forever.
	const back = useLatest(onBack);
	useEffect(() => {
		if (detail === null) unname(at);
		else name({ name: detail, onBack: () => back.current(), at });
		return () => unname(at);
	}, [name, unname, detail, back, at]);
}

// Makes the whole path go back with `onBack` while the component calling it shows, naming nothing
// after it: the Agent screen's "Agent", opening a new chat. Taken off as it goes.
//
//   useBack(onNew);   // the bar: Agent › (New chat ▾), "Agent" opening a new chat
export function useBack(onBack: () => void) {
	const { name, unname } = useFrame();
	const [at] = useState(() => {
		placed += 1;
		return placed;
	});
	// The latest `onBack`, so a new one each render doesn't set it again, forever.
	const back = useLatest(onBack);
	useEffect(() => {
		name({ name: null, onBack: () => back.current(), at });
		return () => unname(at);
	}, [name, unname, back, at]);
}
