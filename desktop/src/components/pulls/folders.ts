import type { ChangedFile } from "@/api";

// A layer's files as a folder tree, Zed's (its git panel's tree): each folder holding its
// files and folders, a chain of folders holding nothing but the next joined into one row
// ("src-tauri/src/differ"), folders and files in the order their first file is read in, so the
// tree keeps the layer's reading order as far as folders allow. Pure.
//
//   desktop/src/components/pulls/page.tsx, desktop/src/api.ts, docs/pulls.md
//     → desktop/src
//         components/pulls
//           page.tsx
//         api.ts
//       docs
//         pulls.md

// A row of the tree: a folder (its name, maybe a joined chain, and what it holds), or a file.
export type Node =
	| { kind: "folder"; key: string; name: string; children: Node[] }
	| { kind: "file"; key: string; name: string; file: ChangedFile };

// The tree of `files`, in their order.
export function treeOf(files: ChangedFile[]): Node[] {
	const root: Node[] = [];
	for (const file of files) place(root, file.path.split("/"), file, "");
	return root.map(joined);
}

// Puts `file` under `nodes`, by what is left of its path's parts: its folders made as first met,
// the file last.
function place(nodes: Node[], parts: string[], file: ChangedFile, above: string) {
	const [name, ...rest] = parts;
	if (name === undefined) return;
	if (rest.length === 0) {
		nodes.push({ kind: "file", key: file.path, name, file });
		return;
	}
	const key = `${above}${name}/`;
	let folder = nodes.find((node) => node.kind === "folder" && node.key === key);
	if (folder === undefined) {
		folder = { kind: "folder", key, name, children: [] };
		nodes.push(folder);
	}
	if (folder.kind === "folder") place(folder.children, rest, file, key);
}

// A folder holding nothing but one folder, joined with it into one row, all the way down:
// "src" › "tauri" › [lib.rs, main.rs] → "src/tauri" › [lib.rs, main.rs].
function joined(node: Node): Node {
	if (node.kind === "file") return node;
	const only = node.children.length === 1 ? node.children.at(0) : undefined;
	if (only !== undefined && only.kind === "folder") {
		return joined({ ...only, name: `${node.name}/${only.name}` });
	}
	return { ...node, children: node.children.map(joined) };
}

// The paths of every file under `node`, itself for a file, in the tree's order: what its box
// stands for.
//
//   desktop/src › [api.ts, components/pulls › [page.tsx]] → [desktop/src/api.ts, …/page.tsx]
export function pathsUnder(node: Node): string[] {
	if (node.kind === "file") return [node.file.path];
	return node.children.flatMap(pathsUnder);
}

// A path's folder, as a file's header writes it after its name: "desktop/src/" for
// "desktop/src/api.ts"; none at the root.
export function folderOf(path: string): string {
	const slash = path.lastIndexOf("/");
	if (slash < 0) return "";
	return path.slice(0, slash + 1);
}
