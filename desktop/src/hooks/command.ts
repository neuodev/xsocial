import { listen } from "@tauri-apps/api/event";
import { safeAsync } from "@xsocial/common";
import { coalesced, onRetry, useLatest } from "@xsocial/ui";
import { useContext, useEffect, useMemo, useState } from "react";

import { skipped, type Topic, UnshownContext } from "@/changes";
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
// something itself). `reload` settles once a load started after it is done, so an optimistic
// action (AGENTS.md, React) awaits it to hold its change on screen until the truth replaces it. Never twice at once: what is said while it loads brings one load more after
// it, not one each (`coalesced`). The app can say "changed" every second or two, and a load for
// each piled up to 130 requests at once, every one of them, the account's included, waiting 20
// seconds and more.
//
// `key` names the command's inputs: `useCommand(() => api.scrapes(runId), runId)`. A new key
// loads afresh and shows loading meanwhile, rather than the previous key's answer, so switching
// the feed's filter never flashes the old filter's activities.
//
// A change only about topics it doesn't show leaves it alone (changes.ts, `skipped`): `unshown`,
// for a loader outside any screen (the status, in app.tsx), else its screen's (`UnshownContext`).
// The Ideas screen doesn't reload as the agent writes in a chat, nor as the extension records a
// lead's activity.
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
	{ quiet = false, unshown }: { quiet?: boolean; unshown?: readonly Topic[] } = {},
): [Loaded<T>, () => Promise<void>] {
	const [answer, setAnswer] = useState<{ key: string; loaded: Loaded<T> } | null>(null);

	// The latest `load`, so `reload` can stay the same function across renders; and the topics to
	// leave alone, read when a change comes, so a new screen's list needs no listener anew.
	const latest = useLatest(load);
	const screen = useContext(UnshownContext);
	const ignored = useLatest(unshown ?? screen);
	// The key shown now, for a load to know whether its key still is once it answers.
	const shown = useLatest(key);

	// A failure is raised as a toast, where its message can be read in full; the screen itself only
	// shows that its content is missing.
	//
	// A load answering once its key was left (a PR's page read GitHub for 3 s under "pull" while
	// its diff loaded under its id in 10 ms) is dropped: kept, it took the new key's place, and the
	// screen showed loading until some change loaded it again, minutes later.
	const reload = useMemo(
		() =>
			coalesced(async () => {
				const result = await safeAsync(() => latest.current());
				if (shown.current !== key) return;
				const error = result.error();
				if (error && quiet) return setAnswer((before) => kept(before, key, error.message));
				if (error) {
					toast(error.message);
					return setAnswer({ key, loaded: { state: "failed", error: error.message } });
				}
				setAnswer({ key, loaded: { state: "ready", data: result.unwrap() } });
			}),
		[key, latest, shown, quiet],
	);

	// Whether the answer shown is a failure, for trying again: read as the press comes.
	const failed = useLatest(answer?.key === key && answer.loaded.state === "failed");

	// Loaded at once and again on each change; and when the user asks to try again (a failure
	// line's "Try again", @xsocial/ui's retry.ts), once it failed: as loading meanwhile, so the
	// press shows it was heard.
	useEffect(() => {
		reload();
		const unlisten = listen(CHANGED, (event) => {
			if (!skipped(event.payload, ignored.current)) reload();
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
	}, [reload, ignored, failed]);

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
