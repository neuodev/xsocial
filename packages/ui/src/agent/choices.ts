import { type Referable, type ReferableKind, type ReferencePage, safeAsync } from "@xsocial/common";

import type { Command } from "@/agent/commands";
import type { Reference } from "@/agent/reference";
import type { Mention } from "@/agent/source";

// The "@" menu's sections: the kinds one can search in alone ("Search in"), the page beside the
// extension's panel, the org's ideas and posts, then (once a word is typed) its leads, library
// files, channels, members, the user's settings and the strategy; and the "/" menu's one,
// "Commands" (commands.ts). The menu shows them in the order its choices come in (`sectionsOf`).
export const SECTIONS = [
	"Commands",
	"Search in",
	"This tab",
	"Ideas",
	"Posts",
	"Leads",
	"Library",
	"Channels",
	"Members",
	"Settings",
	"Strategy",
] as const;
export type Section = (typeof SECTIONS)[number];

// A kind "@" can search in alone, named by the word typed first ("@leads jane"): its kind, its
// section, and the words that name it, whatever their case; the first is what picking it from
// the menu writes.
export type Scope = { kind: ReferableKind; section: Section; names: readonly string[] };

export const SCOPES: readonly Scope[] = [
	{ kind: "idea", section: "Ideas", names: ["ideas", "idea"] },
	{ kind: "publication", section: "Posts", names: ["posts", "post"] },
	{ kind: "lead", section: "Leads", names: ["leads", "lead"] },
	{ kind: "asset", section: "Library", names: ["library", "files", "file"] },
	{ kind: "channel", section: "Channels", names: ["channels", "channel"] },
	{ kind: "member", section: "Members", names: ["members", "member"] },
	{ kind: "setting", section: "Settings", names: ["settings", "setting"] },
	{ kind: "strategy", section: "Strategy", names: ["strategy"] },
];

// The section each kind the app finds sits in.
const SECTION_OF: Record<ReferableKind, Section> = {
	idea: "Ideas",
	publication: "Posts",
	lead: "Leads",
	asset: "Library",
	channel: "Channels",
	member: "Members",
	setting: "Settings",
	strategy: "Strategy",
};

// One thing the "@" menu offers: a reference (the chip it will be, a line saying more beside it,
// such as an idea's tags or a post's status, and its section), or a kind to search in alone; or
// one the "/" menu offers, a command.
export type Choice =
	| { kind: "reference"; reference: Reference; detail: string | null; section: Section }
	| { kind: "scope"; scope: Scope; section: Section }
	| { kind: "command"; command: Command; section: Section };

// What was typed after "@", read: the kind it searches in, when its first word names one and a
// space follows, and the words to find.
//
// | typed          | scope    | words    |
// | -------------- | -------- | -------- |
// | `leads jane`   | Leads    | `jane`   |
// | `Settings `    | Settings | ``       |
// | `leads`        | none     | `leads`  |
// | `hiring plan`  | none     | `hiring plan` |
export function typedOf(query: string): { scope: Scope | null; words: string } {
	const split = /^(\S+)\s(.*)$/s.exec(query);
	const first = split?.at(1);
	const rest = split?.at(2);
	if (first === undefined || rest === undefined) return { scope: null, words: query.trim() };
	const scope = SCOPES.find((each) => each.names.includes(first.toLowerCase()));
	if (scope === undefined) return { scope: null, words: query.trim() };
	return { scope, words: rest.trim() };
}

// The app's search: a page of what holds `query`'s words, of `kind` only from `from`, or of
// every kind for none (`AgentSource.searchReferences`).
export type Search = (search: {
	query: string;
	kind: ReferableKind | null;
	from: string | null;
}) => Promise<ReferencePage>;

// What "@" offers, and how to ask for what comes after it: the next page of the kind searched
// in, as the menu scrolls near its end; null when there is no more (and searching everywhere).
export type Offer = { choices: Choice[]; more: (() => Promise<Offer>) | null };

// What "@" offers for `query`, what was typed after it (`typedOf`):
// - in one kind ("leads jane"), only what the app finds of it, a page at a time;
// - else, at once, without waiting on the app: the mentions the app offers (the tab beside the
//   extension's panel) and the kinds to search in alone, Zed-style: every kind with nothing
//   typed, below the tab; else those whose name starts with what was typed, first, so Enter
//   picks one. What the app finds of every kind comes as the menu's `more`, which it asks for
//   at once (a row's skeleton in its place meanwhile), added under them.
// A search that fails says why (`report`) and leaves the rest.
//
//   "" in the extension, the tab on Jane's profile → Jane Doe | LinkedIn, Search in: Ideas …
//                                                     Strategy; then 5 ideas, 5 posts, …
//   "s"                                             → Search in: Settings, Strategy; then
//                                                     what holds "s"
//   "hiring" in the window                          → the ideas, posts, leads, … about hiring
//   "leads jane"                                    → the 10 first leads holding "jane", and more
export async function choicesFor({
	offered,
	query,
	search,
	report,
}: {
	offered: Mention[];
	query: string;
	search: Search;
	report: (error: string) => void;
}): Promise<Offer> {
	const { scope, words } = typedOf(query);
	if (scope !== null) return pageIn({ kind: scope.kind, words, from: null, search, report });
	const now = instantChoices(offered, words);
	const everywhere = async (): Promise<Offer> => {
		const found = await searched({
			search: () => search({ query: words, kind: null, from: null }),
			report,
		});
		return { choices: found.found.map(foundChoice), more: null };
	};
	return { choices: now, more: everywhere };
}

// What "@" offers before the app answers: with nothing typed, the tab, then every kind; with
// something typed, the kinds whose name it starts first (so Enter searches in one), then the tab.
function instantChoices(offered: Mention[], words: string): Choice[] {
	if (words === "") return [...pageChoices(offered, words), ...scopeChoices(words)];
	return [...scopeChoices(words), ...pageChoices(offered, words)];
}

// A page of what of `kind` holds `words`, from `from` (the first for null), and how to ask for
// the page after it.
//
//   leads holding "jane", from null → Jane Doe … (10), more: the 10 from the 11th
async function pageIn({
	kind,
	words,
	from,
	search,
	report,
}: {
	kind: ReferableKind;
	words: string;
	from: string | null;
	search: Search;
	report: (error: string) => void;
}): Promise<Offer> {
	const page = await searched({ search: () => search({ query: words, kind, from }), report });
	return {
		choices: page.found.map(foundChoice),
		more: moreAfter({ kind, words, next: page.next, search, report }),
	};
}

function moreAfter({
	kind,
	words,
	next,
	search,
	report,
}: {
	kind: ReferableKind;
	words: string;
	next: string | null;
	search: Search;
	report: (error: string) => void;
}): (() => Promise<Offer>) | null {
	if (next === null) return null;
	return () => pageIn({ kind, words, from: next, search, report });
}

// A search's page; an empty last one, its error reported, when it failed.
async function searched({
	search,
	report,
}: {
	search: () => Promise<ReferencePage>;
	report: (error: string) => void;
}): Promise<ReferencePage> {
	const page = await safeAsync(search);
	if (page.errored()) {
		report(page.error().message);
		return { found: [], next: null };
	}
	return page.unwrap();
}

// The kinds to search in alone that what was typed starts the name of, from its first letter:
// every kind for nothing typed. What the app finds for it comes after them, so a word that only
// starts like a kind's name still finds what holds it.
//
//   "" → all eight; "s" → Settings, Strategy; "lea" → Leads; "st" → Strategy; "hiring" → none
export function scopeChoices(words: string): Choice[] {
	const typed = words.toLowerCase();
	return SCOPES.filter((scope) => named(scope, typed)).map((scope) => ({
		kind: "scope",
		scope,
		section: "Search in",
	}));
}

function named(scope: Scope, typed: string): boolean {
	if (typed === "") return true;
	return scope.names.some((name) => name.startsWith(typed));
}

// What picking a kind to search in writes after the "@": its name and a space ("leads "), so the
// menu goes on searching in it.
export function scopeText(scope: Scope): string {
	const name = scope.names.at(0);
	if (name === undefined) return "";
	return `${name} `;
}

// The mentions whose name starts with what was typed, as the chips they put in: the page by
// what it is now ("Jane Doe | LinkedIn"), or its "@name" while that is not known.
//
//   "" or "pa" → the page; "hiring" → none
export function pageChoices(offered: Mention[], query: string): Choice[] {
	return offered
		.filter((mention) => mention.name.startsWith(query.trim().toLowerCase()))
		.map((mention) => ({
			kind: "reference",
			reference: { kind: "page", id: mention.name, title: pageTitle(mention) },
			detail: null,
			section: "This tab",
		}));
}

function pageTitle(mention: Mention): string {
	if (mention.detail === null) return `@${mention.name}`;
	return mention.detail;
}

// Something the app found, as the menu offers it, in its kind's section.
//
//   { idea, i1, "Why we hire slowly", "Hiring" }  → Ideas: "Why we hire slowly", "Hiring"
//   { lead, l1, "Jane Doe", "Founder at Acme" }   → Leads: "Jane Doe", "Founder at Acme"
export function foundChoice(found: Referable): Choice {
	return {
		kind: "reference",
		reference: { kind: found.kind, id: found.id, title: found.title },
		detail: found.detail,
		section: SECTION_OF[found.kind],
	};
}

// A choice's key among the menu's rows: "lead:l1", "scope:lead" for a kind to search in, or
// "command:compact".
export function keyOf(choice: Choice): string {
	if (choice.kind === "scope") return `scope:${choice.scope.kind}`;
	if (choice.kind === "command") return `command:${choice.command.name}`;
	return `${choice.reference.kind}:${choice.reference.id}`;
}

// The choices in their sections, each section where its first choice is, leaving out those with
// none; each with its place in the whole list (what ↑ and ↓ count).
//
//   [idea A, post B, idea C] → Ideas (A at 0, C at 2), Posts (B at 1)
//   [scope Leads, idea A]    → Search in (Leads at 0), Ideas (A at 1)
export function sectionsOf(
	choices: Choice[],
): { section: Section; entries: { choice: Choice; at: number }[] }[] {
	const entries = choices.map((choice, at) => ({ choice, at }));
	const sections = [...new Set(choices.map((choice) => choice.section))];
	return sections.map((section) => ({
		section,
		entries: entries.filter((entry) => entry.choice.section === section),
	}));
}
