import { type ProposalCard, safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useState } from "react";

import { onEngaged } from "@/messages";
import { type Blocked, blocked, desktop } from "@/panel/connection";

// The proposals waiting for the user, as the panel holds them:
//
// | state      | meaning                                      | panel shows             |
// | ---------- | -------------------------------------------- | ----------------------- |
// | `loading`  | asking the app, the first time               | skeletons of the cards  |
// | `ready`    | the proposals in review, oldest first        | one card each           |
// | `failed`   | the app could not be reached, or it refused  | the reason, "Try again" |
// | `outdated` | this extension is not the app's version      | how to update it        |
export type Loaded = { state: "loading" } | { state: "ready"; cards: ProposalCard[] } | Blocked;

// How often the list is read again while it is open: the app writes proposals after each run
// (8am and 1pm), and the user may act from the desktop window or Claude, none of which the
// panel hears of.
export const REFRESH_EVERY = 30 * 1000;

// The proposals in review, once the app has confirmed it works with this extension's version.
async function load(): Promise<Loaded> {
	const stop = await blocked();
	if (stop) return stop;
	const answer = await safeAsync(() => desktop().listProposals("proposed"));
	if (answer.errored()) return { state: "failed", error: answer.error().message };
	return { state: "ready", cards: answer.unwrap() };
}

// Loads the proposals on mount, then every REFRESH_EVERY, after each change, and as soon as the
// service worker records something the user made by hand (record.ts), without the
// skeleton in between, so the list does not flash; `retry` starts over from the skeleton.
// `decline` turns one down and resolves with why it could not, or null once it did.
export function useProposals() {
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

	const decline = useCallback(
		async (id: string): Promise<string | null> => {
			const answer = await safeAsync(() => desktop().declineProposal(id));
			await refresh();
			if (answer.errored()) return answer.error().message;
			return null;
		},
		[refresh],
	);

	return { loaded, retry, decline };
}
