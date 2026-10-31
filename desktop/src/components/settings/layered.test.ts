import { describe, expect, it } from "vitest";

import {
	added,
	changed,
	type Line,
	linesOf,
	moved,
	removed,
	savedOf,
} from "@/components/settings/layered";

// Kept layers named `names`, each its own id: "A" is `a`.
function lines(...names: string[]): Line[] {
	return linesOf(
		names.map((name) => ({ id: name.toLowerCase(), name, description: `${name}'s files` })),
	);
}

const names = (shown: Line[]) => shown.map((line) => line.name);

describe("savedOf", () => {
	it("saves each kept layer by its id and a new one without", () => {
		const shown = added(lines("Schema"), { key: "new-1", name: "Docs", description: "docs/" });

		expect(savedOf(shown)).toEqual([
			{ id: "schema", name: "Schema", description: "Schema's files" },
			{ name: "Docs", description: "docs/" },
		]);
	});
});

describe("changed", () => {
	it("renames or describes one layer in its place", () => {
		const shown = changed(lines("Schema", "UI"), "ui", { name: "Web" });

		expect(names(shown)).toEqual(["Schema", "Web"]);
		expect(changed(shown, "schema", { description: "SQL" }).at(0)?.description).toBe("SQL");
	});
});

describe("removed", () => {
	it("takes one layer away, the others in their order", () => {
		expect(names(removed(lines("A", "B", "C"), "b"))).toEqual(["A", "C"]);
	});
});

describe("moved", () => {
	it("moves a layer up to where another is", () => {
		expect(names(moved(lines("A", "B", "C"), "c", "a"))).toEqual(["C", "A", "B"]);
		expect(names(moved(lines("A", "B", "C"), "c", "b"))).toEqual(["A", "C", "B"]);
	});

	it("moves a layer down to where another is", () => {
		expect(names(moved(lines("A", "B", "C"), "a", "c"))).toEqual(["B", "C", "A"]);
		expect(names(moved(lines("A", "B", "C"), "a", "b"))).toEqual(["B", "A", "C"]);
	});

	it("leaves the list as it was for a layer that isn't there", () => {
		expect(names(moved(lines("A", "B"), "a", "z"))).toEqual(["A", "B"]);
	});
});
