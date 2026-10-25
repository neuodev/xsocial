import { describe, expect, it } from "vitest";

import { keyOf } from "@/toasts";

describe("keyOf", () => {
	it("groups every failure to reach the server under one key", () => {
		expect(
			keyOf("Xsocial couldn't reach its server, check your connection: operation timed out"),
		).toBe("connection");
		expect(
			keyOf("the server's answer was cut short (error decoding response body: timed out)"),
		).toBe("connection");
	});

	it("keeps any other message under itself", () => {
		expect(keyOf("A note is at most 2000 characters.")).toBe("A note is at most 2000 characters.");
	});
});
