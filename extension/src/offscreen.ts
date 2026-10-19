import { z } from "zod";

import { type Notified, NotifiedSchema } from "@/notifications";
import { type Viewer, ViewerSchema } from "@/viewers";

// The service worker's way to read a LinkedIn page's HTML with a DOM, which a service worker
// does not have (no DOMParser): it hands the page to the extension's offscreen document
// (offscreen.html, running hidden.ts), a hidden page of the extension's own that Chrome opens
// for this alone (`chrome.offscreen`, reason DOM_PARSER), which reads it with the same readers
// the panel uses and answers what they found:
//
//   worker → offscreen: { type: "read-page", reader: "notifications", html: "<html>…", now: 1791… }
//   offscreen → worker: [{ commentUrn: "urn:li:comment:(…)", response: { part: "reaction", … }, … }]
//
// The document stays open once opened, one per extension, as Chrome allows.

// The readers the offscreen document runs: LinkedIn's notifications page (notifications.ts),
// and its "Who's viewed your profile" page (viewers.ts).
export const ReadSchema = z.strictObject({
	type: z.literal("read-page"),
	reader: z.enum(["notifications", "viewers"]),
	html: z.string(),
	// When the page was read, which its times ("1d ago") are reckoned back from.
	now: z.number(),
});
export type Read = z.infer<typeof ReadSchema>;

const DOCUMENT = "offscreen.html";

// The document being opened, so two pages read at once open it once.
let opening: Promise<void> | null = null;

// Opens the offscreen document unless it is open.
async function opened(): Promise<void> {
	const contexts = await chrome.runtime.getContexts({
		contextTypes: [chrome.runtime.ContextType.OFFSCREEN_DOCUMENT],
		documentUrls: [chrome.runtime.getURL(DOCUMENT)],
	});
	if (contexts.length > 0) return;
	opening ??= chrome.offscreen
		.createDocument({
			url: DOCUMENT,
			reasons: [chrome.offscreen.Reason.DOM_PARSER],
			justification: "Reads the LinkedIn pages the extension records the user's engagements from.",
		})
		.finally(() => {
			opening = null;
		});
	await opening;
}

// Asks the offscreen document to run `reader` on `html`; what it answers, for the caller to parse.
async function read(reader: Read["reader"], html: string, now: number): Promise<unknown> {
	await opened();
	const message: Read = { type: "read-page", reader, html, now };
	return chrome.runtime.sendMessage(message);
}

// The responses to the user's comments LinkedIn's notifications page tells (notifications.ts).
export async function notificationsRead(html: string, now: number): Promise<Notified[]> {
	return z.array(NotifiedSchema).parse(await read("notifications", html, now));
}

// The viewers LinkedIn's "Who's viewed your profile" page lists (viewers.ts).
export async function viewersRead(html: string, now: number): Promise<Viewer[]> {
	return z.array(ViewerSchema).parse(await read("viewers", html, now));
}
