import { safeAsync } from "@xsocial/common";
import { z } from "zod";

import { log } from "@/log";
import { snapshot } from "@/snapshot";

// What LinkedIn tabs send and show, read in two ways, neither of which runs anything in
// LinkedIn's own scripts nor makes Chrome show a "started debugging" bar:
//
// - requests (`kind: "request"`), through chrome.webRequest: each call LinkedIn's web app makes,
//   with the body it sent and the status it got back. Chrome does not let an extension read
//   the answers' bodies, so `responseBody` is null: an action counts on its 2xx status
//   (engaged.ts).
// - pages (`kind: "page"`), once a LinkedIn page has loaded: its HTML as rendered, read through
//   snapshot.ts in the extension's own isolated world, which carries what the user already did
//   on the posts it shows (seen.ts).
//
// Example, the user liking a post:
//   {
//     kind: "request",
//     method: "POST",
//     url: "https://www.linkedin.com/flagship-web/rsc-action/actions/server-request?sduiid=com.linkedin.sdui.reactions.create&…",
//     status: 200,
//     requestBody: "{\"requestId\":\"com.linkedin.sdui.reactions.create\",…}",
//     responseBody: null,
//     startedAt: 1791000000000,
//     finishedAt: 1791000000180,
//   }
export const Captured = z.strictObject({
	kind: z.enum(["request", "page"]),
	method: z.string(),
	url: z.string(),
	status: z.number(),
	requestBody: z.string().nullable(),
	responseBody: z.string().nullable(),
	startedAt: z.number(),
	finishedAt: z.number(),
});
export type Captured = z.infer<typeof Captured>;

// Where captured requests and pages go, with the tab they came from.
export type OnCaptured = (captured: { tabId: number; request: Captured }) => void;

// The requests worth reading: those LinkedIn's pages make from their scripts (fetch and XHR
// alike, which webRequest calls "xmlhttprequest"), on LinkedIn.
const FILTER: chrome.webRequest.RequestFilter = {
	urls: ["https://*.linkedin.com/*"],
	types: ["xmlhttprequest"],
};

// A request on its way, from when it is sent to when it completes, by webRequest's id.
type Sent = { tabId: number; method: string; url: string; body: string | null; startedAt: number };
const sent = new Map<string, Sent>();

// The body a request sent, as text: webRequest hands a JSON body over as raw bytes, in one or
// more parts; a form's fields, or a file, have no text here, so they read as null.
//
//   [{ bytes: <the UTF-8 of {"ok":true}> }] → '{"ok":true}'
//   [{ bytes: <"{\"a\":"> }, { bytes: <"1}"> }] → '{"a":1}'
//   undefined                               → null
export function bodyOf(raw: chrome.webRequest.UploadData[] | undefined): string | null {
	const parts = (raw ?? []).flatMap((part) => (part.bytes === undefined ? [] : [part.bytes]));
	if (parts.length === 0) return null;
	const decoder = new TextDecoder();
	return parts.map((bytes) => decoder.decode(bytes, { stream: true })).join("") + decoder.decode();
}

// A sent request and how it completed, as one record.
//
//   sent { method: "POST", url, body: "{}", startedAt: 1 }, completed with 200 at 2
//   → { kind: "request", method: "POST", url, status: 200, requestBody: "{}",
//       responseBody: null, startedAt: 1, finishedAt: 2 }
export function toCaptured({
	request,
	status,
	finishedAt,
}: {
	request: Sent;
	status: number;
	finishedAt: number;
}): Captured {
	return {
		kind: "request",
		method: request.method,
		url: request.url,
		status,
		requestBody: request.body,
		responseBody: null,
		startedAt: request.startedAt,
		finishedAt,
	};
}

// A loaded page, read as rendered, as a record its readers take like a request's answer; null
// when it could not be read (the tab closed, or left LinkedIn meanwhile).
async function pageOf(tabId: number): Promise<Captured | null> {
	const page = await snapshot(tabId);
	if (page === null) return null;
	return {
		kind: "page",
		method: "GET",
		url: page.url,
		status: 200,
		requestBody: null,
		responseBody: page.html,
		startedAt: page.takenAt,
		finishedAt: page.takenAt,
	};
}

// Reads the page of a LinkedIn tab that has just loaded, and hands it to `onCaptured`.
export async function readPage({ tabId, onCaptured }: { tabId: number; onCaptured: OnCaptured }) {
	const page = await safeAsync(() => pageOf(tabId));
	const request = page.errored() ? null : page.unwrap();
	if (request === null) return log("warn", "page-unreadable", { tabId });
	onCaptured({ tabId, request });
}

// Starts handing every request LinkedIn tabs make to `onCaptured` once it completes. A request
// that fails (a network error, an abort) is forgotten.
export function capture(onCaptured: OnCaptured) {
	chrome.webRequest.onBeforeRequest.addListener(
		(details) => {
			if (details.tabId < 0) return undefined;
			sent.set(details.requestId, {
				tabId: details.tabId,
				method: details.method,
				url: details.url,
				body: bodyOf(details.requestBody?.raw),
				startedAt: Math.round(details.timeStamp),
			});
			return undefined;
		},
		FILTER,
		["requestBody"],
	);

	chrome.webRequest.onCompleted.addListener((details) => {
		const request = sent.get(details.requestId);
		sent.delete(details.requestId);
		if (request === undefined) return;
		const captured = toCaptured({
			request,
			status: details.statusCode,
			finishedAt: Math.round(details.timeStamp),
		});
		onCaptured({ tabId: request.tabId, request: captured });
	}, FILTER);

	chrome.webRequest.onErrorOccurred.addListener((details) => {
		sent.delete(details.requestId);
	}, FILTER);
}
