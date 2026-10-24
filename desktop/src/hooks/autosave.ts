import { useLatest } from "@xsocial/ui";
import { useCallback, useEffect, useRef } from "react";
import { attempt } from "@/api";

// How long after the last keystroke what is written is saved.
const SAVE_MS = 600;

// Saves what is written in a free editor (an idea's text, a ref's note) `SAVE_MS` after the last
// change, and at once when the editor goes (its peek closes, or opens another): the function to
// hand the editor's `onChange`. `save` writes it through the app, a failure a toast; `key` names
// what is written to (the idea's id), so a new one saves what was pending for the last first.
//
//   const write = useAutosave((body) => api.updateIdea({ id, change: { body } }), id);
//   <MarkdownEditor value={idea.body} onChange={write} … />
export function useAutosave(save: (text: string) => Promise<unknown>, key: string) {
	const pending = useRef<string | null>(null);
	const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
	const latest = useLatest(save);

	// biome-ignore lint/correctness/useExhaustiveDependencies: `key` starts afresh, saving first.
	const flush = useCallback(() => {
		if (timer.current !== null) clearTimeout(timer.current);
		timer.current = null;
		const text = pending.current;
		pending.current = null;
		if (text === null) return;
		attempt(() => latest.current(text));
	}, [key, latest]);

	// What is still waiting is saved as the editor goes.
	useEffect(() => flush, [flush]);

	return useCallback(
		(text: string) => {
			pending.current = text;
			if (timer.current !== null) clearTimeout(timer.current);
			timer.current = setTimeout(flush, SAVE_MS);
		},
		[flush],
	);
}
