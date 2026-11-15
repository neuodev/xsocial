import { Notice, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { type BrowserNavigation, toastFailure } from "@/api";
import { BrowserBar } from "@/components/browser/bar";
import { BrowserPanel, usePanelOpen } from "@/components/browser/panel";
import { type BrowserState, useBrowserOver } from "@/components/browser/view";
import { useHeld } from "@/hooks/optimistic/held";

/**
 * The Browser screen: the web (LinkedIn first), browsed in the app, by hand. Its controls sit in
 * the panel's top bar (bar.tsx); under it, the browser itself (a system webview the app lays over
 * its place, src-tauri/src/browser/) while the screen shows, and at its right the Xsocial panel,
 * the extension's side panel's views (panel.tsx). It opens on the last page open, LinkedIn's feed
 * the first time.
 *
 *   Browser          [ www.linkedin.com/feed/        ◌ ]          (←) (→) (↻)  (↗)
 *   ┌──────────────────────────────────────────────┬────────────────────────┐
 *   │ the site                                     │ [This page] To review  │
 *   └──────────────────────────────────────────────┴────────────────────────┘
 *
 * What shows under the browser is seen only before it opens (a skeleton) or when it couldn't
 * (why). A navigation shows as a load at once, held until the page's own load is told (`useHeld`);
 * a refused one toasts and shows the page as it was.
 */
export function BrowserPage() {
	const [panel, setPanel] = useState<HTMLElement | null>(null);
	const browser = useBrowserOver(panel);
	const [navigation, holdNavigation, dropNavigation] = useHeld(navigationOf(browser));
	const [panelOpen, togglePanel] = usePanelOpen();

	async function navigate(command: Promise<unknown>) {
		if (navigation !== null) holdNavigation({ ...navigation, loading: true });
		const navigated = await toastFailure(command);
		if (!navigated) dropNavigation();
	}

	return (
		<div className="flex h-full">
			<div ref={setPanel} className="min-w-0 flex-1">
				<BrowserBar
					navigation={navigation}
					onNavigate={(command) => void navigate(command)}
					panel={{ open: panelOpen, toggle: togglePanel }}
				/>
				<UnderBrowser browser={browser} />
			</div>
			<BrowserPanel open={panelOpen} navigation={navigation} />
		</div>
	);
}

/** What the bar shows: the open browser's navigation; none before it opened, or if it couldn't. */
function navigationOf(browser: BrowserState): BrowserNavigation | null {
	if (browser.state !== "open") return null;
	return browser.navigation;
}

/**
 * What the panel shows under the browser: a skeleton while it opens, why it couldn't open, and
 * nothing once it has (the browser covers the panel).
 */
function UnderBrowser({ browser }: { browser: BrowserState }) {
	if (browser.state === "opening") {
		return <Skeleton className="h-full w-full rounded-none" label="Opening the browser" />;
	}
	if (browser.state === "failed") {
		return (
			<div className="p-6">
				<Notice tone="warning" title="The browser couldn't open">
					{browser.error}
				</Notice>
			</div>
		);
	}
	return null;
}
