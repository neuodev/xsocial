import { type ActivityCard, safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useState } from "react";

import { onEngaged } from "@/messages";
import { type Blocked, blocked, desktop } from "@/panel/connection";

// The activities waiting for the user's review, as the panel holds them:
//
// | state      | meaning                                      | panel shows             |
// | ---------- | -------------------------------------------- | ----------------------- |
// | `loading`  | asking the app, the first time               | skeletons of the cards  |
// | `ready`    | the activities to review, most important     | one card each           |
// |            | first, then newest                           |                         |
// | `failed`   | the app could not be reached, or it refused  | the reason, "Try again" |
// | `outdated` | this extension is not the app's version      | how to update it        |
export type Loaded = { state: "loading" } | { state: "ready"; cards: ActivityCard[] } | Blocked;

// How often the list is read again while it is open: the app writes proposals after each run
// (8am and 1pm), and the user may act from the desktop window or Claude, none of which the
// panel hears of.
export const REFRESH_EVERY = 30 * 1000;

// The activities to review, once the app has confirmed it works with this extension's version.
async function load(): Promise<Loaded> {
	const stop = await blocked();
	if (stop) return stop;
	const answer = await safeAsync(() => desktop().review());
	if (answer.errored()) return { state: "failed", error: answer.error().message };
	return { state: "ready", cards: answer.unwrap() };
}

// Loads the activities on mount, then every REFRESH_EVERY, after each change, and as soon as
// the service worker records something the user made by hand (record.ts), without the skeleton
// in between, so the list does not flash; `retry` starts over from the skeleton. `settle`
// settles one, taking it off the list, and resolves with why it could not, or null once it did.
export function useReview() {
	const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });

	const refresh = useCallback(async () => setLoaded(await load()), []);

	const retry = useCallback(async () => {
		setLoaded({ state: "loading" });
		await refresh();
	}, [refresh]);

	useEffect(() => {
		let current = true;
		const reload = () => {
			void load().then((next) => {
				if (current) setLoaded(next);
			});
		};
		reload();
		const timer = setInterval(reload, REFRESH_EVERY);
		const stop = onEngaged(reload);
		return () => {
			current = false;
			clearInterval(timer);
			stop();
		};
	}, []);

	const settle = useCallback(
		async (activityId: string): Promise<string | null> => {
			const answer = await safeAsync(() => desktop().settleActivity(activityId));
			await refresh();
			if (answer.errored()) return answer.error().message;
			return null;
		},
		[refresh],
	);

	return { loaded, retry, settle };
}
