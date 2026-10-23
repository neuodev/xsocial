import { listen } from "@tauri-apps/api/event";
import { safeAsync } from "@xsocial/common";
import { useLatest } from "@xsocial/ui";
import { useCallback, useEffect, useState } from "react";

import { toast } from "@/toasts";

// What the native side emits whenever a lead, a run or the feed changes (src-tauri/src/lib.rs).
export const CHANGED = "monitor-changed";

export type Loaded<T> =
	| { state: "loading" }
	| { state: "failed"; error: string }
	| { state: "ready"; data: T };

const LOADING = { state: "loading" } as const;

// Loads a command's answer, and loads it again whenever the native side says something changed
// (a run started, or finished a scrape) or `reload` is called (after the window changed
// something itself).
//
// `key` names the command's inputs: `useCommand(() => api.scrapes(runId), runId)`. A new key
// loads afresh and shows loading meanwhile, rather than the previous key's answer, so switching
// the feed's filter never flashes the old filter's activities.
//
// `quiet` is for an answer from Xsocial's server (the account), which reloads with every change
// and may be out of reach for a while: a failure then raises no toast, and keeps what was loaded
// before, if anything was, rather than showing it missing.
//
// | quiet | before    | reload fails with "offline" | shows                         |
// | ----- | --------- | --------------------------- | ----------------------------- |
// | no    | anything  | toast "offline"             | failed                        |
// | yes   | loading   | no toast                    | failed                        |
// | yes   | ready (A) | no toast                    | ready (A)                     |
export function useCommand<T>(
	load: () => Promise<T>,
	key = "",
	{ quiet = false }: { quiet?: boolean } = {},
): [Loaded<T>, () => void] {
	const [answer, setAnswer] = useState<{ key: string; loaded: Loaded<T> } | null>(null);

	// The latest `load`, so `reload` can stay the same function across renders.
	const latest = useLatest(load);

	// A failure is raised as a toast, where its message can be read in full; the screen itself only
	// shows that its content is missing.
	const reload = useCallback(async () => {
		const result = await safeAsync(() => latest.current());
		const error = result.error();
		if (error && quiet) return setAnswer((before) => kept(before, key, error.message));
		if (error) {
			toast(error.message);
			return setAnswer({ key, loaded: { state: "failed", error: error.message } });
		}
		setAnswer({ key, loaded: { state: "ready", data: result.unwrap() } });
	}, [key, latest, quiet]);

	useEffect(() => {
		reload();
		const unlisten = listen(CHANGED, () => reload());
		return () => {
			unlisten.then((stop) => stop());
		};
	}, [reload]);

	if (answer === null || answer.key !== key) return [LOADING, reload];
	return [answer.loaded, reload];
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
