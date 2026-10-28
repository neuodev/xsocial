import { safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { Loaded } from "@/agent/source";
import { coalesced } from "@/coalesce";
import { useLatest } from "@/latest";
import { onRetry } from "@/retry";

// A page of a list paged by cursor, as the app answers it: its items, where the next page starts
// (the id of its first item, to pass back), null after the last, and how many the list holds in
// all, for a list that counts them (the leads); null for one that does not.
export type CursorPage<T> = { items: T[]; next: string | null; total: number | null };

// The pages of a list loaded so far, in order, and where the next one starts.
type Walked<T> = { pages: CursorPage<T>[]; next: string | null };

// A list as shown: the items of every page loaded, each once, where the next page starts, null
// once every page is loaded, and how many it holds in all, as its first page last said.
export type Pages<T> = { items: T[]; next: string | null; total: number | null };

type Answer<T> = { key: string; loaded: Loaded<Walked<T>> };

// Every list that can grow long is paged by cursor, never by offset, in the desktop window and the
// extension's panel alike: the app answers a page from a given item on, so pages stay put while
// items are added or leave (src-tauri/src/models/proposals/read.rs, `page`). The list loads its
// first page, then the next each time the user nears its end: `more(next)`, called by `More` with
// the cursor it was shown for, so a page already loaded is not asked for again.
//
// Whenever `onChange` says something changed, or `reload` is called (after the screen changed
// something itself), the list loads again as many pages as were loaded, following the cursors
// afresh from the top: an item that left is gone, one that came in is in its place, nothing
// between two pages is skipped, and the user stays where they were. Loads run one after another,
// never two at once, and the changes said while the list loads again bring one more load after
// it, not one each (coalesce.ts). A failure goes to `report` (a toast), and the list as it was
// stays; the first page failing leaves the list failed, with why.
//
// `key` names the list's inputs: a new key loads afresh from its first page.
//
//   const [cards, more, reload] = usePages({
//     load: (from) => source.review(importance, from),
//     key: importance,
//     id: (card) => card.activity.id,
//     onChange: (changed) => every(30_000, changed),
//     report: toast,
//   });
export function usePages<T>({
	load,
	key,
	id,
	onChange,
	report,
}: {
	load: (from: string | null) => Promise<CursorPage<T>>;
	key: string;
	id: (item: T) => string;
	onChange: (changed: () => void) => () => void;
	report: (message: string) => void;
}): [Loaded<Pages<T>>, (from: string) => void, () => Promise<void>] {
	const [answer, setAnswer] = useState<Answer<T> | null>(null);
	// The same answer, read by the loads queued, which run after the render that queued them.
	const current = useRef(answer);
	const queue = useRef(Promise.resolve());
	// The latest of what the caller passes, so the loads queued stay the same functions.
	const latest = useLatest({ load, onChange, report });

	const settle = useCallback((next: Answer<T> | null) => {
		current.current = next;
		setAnswer(next);
	}, []);

	// Runs `task` once every load queued before it is done; settles once it is.
	const enqueue = useCallback((task: () => Promise<void>) => {
		queue.current = queue.current.then(task);
		return queue.current;
	}, []);

	// Settles once the list is loaded again (or kept as it was, its failure reported), so a
	// screen can wait for the list to agree with what it did. A burst of changes while it loads
	// queues one load more, not one each.
	const reload = useMemo(
		() =>
			coalesced(() =>
				enqueue(async () => {
					const count = loadedCount(current.current, key);
					const result = await safeAsync(() => walk(latest.current.load, count));
					const error = result.error();
					if (error) {
						latest.current.report(error.message);
						return settle(keepOrFail(current.current, key, error.message));
					}
					settle({ key, loaded: { state: "ready", data: result.unwrap() } });
				}),
			),
		[key, latest, enqueue, settle],
	);

	// Loaded at once and again on each change; and when the user asks to try again (retry.ts),
	// once its first page failed: as loading meanwhile, so the press shows it was heard.
	useEffect(() => {
		reload();
		const stopChanges = latest.current.onChange(reload);
		const stopRetry = onRetry(() => {
			if (!failedFor(current.current, key)) return;
			settle(null);
			reload();
		});
		return () => {
			stopChanges();
			stopRetry();
		};
	}, [reload, latest, key, settle]);

	const more = useCallback(
		(from: string) => {
			enqueue(async () => {
				const now = current.current;
				if (now === null || now.key !== key || now.loaded.state !== "ready") return;
				if (now.loaded.data.next !== from) return;
				const result = await safeAsync(() => latest.current.load(from));
				const error = result.error();
				if (error) return latest.current.report(error.message);
				const walked = appended(now.loaded.data, result.unwrap());
				settle({ key, loaded: { state: "ready", data: walked } });
			});
		},
		[key, latest, enqueue, settle],
	);

	if (answer === null || answer.key !== key) return [{ state: "loading" }, more, reload];
	if (answer.loaded.state !== "ready") return [answer.loaded, more, reload];
	return [{ state: "ready", data: shown(answer.loaded.data, id) }, more, reload];
}

// How many pages to load again: as many as are loaded for `key`, or the first alone.
function loadedCount<T>(now: Answer<T> | null, key: string): number {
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

// Whether the list for `key` failed (its first page did), so trying again reloads it.
function failedFor<T>(now: Answer<T> | null, key: string): boolean {
	return now !== null && now.key === key && now.loaded.state === "failed";
}

// A failed load keeps the list as it was, if it had one for `key`; otherwise the list failed.
function keepOrFail<T>(now: Answer<T> | null, key: string, error: string): Answer<T> {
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
