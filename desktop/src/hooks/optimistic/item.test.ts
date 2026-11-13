import { describe, expect, it } from "vitest";

import type { Loaded } from "@/hooks/command";
import { without } from "@/hooks/optimistic/item";
import type { Pages } from "@/hooks/pages";

/** A ready list of the items `ids`, more to load from "d". */
function ready(ids: string[]): Loaded<Pages<string>> {
	return { state: "ready", data: { items: ids, next: "d", total: null } };
}

/** Each item is its own id: "a" → "a". */
const self = (id: string) => id;

describe("without", () => {
	it("hides the items that left, keeping the rest and where the next page starts", () => {
		expect(without(ready(["a", "b", "c"]), new Set(["b"]), self)).toEqual(ready(["a", "c"]));
	});

	it("leaves the list as it was when nothing left", () => {
		const pages = ready(["a", "b"]);
		expect(without(pages, new Set(), self)).toBe(pages);
	});

	it("leaves a list still loading, or failed, as it is", () => {
		const loading: Loaded<Pages<string>> = { state: "loading" };
		expect(without(loading, new Set(["a"]), self)).toBe(loading);
	});
});
