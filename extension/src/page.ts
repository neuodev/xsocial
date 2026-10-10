import type { Captured, Message } from "@/messages";

// Runs inside LinkedIn's own JavaScript world (`"world": "MAIN"` in the manifest), at
// document_start, before any of LinkedIn's scripts. That is the only place an extension can
// read response bodies: chrome.webRequest sees URLs and headers but never bodies. So this
// wraps window.fetch and XMLHttpRequest before LinkedIn takes hold of them, lets every
// request through untouched, and posts a copy of each to content.ts.
//
// It cannot use chrome.* APIs (only the isolated world can), hence the window.postMessage hop.
// Only types are imported, so nothing but this file ends up in LinkedIn's page.

// Text bodies are worth keeping: LinkedIn's API answers
// `application/vnd.linkedin.normalized+json+2.1`, its pages `text/html`. Everything else is
// skipped, including `text/event-stream` (LinkedIn's realtime channel), which never ends, so
// reading a copy of it would hold memory for as long as the tab is open.
//
//   isReadable("application/vnd.linkedin.normalized+json+2.1") → true
//   isReadable("text/html; charset=utf-8")                     → true
//   isReadable("text/event-stream")                            → false
//   isReadable("image/webp")                                   → false
//   isReadable(null)                                           → false (no content-type)
function isReadable(type: string | null): boolean {
	if (type === null) return false;
	if (type.includes("event-stream")) return false;
	return /json|text\/|xml/.test(type);
}

function report(request: Captured) {
	const message: Message = { source: "xsocial", kind: "request", request };
	window.postMessage(message, window.location.origin);
}

// Relative URLs ("/voyager/api/me") made absolute against the page.
function absolute(url: string | URL): string {
	return new URL(url, window.location.href).href;
}

function record(headers: Headers): Record<string, string> {
	return Object.fromEntries(headers.entries());
}

// fetch -----------------------------------------------------------------------------------

function urlOf(input: RequestInfo | URL): string {
	if (input instanceof Request) return input.url;
	return absolute(input);
}

function methodOf(input: RequestInfo | URL, init: RequestInit | undefined): string {
	if (init?.method !== undefined) return init.method.toUpperCase();
	if (input instanceof Request) return input.method;
	return "GET";
}

function headersOf(input: RequestInfo | URL, init: RequestInit | undefined): Headers {
	if (init?.headers !== undefined) return new Headers(init.headers);
	if (input instanceof Request) return input.headers;
	return new Headers();
}

// Only string bodies are kept (LinkedIn's API posts JSON strings). Reading a stream or a
// Request's body here would consume it before LinkedIn's own fetch could send it.
function bodyOf(init: RequestInit | undefined): string | null {
	if (typeof init?.body === "string") return init.body;
	return null;
}

const nativeFetch = window.fetch;

window.fetch = async (input, init) => {
	const startedAt = Date.now();
	const response = await nativeFetch(input, init);
	if (!isReadable(response.headers.get("content-type"))) return response;

	// Cloned now, before LinkedIn reads the original, and read in the background so the page
	// gets its response as fast as it would without the extension.
	const copy = response.clone();
	void copy.text().then(
		(responseBody) =>
			report({
				via: "fetch",
				method: methodOf(input, init),
				url: urlOf(input),
				status: response.status,
				requestHeaders: record(headersOf(input, init)),
				requestBody: bodyOf(init),
				responseHeaders: record(response.headers),
				responseBody,
				startedAt,
				finishedAt: Date.now(),
			}),
		// An aborted request has no body to report; LinkedIn sees the abort on its own copy.
		() => undefined,
	);
	return response;
};

// XMLHttpRequest --------------------------------------------------------------------------

// What open(), setRequestHeader() and send() learn about a request before it finishes.
type Pending = {
	method: string;
	url: string;
	requestHeaders: Record<string, string>;
	requestBody: string | null;
	startedAt: number;
};

// Keyed by the request object itself; a WeakMap lets finished requests be garbage collected.
const pending = new WeakMap<XMLHttpRequest, Pending>();

// getAllResponseHeaders() is one string, "name: value" per line:
//   "content-type: application/json\r\nx-li-uuid: abc\r\n"
//   → { "content-type": "application/json", "x-li-uuid": "abc" }
function parseHeaders(raw: string): Record<string, string> {
	const pairs = raw
		.split("\r\n")
		.filter((line) => line.includes(": "))
		.map((line) => {
			const colon = line.indexOf(": ");
			return [line.slice(0, colon).toLowerCase(), line.slice(colon + 2)];
		});
	return Object.fromEntries(pairs);
}

// The body as text, whatever responseType LinkedIn asked for: "" and "text" are text already,
// "json" is parsed by the browser and turned back into text here, the binary types are null.
function responseText(xhr: XMLHttpRequest): string | null {
	if (xhr.responseType === "" || xhr.responseType === "text") return xhr.responseText;
	if (xhr.responseType === "json") return JSON.stringify(xhr.response);
	return null;
}

const { open, send, setRequestHeader } = XMLHttpRequest.prototype;

XMLHttpRequest.prototype.open = function (
	this: XMLHttpRequest,
	method: string,
	url: string | URL,
	...rest: unknown[]
) {
	pending.set(this, {
		method: method.toUpperCase(),
		url: absolute(url),
		requestHeaders: {},
		requestBody: null,
		startedAt: Date.now(),
	});
	Reflect.apply(open, this, [method, url, ...rest]);
};

XMLHttpRequest.prototype.setRequestHeader = function (
	this: XMLHttpRequest,
	name: string,
	value: string,
) {
	const request = pending.get(this);
	if (request) request.requestHeaders[name.toLowerCase()] = value;
	Reflect.apply(setRequestHeader, this, [name, value]);
};

XMLHttpRequest.prototype.send = function (
	this: XMLHttpRequest,
	body?: Document | XMLHttpRequestBodyInit | null,
) {
	const request = pending.get(this);
	if (request) {
		request.requestBody = typeof body === "string" ? body : null;
		request.startedAt = Date.now();
		this.addEventListener("loadend", () => {
			if (!isReadable(this.getResponseHeader("content-type"))) return;
			report({
				via: "xhr",
				...request,
				status: this.status,
				responseHeaders: parseHeaders(this.getAllResponseHeaders()),
				responseBody: responseText(this),
				finishedAt: Date.now(),
			});
		});
	}
	Reflect.apply(send, this, [body]);
};
