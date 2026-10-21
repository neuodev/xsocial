import { listen } from "@tauri-apps/api/event";
import { safeAsync } from "@xsocial/common";
import { useLatest } from "@xsocial/ui";
import { useCallback, useEffect, useRef, useState } from "react";

import { CHANGED, type Loaded } from "@/hooks/command";
import { toast } from "@/toasts";

// A page of a list paged by cursor, as the native side answers it: its items, where the next page
// starts (the id of its first item, to pass back), null after the last, and how many the list
// holds in all, for a list that counts them (the leads); null for one that does not.
export type CursorPage<T> = { items: T[]; next: string | null; total: number | null };

// The pages of a list loaded so far, in order, and where the next one starts.
type Walked<T> = { pages: CursorPage<T>[]; next: string | null };

// A list as shown: the items of every page loaded, each once, where the next page starts, null
// once every page is loaded, and how many it holds in all, as its first page last said.
export type Pages<T> = { items: T[]; next: string | null; total: number | null };

// Every list of the window that can grow long is paged by cursor, never by offset: the native side
// answers a page from a given item on, so pages stay put while items are added or leave
// (src-tauri/src/models/proposals/read.rs, `page`). The list loads its first page, then the next
// each time the user nears its end: `more(next)`, called by a Sentinel with the cursor it was shown
// for, so a page already loaded is not asked for again.
//
// When the native side says something changed, the list loads again as many pages as were loaded,
// following the cursors afresh from the top: an item that left is gone, one that came in is in its
// place, nothing between two pages is skipped, and the user stays where they were. Loads run one
// after another, never two at once. A failure is raised as a toast, and the list as it was stays.
//
// `key` names the list's inputs, as for useCommand: a new key loads afresh from its first page.
//
//   const [writing, more] = usePages((from) => api.proposals("writing", from), "writing", byId);
export function usePages<T>(
	load: (from: string | null) => Promise<CursorPage<T>>,
	key: string,
	id: (item: T) => string,
): [Loaded<Pages<T>>, (from: string) => void] {
	const [answer, setAnswer] = useState<{ key: string; loaded: Loaded<Walked<T>> } | null>(null);
	// The same answer, read by the loads queued, which run after the render that queued them.
	const current = useRef(answer);
	const queue = useRef(Promise.resolve());
	// The latest `load`, so the loads queued stay the same functions across renders.
	const latest = useLatest(load);

	const settle = useCallback((next: { key: string; loaded: Loaded<Walked<T>> }) => {
		current.current = next;
		setAnswer(next);
	}, []);

	// Runs `task` once every load queued before it is done.
	const enqueue = useCallback((task: () => Promise<void>) => {
		queue.current = queue.current.then(task);
	}, []);

	const reload = useCallback(() => {
		enqueue(async () => {
			const result = await safeAsync(() => walk(latest.current, loadedCount(current.current, key)));
			const error = result.error();
			if (error) {
				toast(error.message);
				return settle(keepOrFail(current.current, key, error.message));
			}
			settle({ key, loaded: { state: "ready", data: result.unwrap() } });
		});
	}, [key, latest, enqueue, settle]);

	useEffect(() => {
		reload();
		const unlisten = listen(CHANGED, () => reload());
		return () => {
			unlisten.then((stop) => stop());
		};
	}, [reload]);

	const more = useCallback(
		(from: string) => {
			enqueue(async () => {
				const now = current.current;
				if (now === null || now.key !== key || now.loaded.state !== "ready") return;
				if (now.loaded.data.next !== from) return;
				const result = await safeAsync(() => latest.current(from));
				const error = result.error();
				if (error) return toast(error.message);
				settle({
					key,
					loaded: { state: "ready", data: appended(now.loaded.data, result.unwrap()) },
				});
			});
		},
		[key, latest, enqueue, settle],
	);

	if (answer === null || answer.key !== key) return [{ state: "loading" }, more];
	if (answer.loaded.state !== "ready") return [answer.loaded, more];
	return [{ state: "ready", data: shown(answer.loaded.data, id) }, more];
}

// How many pages to load again: as many as are loaded for `key`, or the first alone.
function loadedCount<T>(now: { key: string; loaded: Loaded<Walked<T>> } | null, key: string) {
	if (now === null || now.key !== key || now.loaded.state !== "ready") return 1;
	return now.loaded.data.pages.length;
}

// The first `count` pages, following each page's cursor to the next; fewer once the last is in.
async function walk<T>(
	load: (from: string | null) => Promise<CursorPage<T>>,
	count: number,
): Promise<Walked<T>> {
	const pages: CursorPage<T>[] = [];
	let from: string | null = null;
	do {
		const page: CursorPage<T> = await load(from);
		pages.push(page);
		from = page.next;
	} while (from !== null && pages.length < count);
	return { pages, next: from };
}

// The pages with one more after them, whose cursor says where the one after starts.
function appended<T>(walked: Walked<T>, page: CursorPage<T>): Walked<T> {
	return { pages: [...walked.pages, page], next: page.next };
}

// A failed load keeps the list as it was, if it had one for `key`; otherwise the list failed.
function keepOrFail<T>(
	now: { key: string; loaded: Loaded<Walked<T>> } | null,
	key: string,
	error: string,
): { key: string; loaded: Loaded<Walked<T>> } {
	if (now !== null && now.key === key && now.loaded.state === "ready") return now;
	return { key, loaded: { state: "failed", error } };
}

// The items of the pages loaded, in order, each once: where it first appears, as an item can be
// on two pages loaded at different times; and the total the first page gives, reloaded with it.
//
//   pages [a b c] of 9, [c d], next e → items [a b c d], next e, total 9
export function shown<T>(walked: Walked<T>, id: (item: T) => string): Pages<T> {
	const seen = new Set<string>();
	const items = walked.pages
		.flatMap((page) => page.items)
		.filter((item) => {
			const key = id(item);
			if (seen.has(key)) return false;
			seen.add(key);
			return true;
		});
	return { items, next: walked.next, total: totalOf(walked.pages.at(0)) };
}

// How many the list holds as `first` says; null with no page, which a walk never gives.
function totalOf<T>(first: CursorPage<T> | undefined): number | null {
	if (first === undefined) return null;
	return first.total;
}
