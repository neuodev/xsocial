import { describe, expect, it } from "vitest";

import { shown } from "@/hooks/pages";

const byName = (item: { name: string }) => item.name;
const items = (...names: string[]) => names.map((name) => ({ name }));

describe("shown", () => {
	it("lists the pages' items in order, each once, where it first appears", () => {
		const walked = {
			pages: [
				{ items: items("a", "b", "c"), next: "c" },
				{ items: items("c", "d"), next: "e" },
			],
			next: "e",
		};

		expect(shown(walked, byName)).toEqual({ items: items("a", "b", "c", "d"), next: "e" });
	});

	it("has no next after the last page", () => {
		const walked = { pages: [{ items: items("a"), next: null }], next: null };

		expect(shown(walked, byName)).toEqual({ items: items("a"), next: null });
	});
});
