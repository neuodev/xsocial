import { listen } from "@tauri-apps/api/event";
import { type CursorPage, type Pages, usePages as usePaged } from "@xsocial/ui";

import { concerns, type Topic } from "@/changes";
import { CHANGED, type Loaded } from "@/hooks/command";
import { toast } from "@/toasts";

export type { Pages };

/** How a paged list tells its items apart, and what it shows (`usePages`' third argument). */
export type PagesOptions<T> = {
	/** An item's stable id, to keep it in place as pages load. */
	id: (item: T) => string;
	/** Every topic its items hold: it reloads on a change about one of them, or "everything". */
	topics: readonly Topic[];
};

/**
 * A list of the window paged by cursor (@xsocial/ui's `usePages`): loaded again whenever the
 * native side says something it shows changed (`topics`, changes.ts's `concerns`), its failures
 * raised as toasts. `key` names the list's inputs: a new key loads afresh from its first page.
 * `reload` loads it again and settles once it has, for an optimistic change to a row to hold
 * until then (hooks/optimistic/).
 *
 *   const [writing, more, reload] = usePages(loadWriting, "writing", {
 *     id: byId,
 *     topics: ["proposals", "activities", "leads"],
 *   });
 */
export function usePages<T>(
	load: (from: string | null) => Promise<CursorPage<T>>,
	key: string,
	{ id, topics }: PagesOptions<T>,
): [Loaded<Pages<T>>, (from: string) => void, () => Promise<void>] {
	return usePaged({
		load,
		key,
		id,
		onChange: (changed) => onChanged(changed, topics),
		report: toast,
	});
}

/**
 * Calls `changed` each time the native side says something about one of the `shown` topics (or
 * "everything") changed, until the returned function stops it.
 *
 *   shown ["chats"], a change about chats → called
 *   shown ["chats"], a change about leads → not called
 */
export function onChanged(changed: () => void, shown: readonly Topic[]): () => void {
	const unlisten = listen(CHANGED, (event) => {
		if (concerns(event.payload, shown)) changed();
	});

	/** Stops listening, once `listen` has started. */
	return () => {
		unlisten.then((stop) => stop());
	};
}
