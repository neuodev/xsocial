import { type RepositoryId, type Result, safe } from "@xsocial/common";
import { useEffect, useState } from "react";

import { api, type Content } from "@/api";

// A pull request's files as they stand before and after the change, asked of the app
// (repository_content) as their pictures come on screen (picture.tsx), and kept: a file at one
// commit never changes, so a picture scrolled away (the list unmounts it) and back is drawn at
// once, never asked twice.

// Which file: the repository's file at `path`, at commit `commit`.
export type Asked = { repositoryId: RepositoryId; path: string; commit: string };

// A file as fetched: its text (null where the commit has no such file), or why it couldn't be
// (too large, not text, GitHub unreachable), said in place rather than toasted, one per picture.
export type Fetched = { state: "ready"; text: string | null } | { state: "failed"; error: string };

// The files fetched, and those being fetched, by their key.
const fetched = new Map<string, Fetched>();
const fetching = new Map<string, Promise<Fetched>>();

// A file's key: "r1\n1d5fe91\nweb/logo.svg".
function keyOf({ repositoryId, path, commit }: Asked): string {
	return `${repositoryId}\n${commit}\n${path}`;
}

// The file asked, fetched once however many ask it at once: its pictures, and its patch coloured
// from the whole file (list.tsx).
export function fetchFile(asked: Asked): Promise<Fetched> {
	const key = keyOf(asked);
	const known = fetched.get(key);
	if (known !== undefined) return Promise.resolve(known);
	const running = fetching.get(key);
	if (running !== undefined) return running;
	const started = safe(() => api.repositoryContent(asked)).then((result) => {
		const file = fetchedOf(result);
		fetched.set(key, file);
		fetching.delete(key);
		return file;
	});
	fetching.set(key, started);
	return started;
}

// What the app answered for a file: its text, or its error's words.
function fetchedOf(result: Result<Content>): Fetched {
	if (result.errored()) return { state: "failed", error: result.error().message };
	return { state: "ready", text: result.unwrap().text };
}

// The file asked, as fetched; null while it is fetched.
export function useFile(asked: Asked): Fetched | null {
	const { repositoryId, path, commit } = asked;
	const key = keyOf(asked);
	const [file, setFile] = useState<{ key: string; fetched: Fetched } | null>(null);
	const known = fetched.get(key);

	// Fetched once on screen, unless it already was; dropped if the picture left meanwhile.
	useEffect(() => {
		if (fetched.has(key)) return;
		let showing = true;
		void fetchFile({ repositoryId, path, commit }).then((done) => {
			if (showing) setFile({ key, fetched: done });
		});
		return () => {
			showing = false;
		};
	}, [key, repositoryId, path, commit]);

	if (known !== undefined) return known;
	if (file?.key === key) return file.fetched;
	return null;
}
