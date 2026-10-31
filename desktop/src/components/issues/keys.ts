import { useLatest } from "@xsocial/ui";
import { useEffect } from "react";

// Work's keys, Linear's, pressed anywhere on the screen but in a field being typed in, a menu or
// a dialog, and never with a modifier, nor once something handled the key already (its own Esc
// closed a box: the box was gone, so no longer read as typed in, and Esc went back too): C makes a
// new issue (⌘C copies); Esc goes back from an issue's page to the list it was opened from.
//
//   useKey("c", () => newIssue(null));
//   useKey("Escape", onBack);
export function useKey(key: string, action: () => void) {
	const latest = useLatest(action);
	useEffect(() => {
		function onKey(event: KeyboardEvent) {
			if (event.key !== key || event.metaKey || event.ctrlKey || event.altKey) return;
			if (event.defaultPrevented || typing(event.target)) return;
			event.preventDefault();
			latest.current();
		}
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [key, latest]);
}

// Whether a key pressed on `target` is typing or a choice: a field, an editor, or anything inside
// a menu or dialog (whose own Esc closes it).
function typing(target: EventTarget | null): boolean {
	if (!(target instanceof HTMLElement)) return false;
	if (target.isContentEditable) return true;
	if (target.closest("input, textarea, select, [role=dialog], [role=listbox], [role=menu]")) {
		return true;
	}
	return false;
}
