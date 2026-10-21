import { safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useState } from "react";

import { type Added, type Seen, unseen } from "@/desktop";
import { type Blocked, blocked, desktop } from "@/panel/connection";
import { type Person, searchResults } from "@/search";
import { snapshot } from "@/snapshot";

// The people on a page of LinkedIn's people search, beside which of them are leads already, so
// the panel can add the rest in bulk.
//
// | app        | meaning                                         | panel shows               |
// | ---------- | ----------------------------------------------- | ------------------------- |
// | `loading`  | asking the app, reading the page                | skeleton rows             |
// | `ready`    | `leads` holds the profiles already on the list  | the people, to pick from  |
// | `failed`   | the app could not be reached                    | the reason, "Try again"   |
// | `outdated` | this extension is not the app's version         | how to update it          |
export type App = { state: "loading" } | { state: "ready"; leads: ReadonlySet<string> } | Blocked;

// How often the page is read again. LinkedIn fills and replaces its results without loading a
// page (the first results arrive after the address changes, pictures load as you scroll), so
// the list follows the page rather than keeping its first look.
const REREAD_MS = 2000;

// The people the page shows; null when it cannot be read (the tab closed or left LinkedIn).
async function readPage(tabId: number): Promise<Person[] | null> {
	const page = await snapshot(tabId);
	if (!page) return null;
	return searchResults(page.html);
}

// The people on the page who are not leads yet, the ones there is something to add.
//
//   people [jane, john], leads {jane} → [john]
export function addable(people: Person[], leads: ReadonlySet<string>): Person[] {
	return people.filter((person) => !leads.has(person.profile));
}

// The selection with one profile flipped: added when it was not in it, taken out when it was.
//
//   toggled({jane}, "john") → {jane, john}
//   toggled({jane}, "jane") → {}
export function toggled(selected: ReadonlySet<string>, profile: string): ReadonlySet<string> {
	if (selected.has(profile)) return without(selected, [profile]);
	return new Set([...selected, profile]);
}

// The selection with these profiles taken out, as once they have been added.
//
//   without({jane, john}, ["jane", "sam"]) → {john}
export function without(selected: ReadonlySet<string>, profiles: string[]): ReadonlySet<string> {
	return new Set([...selected].filter((profile) => !profiles.includes(profile)));
}

// The profiles to add, each with what the search shows about its person: name, headline,
// location and picture. A profile no longer on the page (or a page not read yet) goes with its
// address alone.
//
//   seen(["…/in/jane"], [{ profile: "…/in/jane", name: "Jane", headline: "Recruiter", … }])
//     → [{ profile: "…/in/jane", name: "Jane", headline: "Recruiter", location: …, pictureUrl: … }]
//   seen(["…/in/sam"], null) → [{ profile: "…/in/sam", name: null, headline: null, … }]
export function seen(profiles: string[], people: Person[] | null): Seen[] {
	return profiles.map((profile) => {
		const person = people?.find((one) => one.profile === profile);
		if (person === undefined) return unseen(profile);
		const { name, headline, location, picture } = person;
		return { profile, name, headline, location, pictureUrl: picture };
	});
}

// What to tell the user after adding, when not everything went on the list; null when it all did.
// Profiles on the blocklist are told apart from the ones that could not be read.
//
//   2 given, 2 leads back, nothing left out     → null
//   3 given, 2 back, rejected ["…/in/x"]        → "1 profile could not be added."
//   3 given, 1 back, 2 rejected                 → "2 profiles could not be added."
//   3 given, 2 back, blocked ["…/in/y"]         → "1 is on your blocklist."
//   4 given, 1 back, 1 rejected, 2 blocked      → "1 profile could not be added. 2 are on your blocklist."
export function shortfall(added: Added): string | null {
	const parts = [rejectedLine(added.rejected.length), blockedLine(added.blocked.length)];
	const said = parts.filter((part) => part !== null);
	if (said.length === 0) return null;
	return said.join(" ");
}

function rejectedLine(count: number): string | null {
	if (count === 0) return null;
	if (count === 1) return "1 profile could not be added.";
	return `${count} profiles could not be added.`;
}

function blockedLine(count: number): string | null {
	if (count === 0) return null;
	if (count === 1) return "1 is on your blocklist.";
	return `${count} are on your blocklist.`;
}

// How many people the page shows and how many of them are leads already:
//
//   tally(10, 0) → "10 people"
//   tally(10, 3) → "10 people · 3 already leads"
//   tally(1, 1)  → "1 person · 1 already a lead"
export function tally(people: number, leads: number): string {
	const shown = people === 1 ? "1 person" : `${people} people`;
	if (leads === 0) return shown;
	if (leads === 1) return `${shown} · 1 already a lead`;
	return `${shown} · ${leads} already leads`;
}

// Whether two reads of the page show the same people the same way, so an unchanged page does not
// re-render the list every few seconds.
function same(a: Person[] | null, b: Person[] | null): boolean {
	return JSON.stringify(a) === JSON.stringify(b);
}

// The profiles the page shows, as one string: React compares an effect's dependencies by value
// only for strings and numbers, so this changes only when the profiles do. A picture loading in
// changes `people` but not this, and does not ask the app again. Read back with `profilesOf`.
//
// | people               | key                                                           |
// | -------------------- | ------------------------------------------------------------- |
// | [jane, john]         | "https://www.linkedin.com/in/jane\nhttps://www.linkedin.com/in/john" |
// | [jane, with picture] | the same as [jane]                                            |
// | []                   | "" (the page is read and shows no one)                        |
// | null                 | null (the page is not read yet)                               |
export function profilesKey(people: Person[] | null): string | null {
	if (people === null) return null;
	return people.map((person) => person.profile).join("\n");
}

// The profiles in a key `profilesKey` made, in the page's order.
//
// | key                                   | profiles                            |
// | ------------------------------------- | ----------------------------------- |
// | "…/in/jane\n…/in/john"                | ["…/in/jane", "…/in/john"]          |
// | "…/in/jane"                           | ["…/in/jane"]                       |
// | ""                                    | [] (not `"".split("\n")`, which is [""], one empty profile) |
export function profilesOf(key: string): string[] {
	if (key === "") return [];
	return key.split("\n");
}

// Which of these profiles are leads, as the panel's next state: `ready` with the leads among them,
// or `failed` with why the app could not answer. Asks about these profiles only, never for every
// lead: that answer outgrew, at about 1,250 leads, the 1 MB Chrome takes in one message from the
// app, and Chrome closed the connection. A search page shows 10 people, well under the 100 one
// answer holds (src-tauri/src/search.rs, MAX_LIMIT).
//
// | profiles                  | jane a lead, john not | app unreachable                  |
// | ------------------------- | --------------------- | -------------------------------- |
// | [jane, john]              | ready, leads {jane}   | failed, "The Xsocial app closed…" |
// | []                        | ready, leads {}       | failed, …                        |
async function whichAreLeads(profiles: string[]): Promise<App> {
	const found = await safeAsync(() => desktop().listLeads({ profiles, limit: 100 }));
	if (found.errored()) return { state: "failed", error: found.error().message };
	const leads = found.unwrap().leads.map((lead) => lead.linkedinUrl);
	return { state: "ready", leads: new Set(leads) };
}

// The search page in tab `tabId`: its people, read now and every few seconds after, which of them
// are leads, and the user's picks. The caller keys its component by the page's address, so a
// new search or the next page starts with nothing picked.
export function usePeople(tabId: number) {
	const [app, setApp] = useState<App>({ state: "loading" });
	const [people, setPeople] = useState<Person[] | null>(null);
	const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
	const [adding, setAdding] = useState(false);
	const [problem, setProblem] = useState<string | null>(null);
	// How many times the app was reached: 0 until it is, then 1, and one more after each "Try
	// again" that reaches it. A new count asks about the page again.
	const [reached, setReached] = useState(0);

	// Reaches the app: stops at a reason not to go on (unreachable, or this extension outdated),
	// else counts one more time reached.
	const connect = useCallback(async () => {
		setApp({ state: "loading" });
		const stop = await blocked();
		if (stop) return setApp(stop);
		setReached((times) => times + 1);
	}, []);

	useEffect(() => {
		void connect();
	}, [connect]);

	// Which of the page's people are leads: asked once the app is reached and the page is read,
	// then again whenever the page shows other people (the next page of results). `current`
	// drops an answer that comes back after the page moved on, so it cannot overwrite the newer
	// one.
	const key = profilesKey(people);
	useEffect(() => {
		if (reached === 0 || key === null) return;
		let current = true;
		void whichAreLeads(profilesOf(key)).then((next) => {
			if (current) setApp(next);
		});
		return () => {
			current = false;
		};
	}, [reached, key]);

	useEffect(() => {
		let current = true;
		const read = async () => {
			const next = await readPage(tabId);
			if (current) setPeople((previous) => (same(previous, next) ? previous : next));
		};
		void read();
		const timer = setInterval(read, REREAD_MS);
		return () => {
			current = false;
			clearInterval(timer);
		};
	}, [tabId]);

	// Puts the profiles on the list, with what the page shows about each person. Those the app
	// took become leads on the page and leave the selection; the rest stay picked, with a word on
	// why.
	const add = useCallback(
		async (profiles: string[]) => {
			setAdding(true);
			setProblem(null);
			const added = await safeAsync(() => desktop().addLeads(seen(profiles, people)));
			setAdding(false);
			if (added.errored()) return setProblem(added.error().message);
			const taken = added.unwrap().leads.map((lead) => lead.linkedinUrl);
			setApp((now) => {
				if (now.state !== "ready") return now;
				return { state: "ready", leads: new Set([...now.leads, ...taken]) };
			});
			setSelected((now) => without(now, taken));
			setProblem(shortfall(added.unwrap()));
		},
		[people],
	);

	const toggle = useCallback((profile: string) => setSelected((now) => toggled(now, profile)), []);

	return { app, people, selected, setSelected, toggle, adding, problem, add, retry: connect };
}
