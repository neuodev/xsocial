import type { Lead, LeadPage } from "@/api";

// The rules behind the Leads screen's infinite scroll, kept apart from React so they are tested on
// their own (pages.test.ts). The screen loads the leads matching its search a page at a time
// (src-tauri/src/search.rs): the first page, reloaded whenever the app says something changed,
// then the pages after it, each asked for from where the leads loaded so far end.

// How many leads a page holds: about a screen and a half of rows.
export const PAGE = 50;

// The leads loaded so far, in order, each once.
//
// A page starts at an offset into the matching leads, and offsets move when the list changes.
// Removing a lead from the first page and reloading it pulls the next page's first lead into it,
// so that lead is in both: it shows once, where it first appears.
//
//   pages [a b c] [c d e] → [a b c d e]   (c pulled into the reloaded first page)
//   pages [a b] [c d]     → [a b c d]
//   pages []              → []
export function loadedLeads(pages: readonly LeadPage[]): Lead[] {
	const leads = pages.flatMap((page) => page.leads);
	// Each id's first index: built from the last entry to the first, so an earlier index
	// overwrites a later one.
	const entries = leads.map((lead, index): [string, number] => [lead.id, index]);
	const firstIndex = new Map(entries.reverse());
	return leads.filter((lead, index) => firstIndex.get(lead.id) === index);
}

// Where the next page starts, the number of leads loaded so far, as the list stands now; null
// once every matching lead is loaded. The first page, the latest reloaded, has the latest total.
//
//   pages [a b c] of 120 → 3
//   pages [a b c] of 3   → null
//   no pages             → null
export function nextOffset(pages: readonly LeadPage[]): number | null {
	const first = pages.at(0);
	if (first === undefined) return null;
	const loaded = loadedLeads(pages).length;
	if (loaded >= first.total) return null;
	return loaded;
}

// The pages with the leads just removed taken out, so the leads loaded line up with the list as
// it stands, and the next page starts where it should.
//
//   pages [a b] [c d], removed [b, c] → [a] [d]
export function without(pages: readonly LeadPage[], removed: readonly string[]): LeadPage[] {
	return pages.map((page) => ({
		...page,
		leads: page.leads.filter((lead) => !removed.includes(lead.id)),
	}));
}
