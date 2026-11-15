import { useSyncExternalStore } from "react";

/**
 * What an overlay of the window is once open: a dialog or the spotlight (Base UI's dialogs), a
 * popover (a dialog too to Base UI), a menu. Each is mounted only while open.
 */
const OPEN_OVERLAY = '[role="dialog"], [role="alertdialog"], [role="menu"]';

/**
 * Whether an overlay is open anywhere in the window. The browser is drawn by the system above
 * the whole window's page, so it would cover an overlay opened over the Browser screen (the
 * spotlight, ⌘K): it hides while one is open. Watches the document for overlays coming and going.
 */
export function useOverlayOpen(): boolean {
	return useSyncExternalStore(watchOverlays, isOverlayOpen);
}

/** Whether an overlay is in the document now. */
function isOverlayOpen(): boolean {
	return document.querySelector(OPEN_OVERLAY) !== null;
}

/** Calls `onChange` as anything is added to the document or taken out of it; answers the stop. */
function watchOverlays(onChange: () => void): () => void {
	const observer = new MutationObserver(onChange);
	observer.observe(document.body, { childList: true, subtree: true });
	return () => observer.disconnect();
}
