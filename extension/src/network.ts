import { safeAsync } from "@xsocial/common";
import { z } from "zod";

// Records the requests LinkedIn tabs make, response bodies included, through chrome.debugger:
// the extension attaches Chrome's DevTools protocol to the tab, enables its Network domain
// (and nothing else), and asks for each body once the response has finished loading.
//
// Nothing runs inside LinkedIn's page, so its scripts have nothing to find. Only `Network` is
// ever enabled on purpose: `Runtime` would copy the page's console messages out, which a page
// can notice, and `Debugger` would make `debugger;` statements pause.
//
// While attached, Chrome shows "Xsocial started debugging this browser" above the tab. Closing
// that bar detaches, and the tab is then left alone (see `declined`) until it is closed.

// One request LinkedIn made, as the debugger saw it. Bodies are text or null: a request body is
// null when there was none, or it was too large for the debugger to include; a response body
// when the debugger no longer had it once the response finished (DevTools then shows "No data
// found for resource with given identifier"), as happens to LinkedIn's post sharing request.
//
// Example, a profile lookup through LinkedIn's API:
//   {
//     kind: "fetch",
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
//
// Pages themselves are not recorded here: their HTML is read from the rendered page instead
// (snapshot.ts), which is what you see, after LinkedIn's scripts have filled it in.
export const Captured = z.strictObject({
	kind: z.enum(["fetch", "xhr"]),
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
type Kind = Captured["kind"];

// Where finished requests go, with the tab that made them.
export type OnCaptured = (captured: { tabId: number; request: Captured }) => void;

// The DevTools protocol version every Chrome since 2017 speaks.
const PROTOCOL = "1.3";

// The protocol's event and result payloads, reduced to the fields used here. These are
// `z.object`, not `z.strictObject`: Chrome adds fields to the protocol in new versions, and a
// strict schema would then reject every event. Unknown fields are dropped, never trusted.
// Header values are coerced to strings, as a few arrive as numbers.
const Headers = z.record(z.string(), z.coerce.string());

const RequestWillBeSent = z.object({
	requestId: z.string(),
	wallTime: z.number(),
	request: z.object({
		url: z.string(),
		method: z.string(),
		headers: Headers,
		postData: z.string().optional(),
	}),
});

const ResponseReceived = z.object({
	requestId: z.string(),
	type: z.string(),
	response: z.object({
		status: z.number(),
		headers: Headers,
		mimeType: z.string(),
	}),
});

const LoadingDone = z.object({ requestId: z.string() });

const ResponseBody = z.object({ body: z.string(), base64Encoded: z.boolean() });

// The protocol's resource types worth reading, named in this codebase's kebab case: LinkedIn's
// API calls. Documents (see snapshot.ts), scripts, styles, images, fonts and event streams (`EventSource`, LinkedIn's realtime channel, which
// never finishes loading) are not in the map, so they are skipped.
const kinds = new Map<string, Kind>([
	["Fetch", "fetch"],
	["XHR", "xhr"],
]);

// Text bodies are worth keeping: LinkedIn's API answers
// `application/vnd.linkedin.normalized+json+2.1`, its pages `text/html`.
//
//   isReadable("application/vnd.linkedin.normalized+json+2.1") → true
//   isReadable("text/html")                                    → true
//   isReadable("image/webp")                                   → false
//   isReadable("application/octet-stream")                     → false
export function isReadable(mimeType: string): boolean {
	return /json|text\/|xml/.test(mimeType);
}

// What is known about a request between it being sent and its body being read: the request
// first, then the response once it has arrived.
type Pending = {
	request: z.infer<typeof RequestWillBeSent>;
	response: (z.infer<typeof ResponseReceived> & { kind: Kind }) | null;
};

// Requests on their way, by `key` (below).
const pending = new Map<string, Pending>();

const attached = new Set<number>();

// Tabs whose "started debugging" bar the user closed. Kept in session storage, which outlives
// the service worker's restarts (but not the browser's), so a sleeping worker waking up does
// not attach to them again.
const Declined = z.array(z.number());

async function declined(): Promise<number[]> {
	const stored = await chrome.storage.session.get("declined");
	const tabs = Declined.safeParse(stored.declined);
	if (!tabs.success) return [];
	return tabs.data;
}

async function setDeclined({ tabId, isDeclined }: { tabId: number; isDeclined: boolean }) {
	const others = (await declined()).filter((id) => id !== tabId);
	const tabs = isDeclined ? [...others, tabId] : others;
	await chrome.storage.session.set({ declined: tabs });
}

// Starts recording a tab, unless you closed its debugging bar.
export async function watch(tabId: number) {
	if (attached.has(tabId)) return;
	// Marked before any await, so two quick tab updates do not both try to attach.
	attached.add(tabId);
	if ((await declined()).includes(tabId)) {
		attached.delete(tabId);
		return;
	}
	const started = await safeAsync(async () => {
		await chrome.debugger.attach({ tabId }, PROTOCOL);
		await chrome.debugger.sendCommand({ tabId }, "Network.enable");
	});
	if (started.errored()) {
		attached.delete(tabId);
		console.warn(`Could not record tab ${tabId}: ${started.error().message}`);
	}
}

// Stops recording a tab, e.g. once it has left LinkedIn.
export async function unwatch(tabId: number) {
	if (!attached.delete(tabId)) return;
	await safeAsync(() => chrome.debugger.detach({ tabId }));
}

// A body the protocol sent base64 encoded, as UTF-8 text. Text normally arrives as is; this
// covers a text response that came encoded anyway.
//
//   decode("eyJvayI6dHJ1ZX0=") → "{\"ok\":true}"
//   decode("2KfZhNiz2YTYp9mF") → "السلام" (multi-byte UTF-8 survives)
export function decode(base64: string): string {
	const bytes = Uint8Array.from(atob(base64), (char) => char.charCodeAt(0));
	return new TextDecoder().decode(bytes);
}

// The response body as text; null when the debugger no longer has it (the tab navigated away
// before it was read, or Chrome did not keep it) or answered something unexpected.
async function bodyOf({ tabId, requestId }: { tabId: number; requestId: string }) {
	const answer = await safeAsync(() =>
		chrome.debugger.sendCommand({ tabId }, "Network.getResponseBody", { requestId }),
	);
	if (answer.errored()) return null;
	const result = ResponseBody.safeParse(answer.unwrap());
	if (!result.success) return null;
	if (result.data.base64Encoded) return decode(result.data.body);
	return result.data.body;
}

type Received = NonNullable<Pending["response"]>;

// The request and its response as one record. The protocol's wall time is in seconds since
// the epoch, with a fraction: 1791000000.1804 → startedAt 1791000000180.
export function toCaptured({
	request,
	response,
	responseBody,
	finishedAt,
}: {
	request: Pending["request"];
	response: Received;
	responseBody: string | null;
	finishedAt: number;
}): Captured {
	return {
		kind: response.kind,
		method: request.request.method,
		url: request.request.url,
		status: response.response.status,
		requestHeaders: request.request.headers,
		requestBody: request.request.postData ?? null,
		responseHeaders: response.response.headers,
		responseBody,
		startedAt: Math.round(request.wallTime * 1000),
		finishedAt,
	};
}

// One handler per debugger event a request goes through, in order:
//
//   Network.requestWillBeSent → remember the request (again on each redirect, same id)
//   Network.responseReceived  → keep it if it is a readable fetch/xhr, else forget it
//   Network.loadingFinished   → forget it, read its body (null if gone) and hand the whole to
//                               `onCaptured`
//   Network.loadingFailed     → forget it (a network error, an abort)
//
// Every other event the Network domain sends (data chunks, cache hits, websockets) has no
// handler and is ignored.
type Handler = (event: { tabId: number; params: unknown; onCaptured: OnCaptured }) => void;

// Request ids are only unique within a tab, so `pending` is keyed by both:
//   key({ tabId: 42, requestId: "1234.56" }) → "42/1234.56"
const key = ({ tabId, requestId }: { tabId: number; requestId: string }) => `${tabId}/${requestId}`;

// Takes a request out of `pending`, whatever happens to it next.
function settle({ tabId, params }: { tabId: number; params: unknown }): Pending | undefined {
	const done = LoadingDone.safeParse(params);
	if (!done.success) return undefined;
	const id = key({ tabId, requestId: done.data.requestId });
	const entry = pending.get(id);
	pending.delete(id);
	return entry;
}

const handlers: Record<string, Handler> = {
	"Network.requestWillBeSent": ({ tabId, params }) => {
		const request = RequestWillBeSent.safeParse(params);
		if (!request.success) return;
		pending.set(key({ tabId, requestId: request.data.requestId }), {
			request: request.data,
			response: null,
		});
	},

	"Network.responseReceived": ({ tabId, params }) => {
		const response = ResponseReceived.safeParse(params);
		if (!response.success) return;
		const id = key({ tabId, requestId: response.data.requestId });
		const entry = pending.get(id);
		const kind = kinds.get(response.data.type);
		if (!entry || !kind || !isReadable(response.data.response.mimeType)) {
			pending.delete(id);
			return;
		}
		entry.response = { ...response.data, kind };
	},

	"Network.loadingFinished": ({ tabId, params, onCaptured }) => {
		const entry = settle({ tabId, params });
		const response = entry?.response;
		if (!entry || !response) return;
		void bodyOf({ tabId, requestId: entry.request.requestId }).then((responseBody) => {
			const request = toCaptured({ ...entry, response, responseBody, finishedAt: Date.now() });
			onCaptured({ tabId, request });
		});
	},

	"Network.loadingFailed": ({ tabId, params }) => {
		settle({ tabId, params });
	},
};

// Starts routing the debugger's events to `onCaptured`, and keeps the attached and declined
// tabs in step with what the user and Chrome do.
export function capture(onCaptured: OnCaptured) {
	chrome.debugger.onEvent.addListener((source, method, params) => {
		const tabId = source.tabId;
		if (tabId === undefined) return;
		handlers[method]?.({ tabId, params, onCaptured });
	});

	chrome.debugger.onDetach.addListener((source, reason) => {
		const tabId = source.tabId;
		if (tabId === undefined) return;
		attached.delete(tabId);
		for (const id of pending.keys()) if (id.startsWith(`${tabId}/`)) pending.delete(id);
		if (reason === "canceled_by_user") void setDeclined({ tabId, isDeclined: true });
	});

	chrome.tabs.onRemoved.addListener((tabId) => void setDeclined({ tabId, isDeclined: false }));
}
