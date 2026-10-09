import { describe, expect, it } from "vitest";

import worker from "@/index";

// The handler only uses web-standard Request/Response, so it runs under plain Node. Switch
// to @cloudflare/vitest-plugin once a route needs real bindings.
function call(path: string, method = "GET"): Promise<Response> {
	return worker.fetch(new Request(`https://worker.test${path}`, { method }));
}

describe("worker", () => {
	it("answers the health check", async () => {
		const response = await call("/health");

		expect(response.status).toBe(200);
		expect(await response.text()).toBe("ok");
	});

	it("rejects other methods on the health check", async () => {
		expect((await call("/health", "POST")).status).toBe(405);
	});

	it("returns 404 for unknown paths", async () => {
		expect((await call("/nope")).status).toBe(404);
	});
});
