import { describe, expect, it } from "vitest";

import { MOST_RECENT, opensOf, type Recent, recentAfter } from "@/components/spotlight/recents";

const page = (id: string): Recent => ({ kind: "place", id, title: id, detail: null });
const lead = (id: string): Recent => ({ kind: "lead", id, title: "Jane Doe", detail: null });

describe("recentAfter", () => {
	it("puts what was opened first, once, keeping the most recent", () => {
		const ids = (recents: Recent[]) => recents.map((recent) => recent.id);
		expect(ids(recentAfter([page("leads"), page("content/ideas")], page("content/refs")))).toEqual([
			"content/refs",
			"leads",
			"content/ideas",
		]);
		expect(ids(recentAfter([page("leads"), page("content/ideas")], page("content/ideas")))).toEqual(
			["content/ideas", "leads"],
		);
		const full = ["a", "b", "c", "d", "e"].map(page);
		expect(recentAfter(full, lead("l1"))).toHaveLength(MOST_RECENT);
	});

	it("tells a page and a thing of the same id apart", () => {
		expect(recentAfter([page("l1")], lead("l1"))).toHaveLength(2);
	});
});

describe("opensOf", () => {
	it("reads a page as it is now, and none for one since removed", () => {
		expect(opensOf(page("content/ideas"))).toMatchObject({
			kind: "place",
			place: { title: "Ideas" },
		});
		expect(opensOf(page("content/old"))).toBeNull();
	});

	it("reads a thing as it was found, and none for the library's files", () => {
		expect(opensOf(lead("l1"))).toMatchObject({ kind: "thing", thing: { title: "Jane Doe" } });
		expect(opensOf({ kind: "asset", id: "a1", title: "deck.pdf", detail: null })).toBeNull();
	});
});
