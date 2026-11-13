import { useLatest } from "@xsocial/ui";
import { useCallback, useEffect, useRef } from "react";
import { toastFailure } from "@/api";

// How long after the last keystroke what is written is saved.
const SAVE_MS = 600;

// Saves what is written in a free editor (an idea's text, a ref's note, a draft's text and
// channels) `SAVE_MS` after the last change, and at once when the editor goes (its peek closes,
// or opens another): the function to hand the editor's `onChange`. `save` writes it through the
// app, a failure a toast; `key` names what is written to (the idea's id), so a new one saves
// what was pending for the last first. Only the last value written is saved: "a", "ab", "abc"
// typed 100 ms apart save "abc" once, 600 ms after "abc".
//
//   const write = useAutosave((body: string) => api.updateIdea({ id, change: { body } }), id);
//   <MarkdownEditor value={idea.body} onChange={write} … />
export function useAutosave<T>(save: (value: T) => Promise<unknown>, key: string) {
	// What waits to be saved, boxed, so a value that is itself null or "" still counts as one.
	const pending = useRef<{ value: T } | null>(null);
	const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
	const latest = useLatest(save);

	// Saves what waits, if anything, now.
	// biome-ignore lint/correctness/useExhaustiveDependencies: `key` starts afresh, saving first.
	const flush = useCallback(() => {
		if (timer.current !== null) clearTimeout(timer.current);
		timer.current = null;
		const waiting = pending.current;
		pending.current = null;
		if (waiting === null) return;
		toastFailure(latest.current(waiting.value));
	}, [key, latest]);

	// What is still waiting is saved as the editor goes.
	useEffect(() => flush, [flush]);

	// Each change starts the wait afresh.
	return useCallback(
		(value: T) => {
			pending.current = { value };
			if (timer.current !== null) clearTimeout(timer.current);
			timer.current = setTimeout(flush, SAVE_MS);
		},
		[flush],
	);
}
