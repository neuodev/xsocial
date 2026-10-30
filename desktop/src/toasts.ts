import { toast as raise, toastDone } from "@xsocial/ui";

// The window's toasts, shared with the extension's panel (@xsocial/ui): an error with
// `toast(message)`, something just done that shows nowhere else with `toastDone(message)`
// ("#42 created"); the `Toasts` component in the app shell shows them.
export { toastDone };
//
// Every failure to reach Xsocial's server, whatever it asked for, is one toast: when the
// connection stalls, every call in flight fails at once (8 at a time, before), and a stack of
// them says nothing one wouldn't. It shows the latest, and how many came ("Xsocial couldn't
// reach its server, check your connection 5×"); the app's log keeps each (Settings › App › Logs).
export function toast(message: string) {
	raise(message, keyOf(message));
}

// What a message is grouped under: every failure to reach the server under "connection" (what
// the desktop's cloud.rs says when the server couldn't be reached, or its answer was cut short);
// any other, under itself.
//
// | message                                                                  | key          |
// | ------------------------------------------------------------------------ | ------------ |
// | "Xsocial couldn't reach its server, check your connection: … timed out"   | "connection" |
// | "the server's answer was cut short (error decoding response body: …)"     | "connection" |
// | "A note is at most 2000 characters."                                      | itself       |
export function keyOf(message: string): string {
	if (CONNECTION.test(message)) return "connection";
	return message;
}

const CONNECTION = /couldn't reach its server|answer was cut short/i;
