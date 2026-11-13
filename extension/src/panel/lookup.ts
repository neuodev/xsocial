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
// | `adding`   | being added, as the page showed them         | the lead, at once       |
// | `failed`   | the app could not be reached, or it refused  | the reason, "Try again" |
// | `outdated` | this extension is not the app's version      | how to update it        |
export type Lookup =
	| { state: "loading" }
	| { state: "found"; lead: Lead }
	| { state: "missing" }
	| { state: "adding"; seen: Seen }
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

	// Optimistic: the profile shows as a lead at once, as the page shows them, while the app adds
	// it; refused, the card says why, with "Try again".
	const add = useCallback(async () => {
		const read = await safeAsync(see);
		if (read.errored()) return setLookup({ state: "failed", error: read.error().message });
		const seen = read.unwrap();
		setLookup({ state: "adding", seen });
		setLookup(settled(await safeAsync(() => desktop().addLead(seen))));
	}, [see]);

	// Archives the lead found (unarchives it, if it is archived), optimistically: the card turns
	// at once, then the lead is read again, without the skeleton in between; refused, a toast says
	// why and the card turns back.
	const shelve = useCallback(
		async (lead: Lead) => {
			setLookup({ state: "found", lead: shelved(lead, Date.now()) });
			const answer = await safeAsync(() => shelving(lead)(lead.id));
			if (answer.errored()) {
				toast(answer.error().message);
				return setLookup({ state: "found", lead });
			}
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

// `lead` as putting it aside at `now` leaves it: archived then if on the list, else back on it.
//
//   archivedAt null, now 10:00  → archivedAt 10:00
//   archivedAt 09:00            → archivedAt null
export function shelved(lead: Lead, now: number): Lead {
	if (lead.archivedAt === null) return { ...lead, archivedAt: now };
	return { ...lead, archivedAt: null };
}

// What putting `lead` aside does: archive it from the list, or unarchive it once archived.
function shelving(lead: Lead): (leadId: string) => Promise<boolean> {
	if (lead.archivedAt === null) return desktop().archiveLead;
	return desktop().unarchiveLead;
}
