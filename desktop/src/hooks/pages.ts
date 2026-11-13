import { listen } from "@tauri-apps/api/event";
import { type CursorPage, type Pages, usePages as usePaged } from "@xsocial/ui";
import { useContext } from "react";

import { skipped, type Topic, UnshownContext } from "@/changes";
import { CHANGED, type Loaded } from "@/hooks/command";
import { toast } from "@/toasts";

export type { Pages };

/**
 * A list of the window paged by cursor (@xsocial/ui's `usePages`): loaded again whenever the
 * native side says something changed, unless only about topics its screen doesn't show
 * (`UnshownContext`, changes.ts), its failures raised as toasts. `key` names the list's inputs: a
 * new key loads afresh from its first page. `reload` loads it again and settles once it has, for
 * an optimistic change to a row to hold until then (hooks/optimistic/).
 *
 *   const [writing, more, reload] = usePages((from) => loadWriting(from), "writing", byId);
 */
export function usePages<T>(
	load: (from: string | null) => Promise<CursorPage<T>>,
	key: string,
	id: (item: T) => string,
): [Loaded<Pages<T>>, (from: string) => void, () => Promise<void>] {
	const unshown = useContext(UnshownContext);
	return usePaged({
		load,
		key,
		id,
		onChange: (changed) => onChanged(changed, unshown),
		report: toast,
	});
}

/**
 * Calls `changed` each time the native side says something changed, but for a change only about
 * `unshown` topics (none by default: every change), until the returned function stops it.
 *
 *   unshown ["chats"], a change about chats only → not called
 *   unshown ["chats"], a change about leads      → called
 */
export function onChanged(changed: () => void, unshown: readonly Topic[] = []): () => void {
	const unlisten = listen(CHANGED, (event) => {
		if (!skipped(event.payload, unshown)) changed();
	});

	/** Stops listening, once `listen` has started. */
	return () => {
		unlisten.then((stop) => stop());
	};
}
