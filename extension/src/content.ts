import { safeAsync } from "@xsocial/common";
import { Message } from "@/messages";

// Runs in the extension's isolated world on every LinkedIn page: it shares the page's DOM
// but not its JavaScript, and it can reach the service worker. It is the bridge between
// page.ts, which sees LinkedIn's requests but cannot use chrome.*, and background.ts.
//
// Every window message is checked against the strict schema, so LinkedIn's own messages
// (and anything else posting to the window) are dropped rather than forwarded.
window.addEventListener("message", (event) => {
	if (event.source !== window) return;
	const message = Message.safeParse(event.data);
	if (!message.success) return;
	// Rejects once the extension is reloaded while this page stays open ("Extension context
	// invalidated"); the page then simply stops reporting until it is reloaded too.
	void safeAsync(() => chrome.runtime.sendMessage(message.data));
});
