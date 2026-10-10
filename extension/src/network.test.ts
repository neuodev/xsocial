import { describe, expect, it } from "vitest";

import { decode, isReadable, toCaptured } from "@/network";

describe("isReadable", () => {
	it.each([
		["application/vnd.linkedin.normalized+json+2.1", true],
		["application/json", true],
		["text/html", true],
		["text/plain", true],
		["application/xml", true],
		["image/webp", false],
		["font/woff2", false],
		["application/octet-stream", false],
		["", false],
	])("%s → %s", (mimeType, expected) => {
		expect(isReadable(mimeType)).toBe(expected);
	});
});

describe("decode", () => {
	it("turns base64 back into text", () => {
		expect(decode("eyJvayI6dHJ1ZX0=")).toBe('{"ok":true}');
	});

	it("keeps multi-byte UTF-8 characters whole", () => {
		expect(decode("2KfZhNiz2YTYp9mF")).toBe("السلام");
	});

	it("decodes an empty body to an empty string", () => {
		expect(decode("")).toBe("");
	});
});

describe("toCaptured", () => {
	const request = {
		requestId: "1234.56",
		wallTime: 1791000000.1804,
		request: {
			url: "https://www.linkedin.com/voyager/api/me",
			method: "GET",
			headers: { accept: "application/json" },
		},
	};
	const response: Parameters<typeof toCaptured>[0]["response"] = {
		requestId: "1234.56",
		type: "Fetch",
		kind: "fetch",
		response: {
			status: 200,
			headers: { "content-type": "application/json" },
			mimeType: "application/json",
		},
	};

	it("joins the request and its response, with the wall time in milliseconds", () => {
		expect(
			toCaptured({ request, response, responseBody: "{}", finishedAt: 1791000000300 }),
		).toEqual({
			kind: "fetch",
			method: "GET",
			url: "https://www.linkedin.com/voyager/api/me",
			status: 200,
			requestHeaders: { accept: "application/json" },
			requestBody: null,
			responseHeaders: { "content-type": "application/json" },
			responseBody: "{}",
			startedAt: 1791000000180,
			finishedAt: 1791000000300,
		});
	});

	it("keeps a posted body", () => {
		const posted = { ...request, request: { ...request.request, method: "POST", postData: "{}" } };
		const captured = toCaptured({ request: posted, response, responseBody: "", finishedAt: 0 });
		expect(captured.requestBody).toBe("{}");
	});
});
