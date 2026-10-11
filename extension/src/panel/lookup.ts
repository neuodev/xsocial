import { type Result, safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useState } from "react";

import type { Lead, Seen } from "@/desktop";
import { onLeadAdded } from "@/messages";
import { type Blocked, blocked, desktop } from "@/panel/connection";

// Where the profile stands with the app:
//
// | state      | meaning                                      | panel shows             |
// | ---------- | -------------------------------------------- | ----------------------- |
// | `loading`  | asking the app                               | a skeleton of the card  |
// | `found`    | on the list of leads                         | the lead                |
// | `missing`  | not on the list (never added, or removed)    | the profile and "Add"   |
// | `adding`   | being added                                  | the same, button busy   |
// | `failed`   | the app could not be reached, or it refused  | the reason, "Try again" |
// | `outdated` | this extension is not the app's version      | how to update it        |
export type Lookup =
	| { state: "loading" }
	| { state: "found"; lead: Lead }
	| { state: "missing" }
	| { state: "adding" }
	| Blocked;

// The state an answer from the app leads to:
//
//   failed with "App closed"   → { state: "failed", error: "App closed" }
//   succeeded with a lead      → { state: "found", lead }
//   succeeded with null        → { state: "missing" }
export function settled(answer: Result<Lead | null>): Lookup {
	if (answer.errored()) return { state: "failed", error: answer.error().message };
	const lead = answer.unwrap();
	if (!lead) return { state: "missing" };
	return { state: "found", lead };
}

// Where the profile stands, once the app has confirmed it works with this extension's version:
// an extension the app was not built with may misread its answers, so it asks nothing more.
async function lookUp(profile: string): Promise<Lookup> {
	const stop = await blocked();
	if (stop) return stop;
	return settled(await safeAsync(() => desktop().findLead(profile)));
}

// Looks the profile up on mount, again on `retry`, and again when the service worker adds it on
// its own (auto-add, visit.ts); `add` puts it on the list with what `see` reads from the page
// then. The caller keys its component by profile, so another profile gets a fresh hook rather
// than a stale answer arriving late.
export function useLookup(profile: string, see: () => Promise<Seen>) {
	const [lookup, setLookup] = useState<Lookup>({ state: "loading" });

	const find = useCallback(async () => {
		setLookup({ state: "loading" });
		setLookup(await lookUp(profile));
	}, [profile]);

	const add = useCallback(async () => {
		setLookup({ state: "adding" });
		setLookup(settled(await safeAsync(async () => desktop().addLead(await see()))));
	}, [see]);

	useEffect(() => {
		void find();
	}, [find]);

	// Without the skeleton in between: the card goes straight from "not a lead" to the lead.
	useEffect(
		() =>
			onLeadAdded((added) => {
				if (added === profile) void lookUp(profile).then(setLookup);
			}),
		[profile],
	);

	return { lookup, add, retry: find };
}
