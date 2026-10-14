import { listen } from "@tauri-apps/api/event";
import { safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useRef, useState } from "react";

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
export function useCommand<T>(load: () => Promise<T>, key = ""): [Loaded<T>, () => void] {
	const [answer, setAnswer] = useState<{ key: string; loaded: Loaded<T> } | null>(null);

	// The latest `load`, so `reload` can stay the same function across renders.
	const latest = useRef(load);
	useEffect(() => {
		latest.current = load;
	});

	// A failure is raised as a toast, where its message can be read in full; the screen itself only
	// shows that its content is missing.
	const reload = useCallback(async () => {
		const result = await safeAsync(() => latest.current());
		const error = result.error();
		if (error) {
			toast(error.message);
			return setAnswer({ key, loaded: { state: "failed", error: error.message } });
		}
		setAnswer({ key, loaded: { state: "ready", data: result.unwrap() } });
	}, [key]);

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
