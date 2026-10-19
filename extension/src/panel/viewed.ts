import { safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useState } from "react";

import type { LeadViews } from "@/desktop";
import { onEngaged } from "@/messages";
import { type Blocked, blocked, desktop } from "@/panel/connection";
import { snapshot } from "@/snapshot";
import { viewersIn } from "@/viewers";

// What the panel shows beside LinkedIn's "Who's viewed your profile" page: the leads among the
// viewers it lists, with their views of the user's profile.
//
// | state      | meaning                                                 | panel shows             |
// | ---------- | ------------------------------------------------------- | ----------------------- |
// | `loading`  | reading the page, asking the app, the first time        | skeletons of the leads  |
// | `ready`    | the page lists `viewers`; `leads` are the leads among them | one card each        |
// | `failed`   | the app could not be reached, or it refused             | the reason, "Try again" |
// | `outdated` | this extension is not the app's version                 | how to update it        |
export type Seen =
	| { state: "loading" }
	| { state: "ready"; viewers: number; leads: LeadViews[] }
	| Blocked;

// How often the page is read again: LinkedIn adds viewers as the user scrolls, without loading
// a page.
const REREAD_MS = 2000;

// How the page stands, above the leads:
//
//   tally(9, 1) → "9 viewers on this page · 1 of them your lead"
//   tally(1, 0) → "1 viewer on this page · not one of your leads"
//   tally(9, 2) → "9 viewers on this page · 2 of them your leads"
export function tally(viewers: number, leads: number): string {
	return `${viewersShown(viewers)} · ${leadsAmong(leads)}`;
}

function viewersShown(viewers: number): string {
	if (viewers === 1) return "1 viewer on this page";
	return `${viewers} viewers on this page`;
}

function leadsAmong(leads: number): string {
	if (leads === 0) return "not one of your leads";
	if (leads === 1) return "1 of them your lead";
	return `${leads} of them your leads`;
}

const HOUR = 60 * 60 * 1000;

// When a view was, as near as LinkedIn said it: exact to the minute or second, about to the
// hour or more. `ago` reads the time ("48 min. ago", "3 days ago": @xsocial/ui).
//
//   viewed 48m ago, a minute precise → "48 min. ago"
//   viewed 3d ago, a day precise     → "about 3 days ago"
export function whenViewed(
	view: { viewedAt: number; precision: number },
	ago: (ms: number) => string,
): string {
	if (view.precision < HOUR) return ago(view.viewedAt);
	return `about ${ago(view.viewedAt)}`;
}

// The leads among the page's viewers; none to ask for when it lists none.
async function among(viewers: number, profiles: string[]): Promise<Seen> {
	if (profiles.length === 0) return { state: "ready", viewers, leads: [] };
	const leads = await safeAsync(() => desktop().profileViewers(profiles));
	if (leads.errored()) return { state: "failed", error: leads.error().message };
	return { state: "ready", viewers, leads: leads.unwrap() };
}

// The profile-views page in tab `tabId`: read now and every REREAD_MS after, the app asked again
// each time the viewers it lists change, and as soon as the service worker records something
// (record.ts: the views it reads from this same page, among others), without the skeleton in
// between. Asks nothing of an app that does not work with this extension's version. `retry`
// starts over from the skeleton.
export function useViewed(tabId: number) {
	const [seen, setSeen] = useState<Seen>({ state: "loading" });
	const [attempt, setAttempt] = useState(0);

	const retry = useCallback(() => {
		setSeen({ state: "loading" });
		setAttempt((count) => count + 1);
	}, []);

	// biome-ignore lint/correctness/useExhaustiveDependencies: `attempt` is what starts it over.
	useEffect(() => {
		let current = true;
		let timer: ReturnType<typeof setInterval> | undefined;
		let stopListening: (() => void) | undefined;
		// The profiles last asked about, as one key; null before the first ask.
		let asked: string | null = null;

		// Reads the page, and asks the app when its viewers changed, or always when `again`.
		const read = async (again: boolean) => {
			const page = await snapshot(tabId);
			if (!page || !current) return;
			const profiles = viewersIn(page.html, page.takenAt).map((viewer) => viewer.profile);
			const key = JSON.stringify(profiles);
			if (!again && key === asked) return;
			asked = key;
			const next = await among(profiles.length, profiles);
			if (current) setSeen(next);
		};

		const start = async () => {
			const stop = await blocked();
			if (!current) return;
			if (stop) return setSeen(stop);
			await read(true);
			if (!current) return;
			timer = setInterval(() => void read(false), REREAD_MS);
			stopListening = onEngaged(() => void read(true));
		};
		void start();

		return () => {
			current = false;
			clearInterval(timer);
			stopListening?.();
		};
	}, [tabId, attempt]);

	return { seen, retry };
}
