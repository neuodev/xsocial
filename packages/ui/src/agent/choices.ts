import { type Referable, type ReferableKind, safeAsync } from "@xsocial/common";

import type { Reference } from "@/agent/reference";
import type { Mention } from "@/agent/source";

// The "@" menu's sections, in its order: the page beside the extension's panel, then the org's
// ideas and posts, then (once a word is typed) its leads, library files, channels, members, the
// user's settings and the strategy.
export const SECTIONS = [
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

// One thing the "@" menu offers: the reference its chip will be, a line saying more beside it
// (an idea's tags, a post's status), and its section.
export type Choice = { reference: Reference; detail: string | null; section: Section };

// What "@" offers for `query`, what was typed after it: the mentions the app offers whose name
// starts with it, then the ideas and posts holding its words (`search`, the app's). A search
// that fails says why (`report`) and leaves only the mentions.
//
//   "" in the extension, the tab on Jane's profile → Jane Doe | LinkedIn, 5 ideas, 5 posts
//   "hiring" in the window                          → the ideas, then the posts, about hiring
export async function choicesFor({
	offered,
	query,
	search,
	report,
}: {
	offered: Mention[];
	query: string;
	search: (query: string) => Promise<Referable[]>;
	report: (error: string) => void;
}): Promise<Choice[]> {
	const pages = pageChoices(offered, query);
	const found = await safeAsync(() => search(query));
	if (found.errored()) {
		report(found.error().message);
		return pages;
	}
	return [...pages, ...found.unwrap().map(foundChoice)];
}

// The mentions whose name starts with what was typed, as the chips they put in: the page by
// what it is now ("Jane Doe | LinkedIn"), or its "@name" while that is not known.
//
//   "" or "pa" → the page; "hiring" → none
export function pageChoices(offered: Mention[], query: string): Choice[] {
	return offered
		.filter((mention) => mention.name.startsWith(query.trim().toLowerCase()))
		.map((mention) => ({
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
		reference: { kind: found.kind, id: found.id, title: found.title },
		detail: found.detail,
		section: SECTION_OF[found.kind],
	};
}

// The choices in their sections, in the menu's order, leaving out those with none; each with its
// place in the whole list (what ↑ and ↓ count).
//
//   [idea A, post B, idea C] → Ideas (A at 0, C at 2), Posts (B at 1)
export function sectionsOf(
	choices: Choice[],
): { section: Section; entries: { choice: Choice; at: number }[] }[] {
	const entries = choices.map((choice, at) => ({ choice, at }));
	return SECTIONS.map((section) => ({
		section,
		entries: entries.filter((entry) => entry.choice.section === section),
	})).filter((grouped) => grouped.entries.length > 0);
}
