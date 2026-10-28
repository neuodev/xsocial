import { describe, expect, it } from "vitest";
import * as Y from "yjs";

import { changeOf, fillTree, treeOf, writeTree } from "@/live/tree";

type Doc = { [key: string]: unknown };

// A strategy, small: a section with a line, a list of audiences, a share, a role.
const STRATEGY: Doc = {
	positioning: { oneLiner: "Payroll", category: null },
	audiences: [{ name: "CTOs" }, { name: "Founders" }],
	share: 40,
	role: null,
};

// A copy holding `json`, as the keeper fills it.
function copyOf(json: Doc): Y.Doc {
	const doc = new Y.Doc();
	fillTree(doc.getMap("strategy"), json);
	return doc;
}

// The tree as JSON, read back by the shape a strategy has.
function jsonOf(doc: Y.Doc): unknown {
	return treeOf(doc.getMap("strategy"));
}

// A form's change: what the tree holds now, and what the form makes of it.
function change(doc: Y.Doc, edit: (json: Doc) => Doc) {
	const before = structuredClone(documentOf(doc));
	writeTree(doc.getMap("strategy"), before, edit(structuredClone(before)));
}

// The tree's JSON as a document; every test's tree reads as one.
function documentOf(doc: Y.Doc): Doc {
	const json = jsonOf(doc);
	if (typeof json !== "object" || json === null || Array.isArray(json))
		throw new Error("not a document");
	return Object.fromEntries(Object.entries(json));
}

// Two copies of one strategy, as two windows hold them, kept in step.
function linked(): [Y.Doc, Y.Doc] {
	const a = copyOf(STRATEGY);
	const b = new Y.Doc();
	Y.applyUpdate(b, Y.encodeStateAsUpdate(a));
	return [a, b];
}

// Brings each copy what the other has: two windows hearing each other's updates.
function sync(a: Y.Doc, b: Y.Doc) {
	Y.applyUpdate(a, Y.encodeStateAsUpdate(b, Y.encodeStateVector(a)));
	Y.applyUpdate(b, Y.encodeStateAsUpdate(a, Y.encodeStateVector(b)));
}

describe("fillTree and treeOf", () => {
	it("reads back the JSON it was filled with", () => {
		expect(jsonOf(copyOf(STRATEGY))).toEqual(STRATEGY);
	});
});

describe("writeTree", () => {
	it("writes a line typed on, a list grown, a number and a text set from none", () => {
		const doc = copyOf(STRATEGY);

		change(doc, (json) => ({
			...json,
			positioning: { oneLiner: "Payroll for SMEs", category: null },
			audiences: [{ name: "CTOs" }, { name: "Founders" }, { name: "HR leads" }],
			share: 50,
			role: "CTO",
		}));

		expect(jsonOf(doc)).toEqual({
			positioning: { oneLiner: "Payroll for SMEs", category: null },
			audiences: [{ name: "CTOs" }, { name: "Founders" }, { name: "HR leads" }],
			share: 50,
			role: "CTO",
		});
	});

	it("takes an item out of a list, and a text back to none", () => {
		const doc = copyOf({ ...STRATEGY, role: "CTO" });

		change(doc, (json) => ({ ...json, audiences: [{ name: "Founders" }], role: null }));

		expect(jsonOf(doc)).toMatchObject({ audiences: [{ name: "Founders" }], role: null });
	});

	it("keeps both members' typing in one line, made at once", () => {
		const [a, b] = linked();

		change(a, (json) => ({ ...json, positioning: { oneLiner: "Fast Payroll", category: null } }));
		change(b, (json) => ({
			...json,
			positioning: { oneLiner: "Payroll in Egypt", category: null },
		}));
		sync(a, b);

		expect(jsonOf(a)).toEqual(jsonOf(b));
		expect(jsonOf(a)).toMatchObject({ positioning: { oneLiner: "Fast Payroll in Egypt" } });
	});

	it("keeps an audience one member added and another's edit of a different one", () => {
		const [a, b] = linked();

		change(a, (json) => ({
			...json,
			audiences: [{ name: "CTOs" }, { name: "Founders" }, { name: "HR leads" }],
		}));
		change(b, (json) => ({ ...json, audiences: [{ name: "Tech CTOs" }, { name: "Founders" }] }));
		sync(a, b);

		expect(jsonOf(a)).toEqual(jsonOf(b));
		expect(jsonOf(a)).toMatchObject({
			audiences: [{ name: "Tech CTOs" }, { name: "Founders" }, { name: "HR leads" }],
		});
	});

	it("leaves what another member changed elsewhere meanwhile", () => {
		const [a, b] = linked();
		change(b, (json) => ({ ...json, share: 60 }));
		sync(a, b);

		// A's form still holds the share it read before B's change, and edits the line.
		writeTree(a.getMap("strategy"), STRATEGY, {
			...STRATEGY,
			positioning: { oneLiner: "Payroll for SMEs", category: null },
		});

		expect(jsonOf(a)).toMatchObject({ share: 60, positioning: { oneLiner: "Payroll for SMEs" } });
	});
});

describe("changeOf", () => {
	it("finds the one span that changed", () => {
		expect(changeOf("Payroll", "Payroll for SMEs")).toEqual({
			at: 7,
			removed: 0,
			added: " for SMEs",
		});
		expect(changeOf("abcd", "axd")).toEqual({ at: 1, removed: 2, added: "x" });
		expect(changeOf("same", "same")).toEqual({ at: 4, removed: 0, added: "" });
	});
});
