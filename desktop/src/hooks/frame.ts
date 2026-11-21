import { useLatest } from "@xsocial/ui";
import { createContext, useContext, useEffect, useState } from "react";
import { sortBy } from "remeda";

/**
 * What a screen names as open in it, at the end of the panel's path, and how to go back from it
 * to the screen, which the steps before it in the path do when pressed: a lead's page, "Leads ›
 * Jane Doe", back to the list. With no name, nothing is added to the path, and every step of it
 * goes back, its last included: the Agent screen's "Agent", to a new chat (`useBack`).
 *
 * What is open within what is open names itself after it, each a step of the path, in the
 * order they nest: a project's page, its Issues tab, an issue opened there:
 *
 *   Work › Projects › Hiring › Issues › #15 Evaluate…
 */
export type Detail = {
	/** The step's name in the path ("Jane Doe"); null adds no step (`useBack`). */
	name: string | null;
	/** Goes back from it, what the step before it does when pressed. */
	onBack: () => void;
	/**
	 * The step's place in the order they nest: a page renders before what it holds, so a step
	 * taken as its page first renders comes before those of the pages inside it (`usePlace`).
	 */
	at: number;
};

/** The place the last step took: one more each time a page naming itself first renders. */
let lastPlace = 0;

/** The window's panel, where each screen shows (components/frame.tsx), for what lives in it. */
export type Frame = {
	/** Where a side peek opens, over the screen and within its rounded edges; null until mounted. */
	panel: HTMLElement | null;
	/** What scrolls the screen (the window itself never scrolls); null until mounted. */
	scroller: HTMLElement | null;
	/** The bar's right end, where a screen puts what it does (Runs' Run now), by `BarActions`. */
	actions: HTMLElement | null;
	/** Right after the path, where a screen puts a control naming what it shows, by `BarLead`. */
	lead: HTMLElement | null;
	/** Names what is open on the screen as a step of the path (`useDetail`). */
	name: (detail: Detail) => void;
	/** Takes the step at a place off the path. */
	unname: (at: number) => void;
};

/** The frame's parts, given by `Frame` (components/frame.tsx); none outside it. */
export const FrameContext = createContext<Frame>({
	panel: null,
	scroller: null,
	actions: null,
	lead: null,
	name: () => undefined,
	unname: () => undefined,
});

/** A step of the path as the bar draws it. */
export type PathStep = {
	/** What the step reads: "Leads", "Jane Doe". */
	name: string;
	/** What pressing it does; null for the last of a named path, which does nothing. */
	onBack: (() => void) | null;
};

/**
 * The path the bar shows: the screen's trail, then each step open in it, in the order they nest
 * (`at`). Pressing a step goes back to it: what is open after it goes (the next step's
 * `onBack`); the last does nothing. A step with no name (`useBack`) adds nothing, but is still
 * what the step before it goes back by: every step of "Agent" opens a new chat.
 *
 * | trail             | steps (in order)                       | path, and what pressing does                                   |
 * | ----------------- | -------------------------------------- | -------------------------------------------------------------- |
 * | Leads             | none                                   | Leads (nothing)                                                |
 * | Leads             | Jane Doe, back to the list             | Leads (to the list) › Jane Doe (nothing)                       |
 * | Work, Projects    | Hiring → list; Issues → Overview;      | Work, Projects (to the list) › Hiring (to Overview) ›          |
 * |                   | #15 → back to the project's issues     | Issues (to its issues) › #15 (nothing)                         |
 * | Agent             | no name, to a new chat                 | Agent (a new chat)                                             |
 */
export function pathOf(trail: string[], details: Detail[]): PathStep[] {
	const ordered = sortBy(details, (detail) => detail.at);
	/** The trail's steps each go back by the first detail's `onBack`. */
	const trailSteps = trail.map((name) => ({ name, onBack: backOf(ordered.at(0)) }));
	/** Each named detail's step goes back by the next detail's `onBack`. */
	const detailSteps = ordered.flatMap((detail, place) => {
		if (detail.name === null) return [];
		return [{ name: detail.name, onBack: backOf(ordered.at(place + 1)) }];
	});
	return [...trailSteps, ...detailSteps];
}

/** How a step goes back: by the detail after it; none after the last. */
function backOf(next: Detail | undefined): (() => void) | null {
	if (next === undefined) return null;
	return next.onBack;
}

/**
 * The panel, for any component on a screen, however deep: a ref's side peek, the leads list
 * coming back to where it was scrolled.
 */
export function useFrame(): Frame {
	return useContext(FrameContext);
}

/**
 * Names `detail` at the end of the panel's path while the component calling it shows, the steps
 * before it going back with `onBack`: a lead's page, by the lead's name. Taken off as it goes.
 * Null names nothing (a project's Overview tab, which is the project's page itself).
 *
 *   useDetail(profile.name, onBack);   // the bar: Leads › Jane Doe, "Leads" going back
 */
export function useDetail(detail: string | null, onBack: () => void) {
	const frame = useFrame();
	const at = usePlace();
	/** The latest `onBack`, so a new one each render doesn't name the detail again, forever. */
	const back = useLatest(onBack);
	useEffect(() => {
		if (detail === null) frame.unname(at);
		else frame.name({ name: detail, onBack: () => back.current(), at });
		return () => frame.unname(at);
	}, [frame.name, frame.unname, detail, back, at]);
}

/**
 * Makes the whole path go back with `onBack` while the component calling it shows, naming
 * nothing after it: the Agent screen's "Agent", opening a new chat. Taken off as it goes.
 *
 *   useBack(onNew);   // the bar: Agent › (New chat ▾), "Agent" opening a new chat
 */
export function useBack(onBack: () => void) {
	const frame = useFrame();
	const at = usePlace();
	/** The latest `onBack`, so a new one each render doesn't set it again, forever. */
	const back = useLatest(onBack);
	useEffect(() => {
		frame.name({ name: null, onBack: () => back.current(), at });
		return () => frame.unname(at);
	}, [frame.name, frame.unname, back, at]);
}

/**
 * The calling component's place among the path's steps, taken once as it first renders, so
 * before what it holds: a project's page 1, its Issues tab 2, an issue opened there 3.
 */
function usePlace(): number {
	const [at] = useState(() => {
		lastPlace += 1;
		return lastPlace;
	});
	return at;
}
