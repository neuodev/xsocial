import { listen } from "@tauri-apps/api/event";
import { safe } from "@xsocial/common";
import { useEffect, useState } from "react";

import { api, type BrowserNavigation, BrowserNavigationSchema, type PanelArea } from "@/api";
import { useOverlayOver } from "@/components/browser/overlay";

/** The event the browser tells what its bar shows on, as each page loads (browser/handle.rs). */
const BROWSER_CHANGED = "browser-changed";

/**
 * Where the browser stands on the Browser screen: opening (until its first answer), open with
 * what its bar shows, or failed to open, with why.
 */
export type BrowserState =
	| { state: "opening" }
	| { state: "open"; navigation: BrowserNavigation }
	| { state: "failed"; error: string };

/**
 * Lays the browser (src-tauri/src/browser/) over `panel`, the Browser screen's panel, while it
 * shows: at the panel's place each time it resizes (the window resized, the sidebar collapsed, the
 * agent's panel docked beside it), hidden while an overlay covers it (overlay.ts) and as the page
 * leaves. Answers where the browser stands, told as each page loads.
 */
export function useBrowserOver(panel: HTMLElement | null): BrowserState {
	const [browser, setBrowser] = useState<BrowserState>({ state: "opening" });
	const overlayOver = useOverlayOver(panel);

	/** What the toolbar shows, as each page loads; what isn't one (a newer app's) is left out. */
	useEffect(() => {
		const stop = listen<unknown>(BROWSER_CHANGED, (event) => {
			const told = BrowserNavigationSchema.safeParse(event.payload);
			if (told.success) setBrowser({ state: "open", navigation: told.data });
		});
		return () => {
			void stop.then((unlisten) => unlisten());
		};
	}, []);

	/**
	 * Shown over the panel each time it resizes (the first time as it is watched), and hidden as
	 * the panel goes or an overlay opens over it. A show answered after that hides it again, as the hide
	 * may have reached the app before it.
	 */
	useEffect(() => {
		if (panel === null || overlayOver) return;
		const watchedPanel = panel;
		let showing = true;
		async function showOverPanel() {
			const shown = await safe(api.showBrowser(areaOf(watchedPanel)));
			if (!showing) {
				void safe(api.hideBrowser());
				return;
			}
			if (shown.succeeded()) setBrowser({ state: "open", navigation: shown.unwrap() });
			else setBrowser({ state: "failed", error: errorOf(shown.error()) });
		}
		const resizes = new ResizeObserver(() => void showOverPanel());
		resizes.observe(watchedPanel);
		return () => {
			showing = false;
			resizes.disconnect();
			void safe(api.hideBrowser());
		};
	}, [panel, overlayOver]);

	return browser;
}

/**
 * The panel's place on the window, in CSS pixels from its top left corner: the browser's.
 *
 *   a panel 240px from the left, 98px down, 900 × 640 → { x: 240, y: 98, width: 900, height: 640 }
 */
function areaOf(panel: HTMLElement): PanelArea {
	const box = panel.getBoundingClientRect();
	return { x: box.x, y: box.y, width: box.width, height: box.height };
}

/** Why the browser didn't open, as the app said it. */
function errorOf(error: Error | undefined): string {
	if (error === undefined) return "The browser didn't open.";
	return error.message;
}
