import { describe, expect, it } from "vitest";

import { bodyOf, toCaptured } from "@/network";

// The UTF-8 bytes of a text, as webRequest hands a request's body over.
function bytes(text: string): ArrayBuffer {
	const encoded = new TextEncoder().encode(text);
	return encoded.buffer.slice(encoded.byteOffset, encoded.byteOffset + encoded.byteLength);
}

describe("bodyOf", () => {
	it("reads a JSON body sent as raw bytes", () => {
		expect(bodyOf([{ bytes: bytes('{"ok":true}') }])).toBe('{"ok":true}');
	});

	it("joins a body sent in parts, a character split between them kept whole", () => {
		const arabic = new TextEncoder().encode("السلام");
		const first = arabic.buffer.slice(0, 3);
		const second = arabic.buffer.slice(3);

		expect(bodyOf([{ bytes: bytes('{"a":') }, { bytes: bytes("1}") }])).toBe('{"a":1}');
		expect(bodyOf([{ bytes: first }, { bytes: second }])).toBe("السلام");
	});

	it("has no body for none, or for a file", () => {
		expect(bodyOf(undefined)).toBeNull();
		expect(bodyOf([])).toBeNull();
		expect(bodyOf([{ file: "/tmp/upload.png" }])).toBeNull();
	});
});

describe("toCaptured", () => {
	it("joins a sent request and how it completed, with no answer to read", () => {
		const request = {
			tabId: 42,
			method: "POST",
			url: "https://www.linkedin.com/flagship-web/rsc-action/actions/server-request?sduiid=x",
			body: "{}",
			startedAt: 1791000000180,
		};

		expect(toCaptured({ request, status: 200, finishedAt: 1791000000300 })).toEqual({
			kind: "request",
			method: "POST",
			url: "https://www.linkedin.com/flagship-web/rsc-action/actions/server-request?sduiid=x",
			status: 200,
			requestBody: "{}",
			responseBody: null,
			startedAt: 1791000000180,
			finishedAt: 1791000000300,
		});
	});
});
