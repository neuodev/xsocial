import { type Lead, type Result, type Seen, safe } from "@xsocial/common";
import { toast } from "@xsocial/ui";
import { useCallback, useEffect, useState } from "react";

import { type Blocked, type PanelClient, type PanelHost, usePanelHost } from "@/panel/views/host";

/**
 * Where the profile stands with the app:
 *
 * | state      | meaning                                      | panel shows             |
 * | ---------- | -------------------------------------------- | ----------------------- |
 * | `loading`  | asking the app                               | a skeleton of the card  |
 * | `found`    | a lead, on the list or archived              | the lead, Archive       |
 * |            |                                              | (Unarchive when it is), |
 * |            |                                              | Remove, its companies   |
 * | `missing`  | not on the list (never added, or removed)    | the profile and "Add"   |
 * | `adding`   | being added, as the page showed them         | the lead, at once       |
 * | `failed`   | the app could not be reached, or it refused  | the reason, "Try again" |
 * | `outdated` | this extension is not the app's version      | how to update it        |
 */
export type Lookup =
	| { state: "loading" }
	| {
			state: "found";
			/** The lead, as the app has it. */
			lead: Lead;
	  }
	| { state: "missing" }
	| {
			state: "adding";
			/** The person as their page showed them, sent to the app to add. */
			seen: Seen;
	  }
	| Blocked;

/**
 * The state an answer from the app leads to:
 *
 *   failed with "App closed"   → { state: "failed", error: "App closed" }
 *   succeeded with a lead      → { state: "found", lead }
 *   succeeded with null        → { state: "missing" }
 */
export function settled(answer: Result<Lead | null>): Lookup {
	if (answer.errored()) return { state: "failed", error: answer.error().message };
	const lead = answer.unwrap();
	if (!lead) return { state: "missing" };
	return { state: "found", lead };
}

/**
 * Where the profile stands, once the app has confirmed it works with this extension's version:
 * an extension the app was not built with may misread its answers, so it asks nothing more.
 */
async function lookUp(host: PanelHost, profile: string): Promise<Lookup> {
	const stop = await host.blocked();
	if (stop) return stop;
	return settled(await safe(() => host.client().findLead(profile)));
}

/** The profile looked up: where it stands, and what the panel can do with it (`useLookup`). */
export type LookedUp = {
	/** Where the profile stands with the app. */
	lookup: Lookup;
	/** Adds the profile as a lead, with what its page shows then. */
	add: () => Promise<void>;
	/** Archives the lead (unarchives it, once archived), the card turning at once. */
	shelve: (lead: Lead) => Promise<void>;
	/** Takes the lead off the list, "Add to leads" showing at once. */
	remove: (lead: Lead) => Promise<void>;
	/** Looks the profile up again, from the skeleton. */
	retry: () => Promise<void>;
};

/**
 * Looks the profile up on mount, again on `retry`, and again when it is added elsewhere (the
 * extension's auto-add, visit.ts; the host's `onLeadAdded`); `add` puts it on the list with what
 * `see` reads from the page then. The caller keys its component by profile, so another profile
 * gets a fresh hook rather than a stale answer arriving late.
 */
export function useLookup(profile: string, see: () => Promise<Seen>): LookedUp {
	const host = usePanelHost();
	const [lookup, setLookup] = useState<Lookup>({ state: "loading" });

	/** Shows the skeleton, then where the profile stands. */
	const find = useCallback(async () => {
		setLookup({ state: "loading" });
		setLookup(await lookUp(host, profile));
	}, [host, profile]);

	/**
	 * Optimistic: the profile shows as a lead at once, as the page shows them, while the app adds
	 * it; refused, the card says why, with "Try again".
	 */
	const add = useCallback(async () => {
		const read = await safe(see);
		if (read.errored()) return setLookup({ state: "failed", error: read.error().message });
		const seen = read.unwrap();
		setLookup({ state: "adding", seen });
		setLookup(settled(await safe(() => host.client().addLead(seen))));
	}, [host, see]);

	/**
	 * Archives the lead found (unarchives it, if it is archived), optimistically: the card turns
	 * at once, then the lead is read again, without the skeleton in between; refused, a toast says
	 * why and the card turns back.
	 */
	const shelve = useCallback(
		async (lead: Lead) => {
			setLookup({ state: "found", lead: shelved(lead, Date.now()) });
			const answer = await safe(() => shelving(host.client(), lead)(lead.id));
			if (answer.errored()) {
				toast(answer.error().message);
				return setLookup({ state: "found", lead });
			}
			setLookup(await lookUp(host, profile));
		},
		[host, profile],
	);

	/**
	 * Takes the lead found off the list, their history kept for when they are added again,
	 * optimistically: "Add to leads" shows at once; refused, a toast says why and the lead shows
	 * again.
	 */
	const remove = useCallback(
		async (lead: Lead) => {
			setLookup({ state: "missing" });
			const answer = await safe(() => host.client().removeLead(lead.id));
			if (answer.errored()) {
				toast(answer.error().message);
				setLookup({ state: "found", lead });
			}
		},
		[host],
	);

	useEffect(() => {
		void find();
	}, [find]);

	/** Without the skeleton in between: the card goes straight from "not a lead" to the lead. */
	useEffect(
		() =>
			host.onLeadAdded((added) => {
				if (added === profile) void lookUp(host, profile).then(setLookup);
			}),
		[host, profile],
	);

	return { lookup, add, shelve, remove, retry: find };
}

/**
 * `lead` as putting it aside at `now` leaves it: archived then if on the list, else back on it.
 *
 *   archivedAt null, now 10:00  → archivedAt 10:00
 *   archivedAt 09:00            → archivedAt null
 */
export function shelved(lead: Lead, now: number): Lead {
	if (lead.archivedAt === null) return { ...lead, archivedAt: now };
	return { ...lead, archivedAt: null };
}

/** What putting `lead` aside does: archive it from the list, or unarchive it once archived. */
function shelving(client: PanelClient, lead: Lead): (leadId: string) => Promise<boolean> {
	if (lead.archivedAt === null) return client.archiveLead;
	return client.unarchiveLead;
}
