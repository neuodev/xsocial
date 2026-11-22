import { VISIT_ORIGINS, type VisitOrigin } from "@xsocial/common";
import { omit } from "remeda";
import { z } from "zod";

/**
 * Remembers which tabs the extension opened a LinkedIn page in for Xsocial, and where in
 * Xsocial it was opened from (docs/visits.md, §2): the next LinkedIn page such a tab loads is
 * Xsocial's visit, and every later one is the member's own.
 *
 * The marks live in `chrome.storage.session`, so the side panel (which opens pages) and the
 * service worker (which records the loads) share them, and a service worker woken again finds
 * them. They are forgotten when Chrome closes.
 *
 *     markTab(42, "panel") → takeMark(42) → "panel" → takeMark(42) → null
 */

/** Where the marks are kept in `chrome.storage.session`. */
const MARKS_KEY = "visit-marks";

/** The marks as stored: each marked tab's id, as text, with where its page was opened from. */
const OriginByTabSchema = z.record(z.string(), z.enum(VISIT_ORIGINS));
type OriginByTab = z.infer<typeof OriginByTabSchema>;

/** Reads the marks, or none when nothing valid is stored. */
async function readMarks(): Promise<OriginByTab> {
	const stored = await chrome.storage.session.get(MARKS_KEY);
	const parsedMarks = OriginByTabSchema.safeParse(stored[MARKS_KEY]);
	if (!parsedMarks.success) return {};
	return parsedMarks.data;
}

/** Saves the marks, replacing those stored. */
async function writeMarks(originByTab: OriginByTab): Promise<void> {
	await chrome.storage.session.set({ [MARKS_KEY]: originByTab });
}

/** Marks tab `tabId` as opened for Xsocial from `origin`, before its page loads. */
export async function markTab(tabId: number, origin: VisitOrigin): Promise<void> {
	const originByTab = await readMarks();
	await writeMarks({ ...originByTab, [String(tabId)]: origin });
}

/**
 * Takes tab `tabId`'s mark: returns where its page was opened from, and forgets it, so only the
 * tab's next load is Xsocial's. Returns null for a tab the extension didn't open for Xsocial.
 */
export async function takeMark(tabId: number): Promise<VisitOrigin | null> {
	const originByTab = await readMarks();
	const tabKey = String(tabId);
	const origin = originByTab[tabKey];
	if (origin === undefined) return null;
	await writeMarks(omit(originByTab, [tabKey]));
	return origin;
}

/** Forgets tab `tabId`'s mark, as the tab closes before its page loaded. */
export async function forgetMark(tabId: number): Promise<void> {
	await takeMark(tabId);
}
