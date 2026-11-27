import { readNotifications } from "@/notifications";
import { type Read, ReadSchema } from "@/offscreen";
import { viewersIn } from "@/viewers";

/**
 * The script of the extension's offscreen document (offscreen.html), the hidden page the
 * service worker opens to read LinkedIn pages with a DOM, which it has not (offscreen.ts). It
 * answers each "read-page" message with what the reader found; any other message (the service
 * worker's to the panel) is someone else's.
 */
chrome.runtime.onMessage.addListener((message: unknown, _sender, respond) => {
	const asked = ReadSchema.safeParse(message);
	if (!asked.success) return false;
	respond(readPage(asked.data));
	return false;
});

/** Reads the page with the reader asked for, and returns what it found. */
function readPage(read: Read): unknown {
	if (read.reader === "notifications") return readNotifications(read.html, read.now);
	return viewersIn(read.html, read.now);
}
