import { useSyncExternalStore } from "react";

/**
 * What an overlay of the window is once open: a dialog or the spotlight (Base UI's dialogs), a
 * popover or a picker's list (a dialog too to Base UI), a menu. Each is mounted only while open.
 */
const OPEN_OVERLAY = '[role="dialog"], [role="alertdialog"], [role="menu"]';

/**
 * Whether an open overlay covers `area`, the browser's place on the window. The browser is drawn
 * by the system above the whole window's page, so it would cover an overlay opened over it (the
 * spotlight, ⌘K, a menu reaching left out of the Xsocial panel): it hides while one does. An
 * overlay elsewhere (the panel's company picker, inside the panel) leaves it showing. Watches
 * the document for overlays coming, going and moving into place.
 */
export function useOverlayOver(area: HTMLElement | null): boolean {
	return useSyncExternalStore(watchOverlays, () => isOverlayOver(area));
}

/** Whether an overlay in the document now covers any of `area`; none before it is mounted. */
function isOverlayOver(area: HTMLElement | null): boolean {
	if (area === null) return false;
	const covered = area.getBoundingClientRect();
	const overlays = Array.from(document.querySelectorAll(OPEN_OVERLAY));
	return overlays.some((overlay) => overlaps(overlay.getBoundingClientRect(), covered));
}

/**
 * Whether two boxes share any of their surface; a box with no size (an overlay not laid out yet)
 * shares none.
 *
 *   the browser at x 240–1100, a picker at x 1120–1400 → false (it is in the panel)
 *   the browser at x 240–1100, a picker at x 1000–1300 → true  (it reaches over the browser)
 */
function overlaps(a: DOMRect, b: DOMRect): boolean {
	if (a.width === 0 || a.height === 0) return false;
	return a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
}

/**
 * Calls `onChange` as anything is added to the document or taken out of it, and as an element's
 * inline style changes (an overlay placed once mounted); answers the stop.
 */
function watchOverlays(onChange: () => void): () => void {
	const observer = new MutationObserver(onChange);
	observer.observe(document.body, {
		childList: true,
		subtree: true,
		attributes: true,
		attributeFilter: ["style"],
	});
	return () => observer.disconnect();
}
