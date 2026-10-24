import { listen } from "@tauri-apps/api/event";
import { type CursorPage, type Pages, usePages as usePaged } from "@xsocial/ui";

import { CHANGED, type Loaded } from "@/hooks/command";
import { toast } from "@/toasts";

export type { Pages };

// A list of the window paged by cursor (@xsocial/ui's `usePages`): loaded again whenever the
// native side says something changed, its failures raised as toasts. `key` names the list's
// inputs: a new key loads afresh from its first page.
//
//   const [writing, more] = usePages((from) => loadWriting(from), "writing", byId);
export function usePages<T>(
	load: (from: string | null) => Promise<CursorPage<T>>,
	key: string,
	id: (item: T) => string,
): [Loaded<Pages<T>>, (from: string) => void] {
	const [pages, more] = usePaged({ load, key, id, onChange: onChanged, report: toast });
	return [pages, more];
}

// Calls `changed` each time the native side says something changed, until the returned function
// stops it.
export function onChanged(changed: () => void): () => void {
	const unlisten = listen(CHANGED, () => changed());
	return () => {
		unlisten.then((stop) => stop());
	};
}
