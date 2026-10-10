import { z } from "zod";

// One network request LinkedIn made, as page.ts saw it. Bodies are text or null: null when
// there was no body, when it was not a string (a FormData upload), or when it is not text at
// all (an image, a font, an endless event stream; see `isReadable` in page.ts).
//
// Example, a profile lookup through LinkedIn's API:
//   {
//     via: "fetch",
//     method: "GET",
//     url: "https://www.linkedin.com/voyager/api/identity/dash/profiles?q=memberIdentity&…",
//     status: 200,
//     requestHeaders: { "csrf-token": "ajax:…", accept: "application/vnd.linkedin.normalized+json+2.1" },
//     requestBody: null,
//     responseHeaders: { "content-type": "application/vnd.linkedin.normalized+json+2.1" },
//     responseBody: "{\"data\":{…},\"included\":[…]}",
//     startedAt: 1791000000000,
//     finishedAt: 1791000000180,
//   }
export const Captured = z.strictObject({
	via: z.enum(["fetch", "xhr"]),
	method: z.string(),
	url: z.string(),
	status: z.number(),
	requestHeaders: z.record(z.string(), z.string()),
	requestBody: z.string().nullable(),
	responseHeaders: z.record(z.string(), z.string()),
	responseBody: z.string().nullable(),
	startedAt: z.number(),
	finishedAt: z.number(),
});
export type Captured = z.infer<typeof Captured>;

// What carries a request from page.ts to content.ts (window.postMessage) and on to the
// service worker (chrome.runtime.sendMessage). `source` sets it apart from LinkedIn's own
// window messages, which content.ts also hears and drops when they fail this schema.
export const Message = z.strictObject({
	source: z.literal("xsocial"),
	kind: z.literal("request"),
	request: Captured,
});
export type Message = z.infer<typeof Message>;
