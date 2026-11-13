import type { RepositoryId } from "@xsocial/common";

import type { ChangedFile, Side } from "@/api";

// What a pull request's page draws as a picture rather than as its patch: an SVG, before and
// after the change, side by side (picture.tsx), as GitHub's "rich diff" and Zed's image viewer
// show one; its header's switch shows its patch again. Pure.

// Whether the file at `path` is drawn as a picture at first: an SVG, whatever its case.
//
//   "web/logo.svg" → true; "icons/A.SVG" → true; "web/logo.png" → false (GitHub gives no text)
export function isPicture(path: string): boolean {
	return path.toLowerCase().endsWith(".svg");
}

// The sides a file is drawn on, in order: an added file only after, a removed one only before,
// any other before then after.
//
//   added → ["head"]; removed → ["base"]; modified, renamed → ["base", "head"]
export function sidesOf(file: ChangedFile): Side[] {
	if (file.status === "added") return ["head"];
	if (file.status === "removed") return ["base"];
	return ["base", "head"];
}

// The commits a pull request's files are read at: its repository, and the head and base its files
// were listed at (its diff's, once prepared; GitHub's now, before).
export type Commits = { repositoryId: RepositoryId; head: string; base: string };

// Where a file is read on `side`: its path at that side's commit, its path before on the base of
// one renamed or copied; none where it isn't (an added file's base, a removed file's head).
//
// | status   | path    | previous | head            | base          |
// | -------- | ------- | -------- | --------------- | ------------- |
// | modified | a.svg   |          | a.svg @ head    | a.svg @ base  |
// | added    | a.svg   |          | a.svg @ head    | none          |
// | removed  | a.svg   |          | none            | a.svg @ base  |
// | renamed  | b/a.svg | a.svg    | b/a.svg @ head  | a.svg @ base  |
export function whereOn(
	file: ChangedFile,
	side: Side,
	commits: Commits,
): { repositoryId: RepositoryId; path: string; commit: string } | null {
	if (side === "head") {
		if (file.status === "removed") return null;
		return { repositoryId: commits.repositoryId, path: file.path, commit: commits.head };
	}
	if (file.status === "added") return null;
	const path = file.previous ?? file.path;
	return { repositoryId: commits.repositoryId, path, commit: commits.base };
}

// An SVG's text as an image's source, a data URL: drawn by an `<img>`, it runs none of its
// scripts and loads nothing from elsewhere, whatever the pull request put in it.
//
//   "<svg/>" → "data:image/svg+xml;charset=utf-8,%3Csvg%2F%3E"
export function sourceOf(text: string): string {
	return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(text)}`;
}

// What a side is called over its picture.
//
//   base → "Before"; head → "After"
export function sideName(side: Side): string {
	if (side === "base") return "Before";
	return "After";
}
