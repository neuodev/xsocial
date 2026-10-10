import { type Result, safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useState } from "react";

import { connect, type Desktop, type Lead, type Versions } from "@/desktop";

// The panel's one connection to the desktop app, opened on first use and opened again after
// it closed (the app quit and was started again), so "Try again" works without reopening the
// panel.
let connection: Desktop | null = null;

function desktop(): Desktop {
	if (!connection || connection.closed()) connection = connect();
	return connection;
}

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
	| { state: "failed"; error: string }
	| { state: "outdated"; versions: Versions };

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
	const app = desktop();
	const versions = await safeAsync(() => app.checkVersion());
	if (versions.errored()) return { state: "failed", error: versions.error().message };
	if (!versions.unwrap().current) return { state: "outdated", versions: versions.unwrap() };
	return settled(await safeAsync(() => app.findLead(profile)));
}

// Looks the profile up on mount, and again on `retry`; `add` puts it on the list. The caller
// keys its component by profile, so another profile gets a fresh hook rather than a stale
// answer arriving late.
export function useLookup(profile: string) {
	const [lookup, setLookup] = useState<Lookup>({ state: "loading" });

	const find = useCallback(async () => {
		setLookup({ state: "loading" });
		setLookup(await lookUp(profile));
	}, [profile]);

	const add = useCallback(async () => {
		setLookup({ state: "adding" });
		setLookup(settled(await safeAsync(() => desktop().addLead(profile))));
	}, [profile]);

	useEffect(() => {
		void find();
	}, [find]);

	return { lookup, add, retry: find };
}
