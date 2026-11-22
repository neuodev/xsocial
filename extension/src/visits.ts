import { safe, VISIT_ORIGINS, VISIT_SOURCES, type VisitOrigin } from "@xsocial/common";
import { takeLast } from "remeda";
import { z } from "zod";

import { connect } from "@/desktop";
import { isLinkedIn } from "@/linkedin";
import { log } from "@/log";
import { takeMark } from "@/marks";

/**
 * Records each LinkedIn page the member's account views (docs/visits.md, §2): every page a
 * LinkedIn tab loads, as Xsocial's visit when the extension opened that tab for Xsocial
 * (marks.ts), and as the member's own otherwise. The app counts them against the limits of
 * their LinkedIn plan. A page the app's window opened in the browser is recorded here as the
 * member's own too: the app records it as Xsocial's, and the API keeps that one in its place.
 *
 * Visits wait in a queue in `chrome.storage.session`, so a service worker that sleeps loses
 * none, and go to the app in batches: as soon as [`BATCH_SIZE`] wait, or [`BATCH_EVERY_MS`]
 * after the first. While the app can't be reached, at most [`MAX_QUEUED`] wait, the oldest
 * dropped first.
 */

/** How long the same address loading again in the same tab is the same view, in milliseconds. */
export const RELOAD_MS = 30_000;

/**
 * How long after a page loads another address in the same tab is LinkedIn redirecting it, not
 * a new view, in milliseconds: a `/posts/…` link becomes `/feed/update/…` within a second.
 */
export const REDIRECT_MS = 3_000;

/** How many visits are sent at once as soon as that many wait. */
export const BATCH_SIZE = 20;

/** How long the first visit waits for others before they are sent anyway, in milliseconds. */
export const BATCH_EVERY_MS = 10_000;

/** The most visits that wait while the app can't be reached; older ones are dropped. */
export const MAX_QUEUED = 500;

/** Where the queue is kept in `chrome.storage.session`. */
const QUEUE_KEY = "visit-queue";

/** A visit as the app takes it (record_visits). */
const QueuedVisitSchema = z.strictObject({
	id: z.string(),
	url: z.string(),
	source: z.enum(VISIT_SOURCES),
	origin: z.enum(VISIT_ORIGINS).nullable(),
	visitedAt: z.int(),
});
export type QueuedVisit = z.infer<typeof QueuedVisitSchema>;

/** The last page each tab loaded that was recorded: its address, and when. */
export type TabLoad = { address: string; at: number };

/** The last recorded load of each tab, by tab: what [`isRepeat`] compares a new load with. */
const lastLoadByTab = new Map<number, TabLoad>();

/**
 * Reduces a LinkedIn address to the page it is: its host and path, without its query, its `#`
 * part, a trailing slash, or capitals in the host.
 *
 *     "https://www.LinkedIn.com/in/sara-ali/?utm=x#about" → "www.linkedin.com/in/sara-ali"
 */
export function reduceToPage(url: string): string {
	const parsedUrl = safe(() => new URL(url));
	if (parsedUrl.errored()) return url;
	const pageUrl = parsedUrl.unwrap();
	return `${pageUrl.host.toLowerCase()}${pageUrl.pathname.replace(/\/+$/, "")}`;
}

/**
 * Decides whether a load `at` of the page `address` repeats the tab's last recorded load
 * `previous`, and so isn't a new view.
 *
 * - Any address within [`REDIRECT_MS`] of the last is LinkedIn redirecting.
 * - The same address within [`RELOAD_MS`] is the page loading again.
 *
 * | previous                     | this load                  | repeat |
 * | ---------------------------- | -------------------------- | ------ |
 * | none                         | `…/in/sara-ali`, 10:00:00   | no     |
 * | `…/posts/x`, 10:00:00         | `…/feed/update/y`, 10:00:01 | yes    |
 * | `…/in/sara-ali`, 10:00:00     | `…/in/sara-ali`, 10:00:20   | yes    |
 * | `…/in/sara-ali`, 10:00:00     | `…/in/sara-ali`, 10:00:40   | no     |
 * | `…/in/sara-ali`, 10:00:00     | `…/in/mo-salah`, 10:00:05   | no     |
 */
export function isRepeat(previous: TabLoad | undefined, address: string, at: number): boolean {
	if (previous === undefined) return false;
	const sincePreviousMs = at - previous.at;
	if (sincePreviousMs < REDIRECT_MS) return true;
	return previous.address === address && sincePreviousMs < RELOAD_MS;
}

/**
 * Adds `visit` to the end of `queue`, keeping at most [`MAX_QUEUED`]: with 500 waiting, the
 * 501st drops the oldest.
 */
export function addToQueue(queue: QueuedVisit[], visit: QueuedVisit): QueuedVisit[] {
	return takeLast([...queue, visit], MAX_QUEUED);
}

/** Reads the queue, or none when nothing valid is stored. */
async function readQueue(): Promise<QueuedVisit[]> {
	const stored = await chrome.storage.session.get(QUEUE_KEY);
	const parsedQueue = z.array(QueuedVisitSchema).safeParse(stored[QUEUE_KEY]);
	if (!parsedQueue.success) return [];
	return parsedQueue.data;
}

/** Saves the queue, replacing what was stored. */
async function writeQueue(queue: QueuedVisit[]): Promise<void> {
	await chrome.storage.session.set({ [QUEUE_KEY]: queue });
}

/** The send waiting for [`BATCH_EVERY_MS`], if one is: one at a time. */
let waitingSend: ReturnType<typeof setTimeout> | null = null;

/**
 * Records that tab `tabId` loaded `url` now, called by the service worker each time a tab's
 * address changes. Anything but a LinkedIn page, and a load that repeats the tab's last
 * ([`isRepeat`]), records nothing.
 */
export async function recordLoad(tabId: number, url: string | undefined): Promise<void> {
	if (url === undefined || !isLinkedIn(url)) return;
	const now = Date.now();
	const address = reduceToPage(url);
	if (isRepeat(lastLoadByTab.get(tabId), address, now)) return;
	lastLoadByTab.set(tabId, { address, at: now });

	const origin = await takeMark(tabId);
	const visit: QueuedVisit = {
		id: crypto.randomUUID(),
		url,
		source: decideSource(origin),
		origin,
		visitedAt: now,
	};
	const queue = addToQueue(await readQueue(), visit);
	await writeQueue(queue);
	scheduleSend(queue.length);
}

/** Decides who made a page open: Xsocial when its tab was marked with an origin, else the member. */
function decideSource(origin: VisitOrigin | null): QueuedVisit["source"] {
	if (origin === null) return "own";
	return "xsocial";
}

/** Forgets tab `tabId`'s last load, as it closes. */
export function forgetTab(tabId: number): void {
	lastLoadByTab.delete(tabId);
}

/**
 * Sends the queue now when [`BATCH_SIZE`] visits wait, and otherwise in [`BATCH_EVERY_MS`],
 * unless a send is already waiting.
 */
function scheduleSend(queuedCount: number): void {
	if (queuedCount >= BATCH_SIZE) {
		void sendQueue();
		return;
	}
	if (waitingSend !== null) return;
	waitingSend = setTimeout(() => void sendQueue(), BATCH_EVERY_MS);
}

/**
 * Sends every waiting visit to the app, through a connection opened for this alone, and takes
 * those it recorded off the queue. A visit that arrives while they are sent stays queued for the
 * next send. Asks nothing of an app that doesn't work with this extension's version. A failure
 * is only logged, and the visits wait for the next send.
 */
export async function sendQueue(): Promise<void> {
	if (waitingSend !== null) clearTimeout(waitingSend);
	waitingSend = null;
	const sentVisits = await readQueue();
	if (sentVisits.length === 0) return;
	const app = connect();
	const sendResult = await safe(async () => {
		const versions = await app.checkVersion();
		if (!versions.current) {
			log("warn", "app-version-mismatch", {
				bundled: versions.bundled,
				installed: versions.installed,
			});
			return false;
		}
		await app.recordVisits(sentVisits);
		return true;
	});
	app.close();
	if (sendResult.errored()) {
		log("warn", "visits-send-failed", {
			visits: sentVisits.length,
			message: sendResult.error().message,
		});
		return;
	}
	if (!sendResult.unwrap()) return;
	const sentIds = new Set(sentVisits.map((visit) => visit.id));
	const stillQueued = (await readQueue()).filter((visit) => !sentIds.has(visit.id));
	await writeQueue(stillQueued);
	log("info", "visits-sent", { visits: sentVisits.length });
}
