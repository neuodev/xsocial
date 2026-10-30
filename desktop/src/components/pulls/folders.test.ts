import { describe, expect, it } from "vitest";

import type { ChangedFile } from "@/api";
import { folderOf, type Node, treeOf } from "@/components/pulls/folders";

function file(path: string): ChangedFile {
	return { path, status: "modified", additions: 1, deletions: 0, patch: null, previous: null };
}

// The tree as indented lines, folders ending in "/".
function drawn(nodes: Node[], depth = 0): string[] {
	return nodes.flatMap((node) => {
		const indent = "  ".repeat(depth);
		if (node.kind === "file") return [`${indent}${node.name}`];
		return [`${indent}${node.name}/`, ...drawn(node.children, depth + 1)];
	});
}

describe("treeOf", () => {
	it("nests files by folder, joining folders that hold only one folder", () => {
		const tree = treeOf([
			file("desktop/src/components/pulls/page.tsx"),
			file("desktop/src/components/pulls/file.tsx"),
			file("desktop/src/api.ts"),
			file("desktop/src-tauri/src/differ/plan.rs"),
			file("docs/pulls.md"),
			file("README.md"),
		]);

		expect(drawn(tree)).toEqual([
			"desktop/",
			"  src/",
			"    components/pulls/",
			"      page.tsx",
			"      file.tsx",
			"    api.ts",
			"  src-tauri/src/differ/",
			"    plan.rs",
			"docs/",
			"  pulls.md",
			"README.md",
		]);
	});

	it("keeps folders and files in the order their first file is read in", () => {
		const tree = treeOf([file("web/b.ts"), file("api/a.rs"), file("web/a.ts")]);

		expect(drawn(tree)).toEqual(["web/", "  b.ts", "  a.ts", "api/", "  a.rs"]);
	});
});

describe("folderOf", () => {
	it("writes a file's folder as its header does", () => {
		expect(folderOf("desktop/src/api.ts")).toBe("desktop/src/");
		expect(folderOf("README.md")).toBe("");
	});
});
