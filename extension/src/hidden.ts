import { notificationsIn } from "@/notifications";
import { type Read, ReadSchema } from "@/offscreen";
import { viewersIn } from "@/viewers";

// The script of the extension's offscreen document (offscreen.html), the hidden page the
// service worker opens to read LinkedIn pages with a DOM, which it has not (offscreen.ts). It
// answers each "read-page" message with what the reader found; any other message (the service
// worker's to the panel) is someone else's.
chrome.runtime.onMessage.addListener((message: unknown, _sender, respond) => {
	const asked = ReadSchema.safeParse(message);
	if (!asked.success) return false;
	respond(found(asked.data));
	return false;
});

// What the reader asked for finds in the page.
function found({ reader, html, now }: Read): unknown {
	if (reader === "notifications") return notificationsIn(html, now);
	return viewersIn(html, now);
}
