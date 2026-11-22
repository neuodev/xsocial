import { safe, sleep } from "@xsocial/common";

import { connect, type Desktop } from "@/desktop";
import { log } from "@/log";
import { openForXsocial } from "@/opening";

/**
 * Opens the LinkedIn pages the app's window and agent open (docs/visits.md, §2), so they count
 * as Xsocial's visits.
 *
 * The app can only answer the extension, so the service worker keeps one request waiting,
 * `wait_for_page_to_open`, which the app answers as soon as it has a page to open, or with none
 * after 25 seconds; then it asks again at once. The open connection to the app also keeps the
 * service worker awake. While the app can't be reached, it tries again after [`RETRY_AFTER_MS`],
 * then twice as long each time, up to [`LONGEST_RETRY_MS`].
 */

/** How long to wait before reaching the app again after it couldn't be reached. */
const RETRY_AFTER_MS = 5_000;

/** The longest wait between two tries to reach the app: 1 minute. */
const LONGEST_RETRY_MS = 60_000;

/**
 * Keeps a request for pages to open waiting on the app for as long as the service worker runs,
 * and opens each page in a new tab, marked as Xsocial's. Called once, as the service worker
 * starts.
 */
export async function listenForPagesToOpen(): Promise<void> {
	let retryAfterMs = RETRY_AFTER_MS;
	for (;;) {
		const app = connect();
		const listenedFrom = Date.now();
		const listened = await safe(openPagesUntilClosed(app));
		app.close();
		// A connection that worked for a while starts the waits from the shortest again.
		if (Date.now() - listenedFrom > LONGEST_RETRY_MS) retryAfterMs = RETRY_AFTER_MS;
		// It only ever ends with the connection lost, or the app not working with this version.
		log("warn", "handover-stopped", {
			message: listened.errored() ? listened.error().message : "app version mismatch",
			retryAfterMs,
		});
		await sleep(retryAfterMs);
		retryAfterMs = Math.min(retryAfterMs * 2, LONGEST_RETRY_MS);
	}
}

/**
 * Asks `app` for pages to open, one request after another, and opens each it answers with,
 * until the connection fails. Returns at once, asking nothing, of an app that doesn't work with
 * this extension's version.
 */
async function openPagesUntilClosed(app: Desktop): Promise<void> {
	const versions = await app.checkVersion();
	if (!versions.current) return;
	for (;;) {
		const pageToOpen = await app.waitForPageToOpen();
		if (pageToOpen === null) continue;
		const opened = await safe(
			openForXsocial({ url: pageToOpen.url, origin: pageToOpen.origin, placement: "new" }),
		);
		if (opened.errored()) {
			log("error", "page-open-failed", { url: pageToOpen.url, message: opened.error().message });
		}
	}
}
