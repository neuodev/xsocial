import type { ChangedFile, Diff, Layer, Snapshot } from "@/api";

// A pull request's changed files as its page lays them out (docs/pulls.md, §6.3): once ordered,
// a section per layer holding files, in the layers' order, then Other, each file with why it
// changed, then the tests, set apart; until then, every file in GitHub's order. Pure.

// A file as a section shows it: as GitHub listed it, and why it changed once ordered.
export type Shown = { file: ChangedFile; why: string | null };

// A section: its heading ("Schema", "Other", "Changed files"), what its layer holds, and its files.
export type Section = { key: string; title: string; description: string | null; files: Shown[] };

// The sections, and the tests set apart (none until ordered: they are among the files then).
export type Laid = { sections: Section[]; tests: ChangedFile[] };

// `files` as any diff viewer shows them, in GitHub's order under one heading, "Changed files",
// none set apart: a pull request not prepared for review, or whose diff isn't built yet.
//
//   [a.rs, b.test.ts] → Changed files [a.rs, b.test.ts], no tests apart
export function unordered(files: ChangedFile[]): Laid {
	const shown = files.map((file) => ({ file, why: null }));
	return {
		sections: [{ key: "files", title: "Changed files", description: null, files: shown }],
		tests: [],
	};
}

// The page's sections of `snapshot`'s files, by `diff`'s groups once built.
//
// | diff                                    | sections                         | tests          |
// | --------------------------------------- | -------------------------------- | -------------- |
// | built: Schema [b.sql], Other [d.md]     | Schema [b.sql], Other [d.md]     | those left out |
// | waiting, building, failed               | Changed files [every file]       | none           |
export function laidOut(diff: Diff, snapshot: Snapshot): Laid {
	const byPath = new Map(snapshot.files.map((file) => [file.path, file]));
	if (diff.groups === null) return unordered(snapshot.files);

	// Each group's files as GitHub listed them, in Claude's order, each with its why.
	const sections = diff.groups.map((group) => {
		const layer = layerOf(group.layer, diff.layers);
		const files = group.files.flatMap((placed) => {
			const file = byPath.get(placed.path);
			if (file === undefined) return [];
			return [{ file, why: placed.why }];
		});
		return {
			key: group.layer ?? "other",
			title: layer === null ? "Other" : layer.name,
			description: layer === null ? null : layer.description,
			files,
		};
	});

	// The tests: the files no group placed, in GitHub's order.
	const placed = new Set(diff.groups.flatMap((group) => group.files.map((file) => file.path)));
	const tests = snapshot.files.filter((file) => !placed.has(file.path));
	return { sections, tests };
}

// The diff's layer of `id`; none for Other.
function layerOf(id: string | null, layers: Layer[]): Layer | null {
	if (id === null) return null;
	return layers.find((layer) => layer.id === id) ?? null;
}

// Where a file's card is on the page, for the file tree to scroll to: "file-api%2Fsrc%2Flib.rs".
export function anchorOf(path: string): string {
	return `file-${encodeURIComponent(path)}`;
}

// The last part of a path, as the file tree names a file: "api/src/lib.rs" → "lib.rs".
export function baseName(path: string): string {
	return path.split("/").at(-1) ?? path;
}
