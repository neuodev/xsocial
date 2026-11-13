import { RepositoryIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { ChangedFile, Diff, Snapshot } from "@/api";
import { anchorOf, baseName, laidOut, unordered } from "@/components/pulls/order";
import { pendingDiff } from "@/components/pulls/standing";

function file(path: string): ChangedFile {
	return {
		path,
		status: "modified",
		additions: 1,
		deletions: 0,
		patch: "@@ -1 +1 @@",
		previous: null,
	};
}

const snapshot: Snapshot = {
	files: [file("web/page.tsx"), file("db/0047.sql"), file("api/tests/a.rs"), file("README.md")],
	truncated: false,
};

// A diff of the snapshot, as `change` says.
function diff(change: Partial<Diff>): Diff {
	const waiting = pendingDiff({
		repositoryId: RepositoryIdSchema.parse("r1"),
		number: 118,
		headSha: "9f3c",
		me: "jane",
		now: 0,
	});
	return { ...waiting, id: "d1", ...change };
}

describe("laidOut", () => {
	it("lists every file in GitHub's order until the files are ordered", () => {
		const laid = laidOut(diff({ status: "building" }), snapshot);

		expect(laid.sections.map((section) => section.title)).toEqual(["Changed files"]);
		expect(laid.sections.at(0)?.files.map((shown) => shown.file.path)).toEqual([
			"web/page.tsx",
			"db/0047.sql",
			"api/tests/a.rs",
			"README.md",
		]);
		expect(laid.tests).toEqual([]);
	});

	it("lays the ordered files out by layer, then Other, the tests apart", () => {
		const built = diff({
			status: "built",
			layers: [{ id: "l1", name: "Schema", description: "SQL migrations." }],
			groups: [
				{ layer: "l1", files: [{ path: "db/0047.sql", why: "Adds the diffs table." }] },
				{
					layer: null,
					files: [
						{ path: "web/page.tsx", why: "Shows it." },
						{ path: "README.md", why: "Says how." },
					],
				},
			],
		});

		const laid = laidOut(built, snapshot);

		const shown = laid.sections.map((section) => ({
			title: section.title,
			description: section.description,
			paths: section.files.map((one) => one.file.path),
		}));
		expect(shown).toEqual([
			{ title: "Schema", description: "SQL migrations.", paths: ["db/0047.sql"] },
			{ title: "Other", description: null, paths: ["web/page.tsx", "README.md"] },
		]);
		expect(laid.sections.at(0)?.files.at(0)?.why).toBe("Adds the diffs table.");
		expect(laid.tests.map((test) => test.path)).toEqual(["api/tests/a.rs"]);
	});
});

describe("unordered", () => {
	it("shows a pull request's files under one heading, tests among them, no whys", () => {
		const laid = unordered(snapshot.files);

		expect(laid.sections.map((section) => section.title)).toEqual(["Changed files"]);
		expect(laid.sections.at(0)?.files.map((shown) => shown.why)).toEqual([null, null, null, null]);
		expect(laid.tests).toEqual([]);
	});
});

describe("the file tree's names", () => {
	it("anchors each file by its whole path, and names it by its last part", () => {
		expect(anchorOf("api/src/lib.rs")).toBe("file-api%2Fsrc%2Flib.rs");
		expect(baseName("api/src/lib.rs")).toBe("lib.rs");
		expect(baseName("README.md")).toBe("README.md");
	});
});
