import { type Result, safeAsync } from "@xsocial/common";
import { toast } from "@xsocial/ui";
import { useCallback, useEffect, useState } from "react";

import type { Lead, Seen } from "@/desktop";
import { onLeadAdded } from "@/messages";
import { type Blocked, blocked, desktop } from "@/panel/connection";

// Where the profile stands with the app:
//
// | state      | meaning                                      | panel shows             |
// | ---------- | -------------------------------------------- | ----------------------- |
// | `loading`  | asking the app                               | a skeleton of the card  |
// | `found`    | a lead, on the list or archived              | the lead, and Archive   |
// |            |                                              | (Unarchive when it is)  |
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

	// Archives the lead found (unarchives it, if it is archived), then reads it again, without
	// the skeleton in between; why it could not shows as a toast, the card staying as it was.
	const shelve = useCallback(
		async (lead: Lead) => {
			const answer = await safeAsync(() => shelving(lead)(lead.id));
			if (answer.errored()) return toast(answer.error().message);
			setLookup(await lookUp(profile));
		},
		[profile],
	);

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

	return { lookup, add, shelve, retry: find };
}

// What putting `lead` aside does: archive it from the list, or unarchive it once archived.
function shelving(lead: Lead): (leadId: string) => Promise<boolean> {
	if (lead.archivedAt === null) return desktop().archiveLead;
	return desktop().unarchiveLead;
}
