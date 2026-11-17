import { listen } from "@tauri-apps/api/event";
import { safe } from "@xsocial/common";
import { coalesced, onRetry, useLatest } from "@xsocial/ui";
import { useEffect, useMemo, useState } from "react";

import { concerns, type Topic } from "@/changes";
import { toast } from "@/toasts";

// What the native side emits whenever a lead, a run or the feed changes (src-tauri/src/lib.rs).
export const CHANGED = "monitor-changed";

export type Loaded<T> =
	| { state: "loading" }
	| { state: "failed"; error: string }
	| { state: "ready"; data: T };

const LOADING = { state: "loading" } as const;

/**
 * Loads a command's answer, and loads it again whenever the native side says something it shows
 * changed, or `reload` is called (after the window changed something itself). `reload` settles
 * once a load started after it is done, so an optimistic action (AGENTS.md, React) awaits it to
 * hold its change on screen until the truth replaces it. Never twice at once: what is said while
 * it loads brings one load more after it, not one each (`coalesced`).
 *
 * `key` names the command's inputs: `useCommand(() => api.scrapes(runId), runId, …)`, "" for
 * none. A new key loads afresh and shows loading meanwhile, rather than the previous key's
 * answer, so switching the feed's filter never flashes the old filter's activities.
 *
 * It reloads only for a change about a topic it shows (`topics`, changes.ts's `concerns`), or
 * "everything": each loader names every topic its answer holds, so the Ideas page doesn't reload
 * as the agent tags leads, nor the account with each message of a chat. One missing leaves the
 * screen stale until a change it hears; one too many only costs a load.
 *
 *   useCommand(() => api.lead(id), id, { topics: ["leads", "tags", "companies"] });
 *
 * `quiet` is for an answer from Xsocial's server (the account), which may be out of reach for a
 * while: a failure then raises no toast, and keeps what was loaded before, if anything was,
 * rather than showing it missing.
 *
 * | quiet | before    | reload fails with "offline" | shows     |
 * | ----- | --------- | --------------------------- | --------- |
 * | no    | anything  | toast "offline"             | failed    |
 * | yes   | loading   | no toast                    | failed    |
 * | yes   | ready (A) | no toast                    | ready (A) |
 *
 * `cache` (one per kind of answer, `cacheOf`) keeps each key's last answer across visits: a
 * screen opened again shows it at once, ready, while it loads anew behind it, then the new one.
 * The third value says such a load is under way, for the screen to show a spinner in its bar
 * (AGENTS.md, React): a PR's page opened again shows its files at once, not a skeleton.
 *
 *   const [files, reload, refreshing] = useCommand(load, id, { topics: ["diffs"], cache: FILES });
 */
export function useCommand<T>(
	load: () => Promise<T>,
	key: string,
	{ topics, quiet = false, cache }: CommandOptions<T>,
): [Loaded<T>, () => Promise<void>, boolean] {
	const [answer, setAnswer] = useState<{ key: string; loaded: Loaded<T> } | null>(null);

	// The latest `load`, so `reload` can stay the same function across renders; and the topics it
	// shows, read when a change comes, so a new list of them needs no listener anew.
	const latest = useLatest(load);
	const shownTopics = useLatest(topics);
	// The key shown now, for a load to know whether its key still is once it answers.
	const shownKey = useLatest(key);

	// A failure is raised as a toast, where its message can be read in full; the screen itself only
	// shows that its content is missing.
	//
	// A load answering once its key was left (a PR's page read GitHub for 3 s under "pull" while
	// its diff loaded under its id in 10 ms) is dropped: kept, it took the new key's place, and the
	// screen showed loading until some change loaded it again, minutes later.
	const reload = useMemo(
		() =>
			coalesced(async () => {
				const result = await safe(() => latest.current());
				if (shownKey.current !== key) return;
				const error = result.error();
				if (error && quiet) return setAnswer((before) => kept(before, key, error.message));
				if (error) {
					toast(error.message);
					return setAnswer({ key, loaded: { state: "failed", error: error.message } });
				}
				const data = result.unwrap();
				cache?.set(key, data);
				setAnswer({ key, loaded: { state: "ready", data } });
			}),
		[key, latest, shownKey, quiet, cache],
	);

	// The key's answer from an earlier visit, as one ready to show: made once per answer kept, so
	// what a screen derives from it (a list's rows) isn't made again each render.
	const before = cache?.get(key);
	const cached = useMemo((): Loaded<T> | null => {
		if (before === undefined) return null;
		return { state: "ready", data: before };
	}, [before]);

	// Whether the answer shown is a failure, for trying again: read as the press comes.
	const failed = useLatest(answer?.key === key && answer.loaded.state === "failed");

	// Loaded at once and again on each change; and when the user asks to try again (a failure
	// line's "Try again", @xsocial/ui's retry.ts), once it failed: as loading meanwhile, so the
	// press shows it was heard.
	useEffect(() => {
		reload();
		const unlisten = listen(CHANGED, (event) => {
			if (concerns(event.payload, shownTopics.current)) reload();
		});
		const stopRetry = onRetry(() => {
			if (!failed.current) return;
			setAnswer(null);
			reload();
		});
		return () => {
			unlisten.then((stop) => stop());
			stopRetry();
		};
	}, [reload, shownTopics, failed]);

	// This visit's answer once loaded; until then, an earlier visit's while this one loads behind
	// it (refreshing), or loading.
	if (answer !== null && answer.key === key) return [answer.loaded, reload, false];
	if (cached !== null) return [cached, reload, true];
	return [LOADING, reload, false];
}

/** What a loader shows and how it loads (`useCommand`'s third argument). */
export type CommandOptions<T> = {
	/** Every topic its answer holds: it reloads on a change about one of them, or "everything". */
	topics: readonly Topic[];
	/**
	 * For an answer from Xsocial's server that may be out of reach for a while (the account): a
	 * failure then raises no toast, and keeps what was loaded before.
	 */
	quiet?: boolean;
	/** Keeps each key's last answer across visits, shown at once while it loads anew. */
	cache?: Cache<T>;
};

// The most answers a cache keeps, the oldest dropped past it: a few dozen pages, each a few
// hundred KB at most (a large PR's files), so a long session never grows without end.
const MAX_CACHED = 30;

// A kind of answer's last loads, by key, kept for the session (`useCommand`'s `cache`).
export type Cache<T> = {
	get: (key: string) => T | undefined;
	set: (key: string, data: T) => void;
};

// A cache of one kind of answer, made once beside the screen that loads it:
//
//   const FILES = cacheOf<Snapshot>();
//
// Past MAX_CACHED keys, the one set longest ago goes: 31 PRs opened → the first one's dropped.
export function cacheOf<T>(): Cache<T> {
	const kept = new Map<string, T>();
	return {
		get: (key) => kept.get(key),
		set: (key, data) => {
			kept.delete(key);
			kept.set(key, data);
			const oldest = kept.keys().next();
			if (kept.size > MAX_CACHED && !oldest.done) kept.delete(oldest.value);
		},
	};
}

// What a quiet load shows after failing: what it had loaded for the same key, else the failure.
function kept<T>(
	before: { key: string; loaded: Loaded<T> } | null,
	key: string,
	error: string,
): { key: string; loaded: Loaded<T> } {
	if (before?.key === key && before.loaded.state === "ready") return before;
	return { key, loaded: { state: "failed", error } };
}
